using System.IO;
using System.Text.Json;

namespace Orpheus.Launcher;

internal sealed record LauncherSettings(
    string GamePath,
    string ServerPath,
    string RuntimePath,
    string RelayPath,
    string PythonPath,
    string StatePath,
    bool AmbientChat)
{
    private static readonly JsonSerializerOptions Json = new() { WriteIndented = true };
    internal static readonly string LocalRoot = Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "ORPHEUS");
    internal static readonly string SettingsRoot = Path.Combine(LocalRoot, "launcher");
    internal static string? ProfileName { get; private set; }
    private static string ConfigDirectory => ProfileName is null
        ? SettingsRoot : Path.Combine(SettingsRoot, "profiles", ProfileName);
    internal static string LogDirectory => Path.Combine(ConfigDirectory, "logs");
    private static string SettingsPath => Path.Combine(ConfigDirectory, "settings.json");

    internal static void SelectProfile(string name)
    {
        if (name.Length is < 1 or > 60 || name != name.Trim()
            || !name.All(c => char.IsAsciiLetterOrDigit(c) || c is ' ' or '-' or '_'))
            throw new InvalidDataException("Invalid launcher profile name.");
        ProfileName = name;
    }

    internal static LauncherSettings Discover()
    {
        string root = ProjectRoot();
        string documents = Environment.GetFolderPath(Environment.SpecialFolder.MyDocuments);
        return new(
            Path.Combine(documents, "Overwatch", "_retail_", "Overwatch.exe"),
            Path.Combine(root, "target", "release", "orpheus_server.exe"),
            Path.Combine(LocalRoot, "runtime-104319"),
            Path.Combine(root, "relay", "owwfd_relay.dll"),
            Path.Combine(root, "ORPHEUS-main", ".venv", "Scripts", "python.exe"),
            Path.Combine(LocalRoot, "state"),
            AmbientChat: true);
    }

    internal static LauncherSettings Load()
    {
        if (!File.Exists(SettingsPath))
            return ProfileName is null ? Discover()
                : throw new FileNotFoundException($"Launcher profile '{ProfileName}' is missing.", SettingsPath);
        return LoadFrom(SettingsPath);
    }

    internal static LauncherSettings LoadFrom(string path) =>
        (JsonSerializer.Deserialize<LauncherSettings>(File.ReadAllText(path), Json)
            ?? throw new InvalidDataException("Launcher settings are empty.")).Normalize();

    internal void Save()
    {
        Directory.CreateDirectory(ConfigDirectory);
        string temporary = Path.Combine(ConfigDirectory, $"settings-{Guid.NewGuid():N}.tmp");
        try
        {
            File.WriteAllText(temporary, JsonSerializer.Serialize(this, Json));
            File.Move(temporary, SettingsPath, overwrite: true);
        }
        finally
        {
            File.Delete(temporary);
        }
    }

    internal LauncherSettings Normalize()
    {
        string game = FullPath(GamePath, "Overwatch executable");
        if (Directory.Exists(game))
        {
            string direct = Path.Combine(game, "Overwatch.exe");
            game = File.Exists(direct) ? direct : Path.Combine(game, "_retail_", "Overwatch.exe");
        }
        return this with
        {
            GamePath = game,
            ServerPath = FullPath(ServerPath, "ORPHEUS server"),
            RuntimePath = FullPath(RuntimePath, "Runtime data"),
            RelayPath = FullPath(RelayPath, "Relay library"),
            PythonPath = FullPath(PythonPath, "Python executable"),
            StatePath = FullPath(StatePath, "Server state")
        };
    }

    private static string FullPath(string value, string label)
    {
        if (string.IsNullOrWhiteSpace(value))
            throw new InvalidDataException($"{label} path required.");
        string expanded = Environment.ExpandEnvironmentVariables(value.Trim().Trim('"'));
        return Path.GetFullPath(expanded, ProjectRoot());
    }

    private static string ProjectRoot()
    {
        for (DirectoryInfo? folder = new(AppContext.BaseDirectory); folder != null; folder = folder.Parent)
        {
            if (File.Exists(Path.Combine(folder.FullName, "Cargo.toml"))
                && Directory.Exists(Path.Combine(folder.FullName, "relay")))
                return folder.FullName;
        }
        return AppContext.BaseDirectory;
    }
}
