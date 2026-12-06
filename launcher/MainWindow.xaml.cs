using System.ComponentModel;
using System.Diagnostics;
using System.IO;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Threading;
using Microsoft.Win32;

namespace Orpheus.Launcher;

public partial class MainWindow : Window
{
    private readonly LaunchSession session = new();
    private readonly DispatcherTimer statusTimer = new() { Interval = TimeSpan.FromSeconds(1) };
    private LauncherSettings settings = LauncherSettings.Discover();
    private PathField[] fields = [];
    private bool busy;
    private bool closeAfterStop;
    private bool closingConfirmed;
    private string? activity;
    private bool activityError;

    public MainWindow() => InitializeComponent();

    internal bool StartServerOnLoad { get; init; }

    private async void OnLoaded(object sender, RoutedEventArgs args)
    {
        if (LauncherSettings.ProfileName is { } profile)
        {
            string displayName = profile == "Selecao de Herois 104319" ? "Hero Selection 104319" : profile;
            Title = $"ORPHEUS Launcher - {displayName}";
            TitleBrand.Text = $"ORPHEUS  ·  {displayName}";
        }
        var media = Path.Combine(LauncherSettings.SettingsRoot, "media");
        if (File.Exists(Path.Combine(media, "BigNoodleOblique.ttf")))
        {
            var directory = new Uri(media + Path.DirectorySeparatorChar);
            var font = Fonts.GetFontFamilies(directory).FirstOrDefault();
            if (font is not null)
                Resources["GameDisplay"] = font;
        }
        try
        {
            settings = LauncherSettings.Load();
            RefreshStatus();
            if (!File.Exists(settings.GamePath) || !File.Exists(settings.ServerPath))
                OpenSettings();
        }
        catch (Exception error)
        {
            OpenSettings();
            SettingsMessage(error.Message, error: true);
        }
        statusTimer.Tick += (_, _) => RefreshStatus();
        statusTimer.Start();
        if (StartServerOnLoad && HomeView.Visibility == Visibility.Visible)
            await RunHomeAction(StartServer);
    }

    private async void Play(object sender, RoutedEventArgs args)
    {
        await RunHomeAction(async () =>
        {
            await session.PlayAsync(settings, text => SetActivity(text));
            SetActivity(null);
        });
    }

    private async void ToggleServer(object sender, RoutedEventArgs args)
    {
        await RunHomeAction(async () =>
        {
            if (!session.OwnsServer || session.ServerConfigurationChanged(settings))
                await StartServer();
            else if (session.GameActive(settings))
                OpenStopConfirmation(close: false);
            else
                await StopServer();
        });
    }

    private async Task StartServer()
    {
        SetActivity("Starting local server…");
        await session.EnsureServerAsync(settings);
        SetActivity(null);
    }

    private async Task StopServer()
    {
        SetActivity("Stopping local server…");
        await session.StopServerAsync();
        SetActivity(null);
    }

    private async Task<bool> RunHomeAction(Func<Task> action, bool reloadSettings = true)
    {
        if (busy)
            return false;
        busy = true;
        try
        {
            if (reloadSettings)
                settings = LauncherSettings.Load();
            RefreshStatus();
            await action();
            return true;
        }
        catch (Exception error)
        {
            SetActivity(error.Message, error: true);
            if (SettingsView.Visibility == Visibility.Visible)
                SettingsMessage(error.Message, error: true);
            return false;
        }
        finally
        {
            busy = false;
            RefreshStatus();
        }
    }

    private void SetActivity(string? message, bool error = false)
    {
        activity = message;
        activityError = error;
        RefreshStatus();
    }

    private void RefreshStatus()
    {
        ServerStatus server;
        bool gameRunning;
        bool updatePending = false;
        string? inspectionError = null;
        try
        {
            if (!busy && HomeView.Visibility == Visibility.Visible)
                settings = LauncherSettings.Load();
            server = session.Inspect(settings);
            gameRunning = session.GameActive(settings);
            updatePending = session.ServerConfigurationChanged(settings);
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException
            or ArgumentException or NotSupportedException or System.Text.Json.JsonException or Win32Exception)
        {
            server = ServerStatus.Conflict;
            gameRunning = false;
            inspectionError = error.Message;
        }
        string title = server switch
        {
            ServerStatus.Online when updatePending => "Local server update available",
            ServerStatus.Online => "Local server online",
            ServerStatus.Starting => "Local server starting",
            ServerStatus.Conflict => "Local server unavailable",
            _ => "Local server offline"
        };
        StatusTitle.Text = title;
        StatusDot.Fill = (Brush)FindResource(server switch
        {
            ServerStatus.Online => "Online",
            ServerStatus.Starting => "Accent",
            ServerStatus.Conflict => "Error",
            _ => "MutedText"
        });
        Activity.Foreground = (Brush)FindResource(activityError || inspectionError is not null ? "Error" : "MutedText");
        Activity.Text = activity ?? inspectionError ?? (updatePending
            ? gameRunning ? "Close Overwatch to use the updated local server."
                : "Saved server settings changed. Press PLAY to restart."
            : gameRunning ? "Overwatch running"
                : server == ServerStatus.Conflict ? "Loopback port conflict" : "127.0.0.1");
        Activity.ToolTip = Activity.Text;
        PlayButton.Content = gameRunning && !updatePending ? "RUNNING" : "PLAY";
        PlayButton.IsEnabled = !busy && (!gameRunning || updatePending) && server != ServerStatus.Conflict;
        ServerButton.Content = updatePending ? "Restart server" : session.OwnsServer ? "Stop server" : "Start server";
        ServerButton.IsEnabled = !busy && (session.OwnsServer || server == ServerStatus.Offline);
        SettingsButton.IsEnabled = !busy && SettingsView.Visibility != Visibility.Visible;
    }

    private void ShowSettings(object sender, RoutedEventArgs args) => OpenSettings();

    private void OpenSettings()
    {
        fields =
        [
            new("Overwatch executable", settings.GamePath, "Executable|*.exe", "Overwatch.exe or installation folder"),
            new("ORPHEUS server", settings.ServerPath, "Executable|*.exe"),
            new("Runtime data", settings.RuntimePath),
            new("Relay library", settings.RelayPath, "Dynamic-link library|*.dll"),
            new("Python executable", settings.PythonPath, "Executable|*.exe"),
            new("Server state", settings.StatePath)
        ];
        PathsPanel.ItemsSource = fields;
        AmbientChat.IsChecked = settings.AmbientChat;
        AmbientChat.IsEnabled = false;
        AmbientChat.ToolTip = "The native server has no ambient chat option. This saved preference is kept for compatibility.";
        HomeView.Visibility = Visibility.Collapsed;
        SettingsView.Visibility = Visibility.Visible;
        SettingsMessage(string.Empty);
        VerifyButton.Focus();
        RefreshStatus();
    }

    private void ShowHome(object sender, RoutedEventArgs args) => OpenHome();

    private void OpenHome()
    {
        SettingsView.Visibility = Visibility.Collapsed;
        HomeView.Visibility = Visibility.Visible;
        RefreshStatus();
        PlayButton.Focus();
    }

    private void Browse(object sender, RoutedEventArgs args)
    {
        if (sender is not Button { DataContext: PathField field })
            return;
        var initial = Environment.ExpandEnvironmentVariables(field.Value.Trim().Trim('"'));
        if (field.Filter is null)
        {
            var dialog = new OpenFolderDialog { Title = field.Label };
            if (Directory.Exists(initial))
                dialog.InitialDirectory = initial;
            if (dialog.ShowDialog(this) == true)
                field.Value = dialog.FolderName;
        }
        else
        {
            var dialog = new OpenFileDialog { Title = field.Label, Filter = field.Filter, CheckFileExists = true };
            if (File.Exists(initial))
            {
                dialog.InitialDirectory = Path.GetDirectoryName(initial);
                dialog.FileName = Path.GetFileName(initial);
            }
            else if (Directory.Exists(initial))
            {
                dialog.InitialDirectory = initial;
            }
            if (dialog.ShowDialog(this) == true)
                field.Value = dialog.FileName;
        }
    }

    private LauncherSettings EditedSettings() =>
        new LauncherSettings(fields[0].Value, fields[1].Value, fields[2].Value,
            fields[3].Value, fields[4].Value, fields[5].Value, AmbientChat.IsChecked == true).Normalize();

    private async void Verify(object sender, RoutedEventArgs args)
    {
        busy = true;
        SaveButton.IsEnabled = VerifyButton.IsEnabled = CancelSettings.IsEnabled = false;
        SettingsMessage("Verifying files…");
        try
        {
            await LaunchSession.VerifyAsync(EditedSettings());
            SettingsMessage("Files verified.");
        }
        catch (Exception error)
        {
            SettingsMessage(error.Message, error: true);
        }
        finally
        {
            busy = false;
            SaveButton.IsEnabled = VerifyButton.IsEnabled = CancelSettings.IsEnabled = true;
            RefreshStatus();
        }
    }

    private void Save(object sender, RoutedEventArgs args)
    {
        try
        {
            var edited = EditedSettings();
            edited.Save();
            settings = edited;
            SetActivity(null);
            OpenHome();
        }
        catch (Exception error)
        {
            SettingsMessage(error.Message, error: true);
        }
    }

    private void SettingsMessage(string message, bool error = false)
    {
        SettingsStatus.Text = message;
        SettingsStatus.ToolTip = message;
        SettingsStatus.Foreground = (Brush)FindResource(error ? "Error" : "MutedText");
    }

    private void ShowLogs(object sender, RoutedEventArgs args)
    {
        try
        {
            Directory.CreateDirectory(LauncherSettings.LogDirectory);
            Process.Start(new ProcessStartInfo(LauncherSettings.LogDirectory) { UseShellExecute = true })?.Dispose();
        }
        catch (Exception error)
        {
            SetActivity(error.Message, error: true);
        }
    }

    private void Minimize(object sender, RoutedEventArgs args) => SystemCommands.MinimizeWindow(this);

    private void ToggleMaximize(object sender, RoutedEventArgs args)
    {
        if (WindowState == WindowState.Maximized)
            SystemCommands.RestoreWindow(this);
        else
            SystemCommands.MaximizeWindow(this);
    }

    private void CloseWindow(object sender, RoutedEventArgs args) => Close();

    private void OnClosing(object? sender, CancelEventArgs args)
    {
        if (closingConfirmed || !session.OwnsServer && !busy)
        {
            statusTimer.Stop();
            return;
        }
        args.Cancel = true;
        if (!busy)
            OpenStopConfirmation(close: true);
    }

    private void OpenStopConfirmation(bool close)
    {
        closeAfterStop = close;
        StopTitle.Text = close ? "Close launcher and stop server" : "Stop local server";
        ConfirmStopButton.Content = close ? "Stop and close" : "Stop server";
        ConfirmStop.Visibility = Visibility.Visible;
        CancelStopButton.Focus();
    }

    private void CancelStop(object sender, RoutedEventArgs args)
    {
        ConfirmStop.Visibility = Visibility.Collapsed;
        if (SettingsView.Visibility == Visibility.Visible)
            SaveButton.Focus();
        else
            ServerButton.Focus();
    }

    private async void ConfirmStopAction(object sender, RoutedEventArgs args)
    {
        ConfirmStop.Visibility = Visibility.Collapsed;
        if (await RunHomeAction(StopServer, reloadSettings: false) && closeAfterStop)
        {
            closingConfirmed = true;
            Close();
        }
    }

    private sealed class PathField(string label, string value, string? filter = null, string? hint = null)
        : INotifyPropertyChanged
    {
        private string text = value;
        public string Label { get; } = label;
        public string BrowseLabel => $"Browse for {Label}";
        public string? Filter { get; } = filter;
        public string? Hint { get; } = hint;
        public string Value
        {
            get => text;
            set
            {
                if (value == text)
                    return;
                text = value;
                PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(Value)));
            }
        }
        public event PropertyChangedEventHandler? PropertyChanged;
    }
}
