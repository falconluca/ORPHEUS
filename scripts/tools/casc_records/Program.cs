using System.Globalization;
using System.Reflection;
using System.Runtime.Loader;
using System.Security.Cryptography;
using System.Text.Json;
using System.Text.RegularExpressions;
using DataTool;
using TACTLib.Core;
using TACTLib.Core.Product.Tank;
using TankLib;
using TankLib.STU;
using TankLib.STU.Types;
using Tool = DataTool.Program;

internal static class Program
{
    private const int TargetBuild = 104319;
    private static readonly Regex ChunkPattern = new(@"^0x0DD000(?:0B|11)[0-9a-fA-F]{8}$", RegexOptions.Compiled);
    private static readonly Regex AssetPattern = new(@"^0x(?:0400|0D00)[0-9a-fA-F]{12}$", RegexOptions.Compiled);
    private static readonly Regex CommitPattern = new(@"\+7afe5f52(?:706e7002ed8c2717299cd60846f3fa3a)?$", RegexOptions.Compiled);

    private static int Main(string[] args)
    {
        if (args.Length < 7)
        {
            Console.Error.WriteLine(
                "Usage: CascRecords <DataTool dir> <install> <text locale> <speech locale> " +
                "<--map-chunks|--asset-guids|--guids-file> <value> --out <output.json> [--include-root-models]"
            );
            return 2;
        }
        try
        {
            var assemblies = Path.GetFullPath(args[0]);
            AssemblyLoadContext.Default.Resolving += (context, name) =>
            {
                var candidate = Path.Combine(assemblies, name.Name + ".dll");
                return File.Exists(candidate) ? context.LoadFromAssemblyPath(candidate) : null;
            };
            Run(args);
            return 0;
        }
        catch (Exception error)
        {
            Console.Error.WriteLine(error.Message);
            return 1;
        }
    }

    private static void Run(string[] args)
    {
        var install = Path.GetFullPath(args[1]);
        var textLocale = args[2];
        var speechLocale = args[3];
        string? mode = null;
        string? value = null;
        string? outputPath = null;
        var includeRootModels = false;

        for (var i = 4; i < args.Length; i++)
        {
            switch (args[i])
            {
                case "--map-chunks":
                case "--asset-guids":
                case "--guids-file":
                    if (mode != null || i + 1 >= args.Length)
                        throw new ArgumentException($"Invalid or duplicate selector argument: {args[i]}");
                    mode = args[i];
                    value = args[++i];
                    break;
                case "--out":
                    if (outputPath != null || i + 1 >= args.Length)
                        throw new ArgumentException("Missing or duplicate --out path.");
                    outputPath = Path.GetFullPath(args[++i]);
                    break;
                case "--include-root-models":
                    includeRootModels = true;
                    break;
                default:
                    throw new ArgumentException($"Unknown argument: {args[i]}");
            }
        }

        if (mode == null || string.IsNullOrWhiteSpace(value) || string.IsNullOrWhiteSpace(outputPath))
            throw new ArgumentException("A GUID selector and --out path are required.");
        if (mode == "--map-chunks" && includeRootModels)
            throw new ArgumentException("--include-root-models cannot be combined with --map-chunks.");

        var requested = ParseRequestedGuids(mode, value);
        Export(install, textLocale, speechLocale, requested, includeRootModels, outputPath);
    }

    private static SortedSet<ulong> ParseRequestedGuids(string mode, string value)
    {
        IEnumerable<string> tokens = mode == "--guids-file"
            ? File.ReadAllLines(value).Select(line => line.Trim()).Where(line => line.Length > 0)
            : value.Split(',', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries);

        var pattern = mode == "--map-chunks" ? ChunkPattern : AssetPattern;
        var pending = new SortedSet<ulong>();
        foreach (var token in tokens)
        {
            if (!pattern.IsMatch(token))
                throw new ArgumentException($"Invalid GUID for {mode}: {token}");
            pending.Add(ulong.Parse(token.AsSpan(2), NumberStyles.AllowHexSpecifier, CultureInfo.InvariantCulture));
        }
        if (pending.Count == 0)
            throw new ArgumentException("No GUIDs were supplied.");
        return pending;
    }

    private static void Export(
        string install,
        string textLocale,
        string speechLocale,
        SortedSet<ulong> pending,
        bool includeRootModels,
        string outputPath
    )
    {
        var version = typeof(Tool).Assembly
            .GetCustomAttribute<AssemblyInformationalVersionAttribute>()
            ?.InformationalVersion ?? "";
        if (!CommitPattern.IsMatch(version))
            throw new InvalidDataException($"DataTool build {version} does not match the required OWLib revision 7afe5f52.");

        Tool.Flags = new ToolFlags
        {
            OverwatchDirectory = install,
            Language = textLocale,
            SpeechLanguage = speechLocale,
            NoLanguageRegistry = true,
            SkipKeys = true,
            UseCache = false,
            CacheCDNData = false,
            TryManifestFallback = false,
            Online = false,
        };

        var originalOut = Console.Out;
        try
        {
            Console.SetOut(TextWriter.Null);
            Tool.InitStorage(false);
        }
        finally
        {
            Console.SetOut(originalOut);
        }

        if (Tool.BuildVersion != TargetBuild)
            throw new InvalidDataException($"Expected build {TargetBuild}, got {Tool.BuildVersion}.");

        var client = Tool.Client ?? throw new InvalidDataException("TACT client storage failed to initialize.");
        var handler = Tool.TankHandler ?? throw new InvalidDataException("Tank product handler failed to initialize.");
        var lookupField = handler.GetType().GetField(
            "m_hackedBundleLookup",
            BindingFlags.NonPublic | BindingFlags.Instance
        );
        if (lookupField?.GetValue(handler) is not Dictionary<ulong, ulong> bundles)
            throw new InvalidDataException("The pinned TACTLib TRG bundle index is unavailable.");

        var encoding = client.EncodingHandler ?? throw new InvalidDataException("TACT encoding handler is unavailable.");

        ContentManifestFile.HashData GetManifestRecord(ulong id)
        {
            if (!handler.m_assets.ContainsKey(id))
                throw new InvalidDataException($"Asset 0x{id:X16} is absent from the local asset table.");
            var manifest = handler.GetContentManifestForAsset(id);
            if (manifest == null || !manifest.Exists(id))
                throw new InvalidDataException($"Asset 0x{id:X16} is absent from its content manifest.");
            return manifest.GetHashData(id);
        }

        static void AssertContent(Stream? stream, long size, string ckey, ulong id)
        {
            if (stream == null || stream.Length != size)
                throw new InvalidDataException($"Missing content or size mismatch for 0x{id:X16}.");
            var actual = Convert.ToHexString(MD5.HashData(stream));
            if (!string.Equals(actual, ckey, StringComparison.OrdinalIgnoreCase))
                throw new InvalidDataException($"Content key mismatch for 0x{id:X16}.");
            stream.Position = 0;
        }

        (Stream Stream, Dictionary<string, object> Record) OpenEncodedRecord(ulong id, ContentManifestFile.HashData content)
        {
            if (!encoding.TryGetEncodingEntry(content.ContentKey, out EncodingHandler.CKeyEntry entry))
                throw new InvalidDataException($"No encoding entry for 0x{id:X16}.");
            var ckey = content.ContentKey.ToHexString().ToLowerInvariant();
            var stream = client.OpenEKey(entry.EKey);
            try
            {
                AssertContent(stream, content.Size, ckey, id);
                var record = new Dictionary<string, object>(3)
                {
                    ["ckey"] = ckey,
                    ["ekey"] = entry.EKey.ToHexString().ToLowerInvariant(),
                    ["size"] = content.Size,
                };
                return (stream!, record);
            }
            catch
            {
                stream?.Dispose();
                throw;
            }
        }

        (Stream Stream, Dictionary<string, object> Record) OpenAssetRecord(ulong id)
        {
            var content = GetManifestRecord(id);
            if (!bundles.TryGetValue(id, out var container))
                return OpenEncodedRecord(id, content);

            var (containerStream, containerRecord) = OpenEncodedRecord(container, GetManifestRecord(container));
            byte[] bytes;
            using (containerStream)
            {
                if (containerStream is MemoryStream mem)
                {
                    bytes = mem.ToArray();
                }
                else
                {
                    using var copy = new MemoryStream();
                    containerStream.CopyTo(copy);
                    bytes = copy.ToArray();
                }
            }

            var bundle = new Bundle(new MemoryStream(bytes, false), true);
            var matches = bundle.Entries.Where(entry => entry.GUID == id).ToArray();
            if (matches.Length != 1)
                throw new InvalidDataException($"Bundle 0x{container:X16} must contain exactly one entry for 0x{id:X16}.");

            var offset = (long)matches[0].Offset;
            if (offset < 0 || offset > bytes.Length || content.Size > bytes.Length - offset)
                throw new InvalidDataException($"Asset 0x{id:X16} extends beyond its bundle.");

            var ckey = content.ContentKey.ToHexString().ToLowerInvariant();
            var slice = new MemoryStream(bytes, (int)offset, (int)content.Size, false);
            try
            {
                AssertContent(slice, content.Size, ckey, id);
                containerRecord["offset"] = offset;
                var record = new Dictionary<string, object>(3)
                {
                    ["ckey"] = ckey,
                    ["size"] = content.Size,
                    ["bundle"] = containerRecord,
                };
                return (slice, record);
            }
            catch
            {
                slice.Dispose();
                throw;
            }
        }

        var records = new SortedDictionary<string, Dictionary<string, object>>(StringComparer.Ordinal);
        while (pending.Count > 0)
        {
            var id = pending.Min;
            pending.Remove(id);
            var guid = $"0x{id:X16}";
            if (records.ContainsKey(guid))
                continue;

            var (stream, record) = OpenAssetRecord(id);
            using (stream)
            {
                if (includeRootModels && teResourceGUID.Type(id) == 0x003)
                {
                    using var stu = new teStructuredData(stream, true);
                    if (stu.Instances.Length == 0 || stu.Instances[0] is not STUEntityDefinition definition)
                        throw new InvalidDataException($"Expected STUEntityDefinition for {guid}.");
                    if (definition.m_componentMap != null)
                    {
                        foreach (var component in definition.m_componentMap.Values)
                        {
                            if (component is not STUModelComponent modelComponent)
                                continue;
                            var model = (ulong)modelComponent.m_model.GUID;
                            if (model == 0)
                                continue;
                            if ((model >> 48) != 0x0D00)
                                throw new InvalidDataException($"Root model for {guid} is not a 00C asset.");
                            pending.Add(model);
                        }
                    }
                }
                records[guid] = record;
            }
        }

        var parent = Path.GetDirectoryName(outputPath);
        if (!string.IsNullOrEmpty(parent))
            Directory.CreateDirectory(parent);
        var payload = new Dictionary<string, object>(3)
        {
            ["schema"] = "orpheus-casc-records-v1",
            ["build"] = "1.74.0.0.104319",
            ["records"] = records,
        };
        using var outFile = File.Open(outputPath, FileMode.Create, FileAccess.Write);
        JsonSerializer.Serialize(outFile, payload, new JsonSerializerOptions { WriteIndented = true });
    }
}
