using System.IO;
using System.Windows;

namespace Orpheus.Launcher;

public partial class App : Application
{
    private Mutex? instance;

    protected override async void OnStartup(StartupEventArgs e)
    {
        base.OnStartup(e);
        string[] args = e.Args;
        string? profile = null;
        if (args is ["--profile", var name, .. var remaining])
        {
            profile = name;
            args = remaining;
        }
        if (args is ["--check", var reportPath])
        {
            await CheckAndExit(reportPath, profile);
            return;
        }

        string mutexName = @"Local\Orpheus.Overwatch174.Launcher";
        if (profile is not null)
        {
            try
            {
                LauncherSettings.SelectProfile(profile);
                _ = LauncherSettings.Load();
                mutexName += "." + profile.ToUpperInvariant();
            }
            catch (Exception error)
            {
                MessageBox.Show(error.Message, "ORPHEUS Launcher", MessageBoxButton.OK, MessageBoxImage.Error);
                Shutdown(1);
                return;
            }
        }
        instance = new Mutex(initiallyOwned: true, mutexName, out bool first);
        if (!first)
        {
            Shutdown();
            return;
        }
        MainWindow = new MainWindow { StartServerOnLoad = args is ["--start-server"] };
        MainWindow.Show();
    }

    protected override void OnExit(ExitEventArgs e)
    {
        instance?.Dispose();
        base.OnExit(e);
    }

    private async Task CheckAndExit(string reportPath, string? profile)
    {
        string report;
        int exitCode;
        try
        {
            if (profile is not null)
                LauncherSettings.SelectProfile(profile);
            LauncherSettings settings = LauncherSettings.Load();
            await LaunchSession.VerifyAsync(settings);
            report = "Overwatch 1.74.0.0.104319, runtime pack and client launcher verified.";
            if (profile is not null)
                report += Environment.NewLine + profile + Environment.NewLine + settings.ServerPath;
            exitCode = 0;
        }
        catch (Exception error)
        {
            report = error.Message;
            exitCode = 1;
        }
        try
        {
            await File.WriteAllTextAsync(reportPath, report + Environment.NewLine);
        }
        catch (IOException)
        {
            exitCode = 1;
        }
        catch (UnauthorizedAccessException)
        {
            exitCode = 1;
        }
        Shutdown(exitCode);
    }
}
