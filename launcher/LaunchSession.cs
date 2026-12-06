using System.ComponentModel;
using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text;
using Microsoft.Win32.SafeHandles;

namespace Orpheus.Launcher;

internal sealed class LaunchSession
{
    private const string ExpectedHash = "EF67D348ECCA066CE1698683FD0FD810075357164B345D83ED9296D676E0EBE2";
    private const string PythonImport = "from ow174.launcher.retail import RetailGames";
    private const string PythonLaunch = """
        import logging
        from pathlib import Path
        from sys import argv
        from ow174.launcher.retail import RetailGames

        logging.basicConfig(level=logging.INFO)
        RetailGames(Path(argv[1]), Path(argv[2]), "enUS", 30.0).start()
        """;

    private readonly string? logDirectory;
    private Process? server;
    private Task? serverLog;
    private LauncherSettings? runningSettings;

    internal LaunchSession(string? logDirectory = null) => this.logDirectory = logDirectory;

    internal bool OwnsServer => server is { HasExited: false };
    internal int? OwnedServerId => OwnsServer ? server!.Id : null;

    internal bool ServerConfigurationChanged(LauncherSettings settings) =>
        OwnsServer && runningSettings is { } running &&
        (!SamePath(running.ServerPath, settings.ServerPath)
            || !SamePath(running.RuntimePath, settings.RuntimePath)
            || !SamePath(running.StatePath, settings.StatePath)
            || running.AmbientChat != settings.AmbientChat);

    internal bool GameActive(LauncherSettings settings) =>
        GameRunning(settings) || runningSettings is { } running
            && !SamePath(running.GamePath, settings.GamePath) && GameRunning(running);

    internal ServerStatus Inspect(LauncherSettings settings) =>
        OwnsServer && runningSettings is { } running
            ? LocalPorts.Status(running.ServerPath, server!.Id)
            : LocalPorts.Status(settings.ServerPath);

    private static bool SamePath(string left, string right) =>
        string.Equals(Path.TrimEndingDirectorySeparator(Path.GetFullPath(left)),
            Path.TrimEndingDirectorySeparator(Path.GetFullPath(right)),
            StringComparison.OrdinalIgnoreCase);

    private static IOException CloseGameForUpdate() =>
        new("Saved local server settings changed. Close Overwatch before starting the updated server.");

    internal static bool GameRunning(LauncherSettings settings)
    {
        Process[] candidates = Process.GetProcessesByName(Path.GetFileNameWithoutExtension(settings.GamePath));
        try
        {
            foreach (Process process in candidates)
            {
                try
                {
                    if (string.Equals(process.MainModule?.FileName, settings.GamePath,
                        StringComparison.OrdinalIgnoreCase))
                        return true;
                }
                catch (Win32Exception) { }
                catch (InvalidOperationException) { }
            }
            return false;
        }
        finally
        {
            foreach (Process process in candidates)
                process.Dispose();
        }
    }

    internal static async Task VerifyAsync(LauncherSettings settings)
    {
        await VerifyClientAsync(settings);
        await VerifyRuntimeAsync(settings);
    }

    private static async Task VerifyClientAsync(LauncherSettings settings)
    {
        RequireFile(settings.GamePath, "Overwatch executable");
        RequireFile(settings.RelayPath, "Relay library");
        RequireFile(settings.PythonPath, "Python executable");
        using var executable = new FileStream(settings.GamePath, FileMode.Open, FileAccess.Read,
            FileShare.Read, bufferSize: 64 * 1024, FileOptions.Asynchronous | FileOptions.SequentialScan);
        if (!Convert.ToHexString(await SHA256.HashDataAsync(executable)).Equals(ExpectedHash,
                StringComparison.Ordinal))
            throw new InvalidDataException("Overwatch 1.74.0.0.104319 executable required.");
        await RunProbeAsync(StartInfo(settings.PythonPath, "-B", "-c", PythonImport), "Python client launcher");
    }

    private static async Task VerifyRuntimeAsync(LauncherSettings settings)
    {
        RequireFile(settings.ServerPath, "ORPHEUS server");
        if (!Directory.Exists(settings.RuntimePath))
            throw new DirectoryNotFoundException("Runtime data folder not found.");
        var info = StartInfo(settings.ServerPath, "--runtime", settings.RuntimePath, "--check-runtime");
        await RunProbeAsync(info, "Runtime data verification");
    }

    internal async Task EnsureServerAsync(LauncherSettings settings)
    {
        if (server is { HasExited: true })
            await ReleaseExitedServerAsync();

        bool runtimeVerified = false;
        if (ServerConfigurationChanged(settings))
        {
            // Keep the running server intact when the replacement cannot start.
            await VerifyRuntimeAsync(settings);
            runtimeVerified = true;
            if (GameActive(settings))
                throw CloseGameForUpdate();
            await StopServerAsync();
        }

        var status = Inspect(settings);
        if (status == ServerStatus.Online)
            return;
        if (status == ServerStatus.Conflict)
            throw new IOException("Loopback ports 1119, 21119 or 3724 are in use by another process.");
        if (status == ServerStatus.Starting)
        {
            await WaitForServerAsync(settings);
            return;
        }

        if (!runtimeVerified)
            await VerifyRuntimeAsync(settings);
        if (server is not null)
            await ReleaseExitedServerAsync();
        Directory.CreateDirectory(settings.StatePath);
        var info = StartInfo(settings.ServerPath, "--runtime", settings.RuntimePath,
            "--data-dir", settings.StatePath);
        // AmbientChat is a legacy profile preference; the native CLI has no ambient-chat switch.
        info.RedirectStandardInput = true;

        string log = NewLog("server");
        var child = Process.Start(info) ?? throw new IOException("Local server could not start.");
        server = child;
        runningSettings = settings;
        serverLog = CaptureLogAsync(child, log, settings);
        await WaitForServerAsync(settings);
    }

    internal async Task PlayAsync(LauncherSettings settings, Action<string> progress)
    {
        if (GameActive(settings))
        {
            if (ServerConfigurationChanged(settings))
                throw CloseGameForUpdate();
            return;
        }
        progress("Verifying client…");
        await VerifyClientAsync(settings);
        progress("Starting local server…");
        await EnsureServerAsync(settings);
        if (GameActive(settings))
            return;

        progress("Launching Overwatch…");
        var info = StartInfo(settings.PythonPath, "-B", "-c", PythonLaunch, settings.GamePath,
            settings.RelayPath);
        string logPath = NewLog("client");
        using var process = Process.Start(info) ?? throw new IOException("Client launcher could not start.");
        var log = CaptureLogAsync(process, logPath);
        await process.WaitForExitAsync();
        await log;
        if (process.ExitCode != 0 || !GameRunning(settings))
            throw new IOException("Overwatch launch failed. See the client log.");
    }

    internal async Task StopServerAsync()
    {
        if (server is null)
            return;
        if (!server.HasExited)
        {
            try
            {
                await server.StandardInput.WriteLineAsync();
                await server.StandardInput.FlushAsync();
            }
            catch (IOException) when (server.HasExited) { }
            using var timeout = new CancellationTokenSource(TimeSpan.FromSeconds(10));
            try
            {
                await server.WaitForExitAsync(timeout.Token);
            }
            catch (OperationCanceledException)
            {
                throw new IOException("Local server is still shutting down.");
            }
        }
        await ReleaseExitedServerAsync();
    }

    private async Task WaitForServerAsync(LauncherSettings settings)
    {
        long start = Stopwatch.GetTimestamp();
        while (Stopwatch.GetElapsedTime(start) < TimeSpan.FromSeconds(20))
        {
            if (server is { HasExited: true })
            {
                await ReleaseExitedServerAsync();
                throw new IOException("Local server exited during startup. See the server log.");
            }
            switch (Inspect(settings))
            {
                case ServerStatus.Online:
                    return;
                case ServerStatus.Conflict:
                    throw new IOException("Another process owns the local server ports.");
            }
            await Task.Delay(150);
        }
        throw new IOException("Local server startup timed out. See the server log.");
    }

    private async Task ReleaseExitedServerAsync()
    {
        try
        {
            if (serverLog is not null)
                await serverLog;
        }
        finally
        {
            server?.Dispose();
            server = null;
            serverLog = null;
            runningSettings = null;
        }
    }

    private static void RequireFile(string path, string label)
    {
        if (!File.Exists(path))
            throw new FileNotFoundException($"{label} not found.");
    }

    private static ProcessStartInfo StartInfo(string path, params string[] args)
    {
        var info = new ProcessStartInfo(path)
        {
            WorkingDirectory = Path.GetDirectoryName(path)!,
            UseShellExecute = false,
            CreateNoWindow = true,
            RedirectStandardError = true,
            RedirectStandardOutput = true
        };
        foreach (string argument in args)
            info.ArgumentList.Add(argument);
        info.Environment["PYTHONUTF8"] = "1";
        return info;
    }

    private static async Task RunProbeAsync(ProcessStartInfo info, string label)
    {
        using var probe = Process.Start(info) ?? throw new IOException($"{label} could not start.");
        var stdout = probe.StandardOutput.ReadToEndAsync();
        var stderr = probe.StandardError.ReadToEndAsync();
        using var timeout = new CancellationTokenSource(TimeSpan.FromSeconds(30));
        try
        {
            await probe.WaitForExitAsync(timeout.Token);
        }
        catch (OperationCanceledException)
        {
            if (!probe.HasExited)
                probe.Kill();
            throw new IOException($"{label} timed out.");
        }
        string error = (await stderr).Trim();
        string output = (await stdout).Trim();
        if (probe.ExitCode != 0)
            throw new IOException($"{label} failed. {(error.Length == 0 ? output : error)}");
    }

    private string NewLog(string role)
    {
        string directory = logDirectory ?? LauncherSettings.LogDirectory;
        Directory.CreateDirectory(directory);
        string filename = $"{DateTime.Now:yyyyMMdd-HHmmss-fff}-{Guid.NewGuid():N}-{role}.log";
        return Path.Combine(directory, filename);
    }

    private static async Task CaptureLogAsync(Process process, string path,
        LauncherSettings? settings = null)
    {
        using var file = new FileStream(path, FileMode.CreateNew, FileAccess.Write, FileShare.ReadWrite);
        using var writer = TextWriter.Synchronized(new StreamWriter(file) { AutoFlush = true });
        string? executable = null;
        if (settings is not null)
        {
            try
            {
                executable = ProcessImagePath(process);
            }
            catch (Win32Exception) { }
            catch (InvalidOperationException) { }
            catch (NotSupportedException) { }
            writer.WriteLine($"[launcher] started_utc={DateTimeOffset.UtcNow:O}");
            writer.WriteLine($"[launcher] server_pid={process.Id}");
            writer.WriteLine($"[launcher] server_executable={executable ?? "<unavailable>"}");
            writer.WriteLine($"[launcher] server_requested_executable={settings.ServerPath}");
            writer.WriteLine($"[launcher] runtime_path={settings.RuntimePath}");
            writer.WriteLine($"[launcher] ambient_chat_preference={settings.AmbientChat} (legacy; native behavior)");
        }
        async Task DrainAsync(StreamReader stream)
        {
            while (await stream.ReadLineAsync().ConfigureAwait(false) is { } line)
                writer.WriteLine(line);
        }

        // Drain both pipes before hashing so a slow or unreadable executable cannot block the child.
        Task stdout = DrainAsync(process.StandardOutput);
        Task stderr = DrainAsync(process.StandardError);
        Task identity = settings is null ? Task.CompletedTask : WriteServerHashAsync(writer, executable);
        await Task.WhenAll(stdout, stderr, identity).ConfigureAwait(false);
    }

    private static async Task WriteServerHashAsync(TextWriter writer, string? executable)
    {
        if (executable is null)
        {
            writer.WriteLine("[launcher] server_sha256=<unavailable: executable path>");
            return;
        }
        try
        {
            using var file = new FileStream(executable, FileMode.Open, FileAccess.Read,
                FileShare.ReadWrite | FileShare.Delete, bufferSize: 64 * 1024,
                FileOptions.Asynchronous | FileOptions.SequentialScan);
            string hash = Convert.ToHexString(await SHA256.HashDataAsync(file).ConfigureAwait(false));
            writer.WriteLine($"[launcher] server_sha256={hash}");
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException
            or NotSupportedException or CryptographicException)
        {
            writer.WriteLine($"[launcher] server_sha256=<unavailable: {error.GetType().Name}>");
        }
    }

    private static string ProcessImagePath(Process process)
    {
        // A new child's image can be queried before its loader module list is ready.
        var path = new StringBuilder(32_768);
        uint characters = (uint)path.Capacity;
        if (!QueryFullProcessImageName(process.SafeHandle, 0, path, ref characters))
            throw new Win32Exception(Marshal.GetLastWin32Error());
        if (characters == 0 || characters >= path.Capacity)
            throw new InvalidOperationException("The server image path is invalid.");
        return path.ToString(0, checked((int)characters));
    }

    [DllImport("kernel32.dll", EntryPoint = "QueryFullProcessImageNameW",
        CharSet = CharSet.Unicode, ExactSpelling = true, SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool QueryFullProcessImageName(
        SafeProcessHandle process, uint flags, StringBuilder path, ref uint characters);
}
