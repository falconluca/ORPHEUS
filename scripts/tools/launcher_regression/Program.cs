using System.Diagnostics;
using System.Security.Cryptography;
using System.Text.Json;
using Orpheus.Launcher;

return await Regression.RunAsync(args);

internal static class Regression
{
    private sealed record ServerIdentity(int Pid, string Executable, string Runtime);
    private sealed record CheckResult(string Name, bool Passed, string? Detail = null);

    internal static async Task<int> RunAsync(string[] args)
    {
        if (args.Length != 3 || !OperatingSystem.IsWindows())
        {
            Console.Error.WriteLine("Windows only. Usage: LauncherRegression <server.exe> <runtime> <workspace-work-directory>");
            return 2;
        }

        string workspace = FindWorkspace();
        string source = Path.GetFullPath(args[0]);
        string runtime = Path.GetFullPath(args[1]);
        string workRoot = Path.GetFullPath(args[2]);
        string relative = Path.GetRelativePath(workspace, workRoot);
        if (Path.IsPathRooted(relative) || relative == ".."
            || relative.StartsWith(".." + Path.DirectorySeparatorChar, StringComparison.Ordinal)
            || relative == ".")
            throw new ArgumentException("The work directory must be inside the current ORPHEUS workspace.");
        if (!File.Exists(source) || !Directory.Exists(runtime))
            throw new FileNotFoundException("An existing native server executable and runtime are required.");

        string run = Path.Combine(workRoot, $"run-{DateTime.UtcNow:yyyyMMdd-HHmmss}-{Guid.NewGuid():N}");
        Directory.CreateDirectory(run);
        List<CheckResult> checks = [];
        List<ServerIdentity> identities = [];
        string logs = Path.Combine(run, "logs");
        var session = new LaunchSession(logs);
        Process? external = null;
        Task<string>? externalStdout = null;
        Task<string>? externalStderr = null;
        string? failure = null;
        try
        {
            string executableA = CopyServer(source, Path.Combine(run, "server-A"));
            string executableB = CopyServer(source, Path.Combine(run, "server-B"));
            string hash;
            using (var file = File.OpenRead(source))
                hash = Convert.ToHexString(await SHA256.HashDataAsync(file));
            var settingsA = new LauncherSettings(
                Path.Combine(run, "no-client", "Overwatch.exe"), executableA, runtime,
                Path.Combine(run, "no-client", "relay.dll"),
                Path.Combine(run, "no-client", "python.exe"),
                Path.Combine(run, "state-A"), AmbientChat: false).Normalize();
            // Only ServerPath changes here: a StatePath change must not hide the original regression.
            var settingsB = settingsA with { ServerPath = executableB };
            string profilePath = Path.Combine(run, "settings.json");
            await File.WriteAllTextAsync(profilePath, JsonSerializer.Serialize(settingsA));
            var cachedSettings = LauncherSettings.LoadFrom(profilePath);
            await File.WriteAllTextAsync(profilePath, JsonSerializer.Serialize(settingsB));
            settingsB = LauncherSettings.LoadFrom(profilePath);
            Check(cachedSettings.ServerPath == executableA && settingsB.ServerPath == executableB,
                "profile-reload-observes-external-A-to-B-change", checks);
            await File.WriteAllTextAsync(profilePath, "{ invalid JSON");
            bool malformedRejected = false;
            try
            {
                _ = LauncherSettings.LoadFrom(profilePath);
            }
            catch (JsonException)
            {
                malformedRejected = true;
            }
            Check(malformedRejected, "malformed-profile-rejected-without-cached-fallback", checks);
            await File.WriteAllTextAsync(profilePath, JsonSerializer.Serialize(settingsB));

            Check(LocalPorts.Status(executableA) == ServerStatus.Offline,
                "required-loopback-ports-free", checks);
            await session.EnsureServerAsync(settingsA);
            int pidA = AssertOwned(session, settingsA, checks, "owned-A-online");
            identities.Add(new(pidA, executableA, runtime));
            Check(!session.ServerConfigurationChanged(settingsA), "identical-config-reused", checks);
            Check(session.ServerConfigurationChanged(settingsA with { StatePath = Path.Combine(run, "state-B") }),
                "state-path-is-part-of-identity", checks);
            Check(session.ServerConfigurationChanged(settingsA with { AmbientChat = true }),
                "ambient-chat-is-part-of-identity", checks);
            Check(session.ServerConfigurationChanged(settingsB), "server-path-is-part-of-identity", checks);
            Check(session.Inspect(settingsB) == ServerStatus.Online,
                "owned-A-inspected-before-reconciliation", checks);

            await ExpectIoAsync(() => session.EnsureServerAsync(settingsB with
                { ServerPath = Path.Combine(run, "missing-server.exe") }),
                "not found", "invalid-replacement-executable-rejected", checks);
            Check(session.OwnedServerId == pidA, "invalid-executable-keeps-owned-A", checks);
            string invalidRuntime = Path.Combine(run, "empty-runtime");
            Directory.CreateDirectory(invalidRuntime);
            await ExpectIoAsync(() => session.EnsureServerAsync(settingsB with { RuntimePath = invalidRuntime }),
                "verification failed", "invalid-replacement-runtime-rejected", checks);
            Check(session.OwnedServerId == pidA, "invalid-runtime-keeps-owned-A", checks);

            // The native process is a headless surrogate for game detection. No game or UI is started.
            var gameActive = settingsB with { GamePath = executableA };
            Check(session.GameActive(gameActive), "headless-game-surrogate-detected", checks);
            await ExpectIoAsync(() => session.EnsureServerAsync(gameActive),
                "Close Overwatch", "active-game-prevents-restart", checks);
            bool playProgressCalled = false;
            await ExpectIoAsync(() => session.PlayAsync(gameActive, _ => playProgressCalled = true),
                "Close Overwatch", "play-reports-active-game-update", checks);
            Check(!playProgressCalled && session.OwnedServerId == pidA,
                "active-game-does-not-stop-A-or-start-client", checks);

            await session.EnsureServerAsync(settingsB);
            int pidB = AssertOwned(session, settingsB, checks, "owned-B-online");
            identities.Add(new(pidB, executableB, runtime));
            Check(pidA != pidB && !ProcessStillRunning(pidA), "A-exits-before-B-replaces-it", checks);
            await session.EnsureServerAsync(settingsB);
            Check(session.OwnedServerId == pidB, "identical-B-keeps-process", checks);
            Check(LocalPorts.Status(executableB, Environment.ProcessId) == ServerStatus.Conflict,
                "same-executable-wrong-pid-is-not-owned", checks);

            var stateB = settingsB with { StatePath = Path.Combine(run, "state-B"), AmbientChat = true };
            await session.EnsureServerAsync(stateB);
            int pidStateB = AssertOwned(session, stateB, checks, "changed-state-and-legacy-ambient-restarted");
            identities.Add(new(pidStateB, executableB, runtime));
            Check(pidB != pidStateB && !ProcessStillRunning(pidB),
                "changed-state-and-ambient-stop-old-owned-process", checks);
            await session.StopServerAsync();
            Check(!session.OwnsServer && !ProcessStillRunning(pidStateB), "owned-stop-graceful", checks);

            await CheckLogsAsync(logs, hash, identities, checks);

            Directory.CreateDirectory(Path.Combine(run, "state-external"));
            var externalInfo = new ProcessStartInfo(executableA)
            {
                WorkingDirectory = Path.GetDirectoryName(executableA)!,
                UseShellExecute = false,
                CreateNoWindow = true,
                RedirectStandardInput = true,
                RedirectStandardOutput = true,
                RedirectStandardError = true
            };
            foreach (string value in new[] { "--runtime", runtime, "--data-dir", Path.Combine(run, "state-external") })
                externalInfo.ArgumentList.Add(value);
            external = Process.Start(externalInfo) ?? throw new IOException("Could not start external server surrogate.");
            externalStdout = external.StandardOutput.ReadToEndAsync();
            externalStderr = external.StandardError.ReadToEndAsync();
            await WaitOnlineAsync(executableA, external);
            var unowned = new LaunchSession(Path.Combine(run, "unowned-logs"));
            await ExpectIoAsync(() => unowned.EnsureServerAsync(settingsB),
                "another process", "foreign-server-blocks-replacement", checks);
            await unowned.StopServerAsync();
            Check(!unowned.OwnsServer && !external.HasExited,
                "unowned-stop-does-not-stop-foreign-server", checks);
        }
        catch (Exception error)
        {
            failure = error.ToString();
            checks.Add(new("regression-completed", false, error.Message));
            Console.Error.WriteLine(failure);
        }
        finally
        {
            try
            {
                await session.StopServerAsync();
            }
            catch (Exception error)
            {
                failure ??= error.ToString();
                checks.Add(new("owned-finally-stop", false, error.Message));
            }
            if (external is not null)
            {
                try
                {
                    await StopExternalAsync(external);
                    await File.WriteAllTextAsync(Path.Combine(run, "external-stdout.log"), await externalStdout!);
                    await File.WriteAllTextAsync(Path.Combine(run, "external-stderr.log"), await externalStderr!);
                }
                catch (Exception error)
                {
                    failure ??= error.ToString();
                    checks.Add(new("external-surrogate-finally-stop", false,
                        $"PID {external.Id}: {error.Message}"));
                }
                finally
                {
                    external.Dispose();
                }
            }
        }

        string report = Path.Combine(run, "result.json");
        await File.WriteAllTextAsync(report, JsonSerializer.Serialize(new
        {
            serverSource = source,
            runtime,
            checks,
            failure
        }, new JsonSerializerOptions { WriteIndented = true }));
        Console.WriteLine($"Report: {report}");
        return failure is null ? 0 : 1;
    }

    private static void Check(bool condition, string name, List<CheckResult> checks)
    {
        if (!condition)
            throw new InvalidOperationException(name);
        checks.Add(new(name, true));
        Console.WriteLine($"PASS {name}");
    }

    private static int AssertOwned(LaunchSession session, LauncherSettings settings,
        List<CheckResult> checks, string name)
    {
        int pid = session.OwnedServerId ?? throw new InvalidOperationException($"{name}: no owned process.");
        using var process = Process.GetProcessById(pid);
        Check(string.Equals(process.MainModule?.FileName, settings.ServerPath, StringComparison.OrdinalIgnoreCase)
            && session.Inspect(settings) == ServerStatus.Online, name, checks);
        return pid;
    }

    private static async Task ExpectIoAsync(Func<Task> action, string expected, string name,
        List<CheckResult> checks)
    {
        try
        {
            await action();
        }
        catch (IOException error) when (error.Message.Contains(expected, StringComparison.OrdinalIgnoreCase))
        {
            Check(true, name, checks);
            return;
        }
        throw new InvalidOperationException($"{name}: expected IOException containing '{expected}'.");
    }

    private static async Task CheckLogsAsync(string directory, string hash,
        List<ServerIdentity> identities, List<CheckResult> checks)
    {
        var contents = await Task.WhenAll(Directory.GetFiles(directory, "*-server.log").Select(path => File.ReadAllTextAsync(path)));
        foreach (var identity in identities)
        {
            Check(contents.Any(text => text.Contains($"[launcher] server_pid={identity.Pid}\n".Replace("\n", Environment.NewLine),
                    StringComparison.Ordinal)
                && text.Contains($"[launcher] server_executable={identity.Executable}", StringComparison.OrdinalIgnoreCase)
                && text.Contains($"[launcher] runtime_path={identity.Runtime}", StringComparison.OrdinalIgnoreCase)
                && text.Contains($"[launcher] server_sha256={hash}", StringComparison.Ordinal)
                && text.Contains("ORPHEUS native lobby", StringComparison.Ordinal)),
                $"log-records-pid-path-sha-runtime-and-stdout-{identity.Pid}", checks);
        }
    }

    private static string CopyServer(string source, string directory)
    {
        Directory.CreateDirectory(directory);
        string destination = Path.Combine(directory, "orpheus_server.exe");
        File.Copy(source, destination, overwrite: false);
        return destination;
    }

    private static async Task WaitOnlineAsync(string executable, Process process)
    {
        long started = Stopwatch.GetTimestamp();
        while (Stopwatch.GetElapsedTime(started) < TimeSpan.FromSeconds(20))
        {
            if (process.HasExited)
                throw new IOException("External surrogate exited during startup.");
            if (LocalPorts.Status(executable, process.Id) == ServerStatus.Online)
                return;
            await Task.Delay(100);
        }
        throw new IOException("External surrogate startup timed out.");
    }

    private static bool ProcessStillRunning(int pid)
    {
        try
        {
            using var process = Process.GetProcessById(pid);
            return !process.HasExited;
        }
        catch (ArgumentException)
        {
            return false;
        }
    }

    private static async Task StopExternalAsync(Process process)
    {
        if (process.HasExited)
            return;
        await process.StandardInput.WriteLineAsync();
        await process.StandardInput.FlushAsync();
        using var timeout = new CancellationTokenSource(TimeSpan.FromSeconds(10));
        await process.WaitForExitAsync(timeout.Token);
    }

    private static string FindWorkspace()
    {
        for (DirectoryInfo? directory = new(Environment.CurrentDirectory); directory is not null; directory = directory.Parent)
            if (File.Exists(Path.Combine(directory.FullName, "Cargo.toml"))
                && Directory.Exists(Path.Combine(directory.FullName, "launcher")))
                return directory.FullName;
        throw new DirectoryNotFoundException("Run from the ORPHEUS workspace.");
    }
}
