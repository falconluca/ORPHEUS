using System.Globalization;
using System.Runtime.Loader;
using System.Security;
using System.Text;
using DataTool;
using DataTool.Helper;
using DataTool.ToolLogic.Render;
using DragonLib.Indent;
using DragonLib.XML;
using TankLib;
using TankLib.STU;
using TankLib.STU.Types;
using Tool = DataTool.Program;

internal static class Program
{
    private const int TargetBuild = 104319;

    internal static uint FirstEntity(STUMapHeader header)
    {
        static uint Count(STUMapHeader h, TankLib.Enums.teMAP_PLACEABLE_TYPE kind)
        {
            using var stream = IO.OpenFile(h.GetChunkKey(kind));
            if (stream == null || stream.Length < 16) return 0;
            using var reader = new BinaryReader(stream);
            uint count = reader.ReadUInt32();
            reader.ReadUInt32();
            return reader.ReadUInt32() != 0 && reader.ReadUInt32() == 0 ? count : 0;
        }
        return checked(Count(header, TankLib.Enums.teMAP_PLACEABLE_TYPE.LIGHT)
                     + Count(header, TankLib.Enums.teMAP_PLACEABLE_TYPE.AREA));
    }

    private static int Main(string[] args)
    {
        if (args.Length != 4)
        {
            Console.Error.WriteLine("Usage: MapEntities <DataTool dir> <install> <map hex | --spawn-visuals | --hero-rooms | --fall-heights | --health-packs> <output dir>");
            return 2;
        }
        try
        {
            var assemblies = Path.GetFullPath(args[0]);
            AssemblyLoadContext.Default.Resolving += (context, name) =>
            {
                var path = Path.Combine(assemblies, name.Name + ".dll");
                return File.Exists(path) ? context.LoadFromAssemblyPath(path) : null;
            };
            var install = Path.GetFullPath(args[1]);
            var output = Path.GetFullPath(args[3]);
            InitStorage(install);
            if (args[2] == "--hero-rooms")
                HeroRooms.Export(output);
            else if (args[2] == "--spawn-visuals")
                SpawnVisuals.Export(output);
            else if (args[2] == "--fall-heights")
                ExportFallHeights(output);
            else if (args[2] == "--health-packs")
                HealthPacks.Export(output);
            else
                Export(uint.Parse(args[2], NumberStyles.AllowHexSpecifier, CultureInfo.InvariantCulture), output);
            return 0;
        }
        catch (Exception error)
        {
            Console.Error.WriteLine(error);
            return 1;
        }
    }

    private static string StripXmlDeclaration(string xml)
    {
        var trimmed = xml.TrimStart();
        if (trimmed.StartsWith("<?xml", StringComparison.Ordinal))
        {
            int end = trimmed.IndexOf("?>", StringComparison.Ordinal);
            if (end >= 0) return trimmed[(end + 2)..].TrimStart();
        }
        return trimmed;
    }

    private static void ExportFallHeights(string output)
    {
        // The compiled 104319 map record (.002), including map variants.
        const int recordSize = 912;
        const int fallHeightOffset = 0x204;
        var heights = new SortedDictionary<string, float>();
        foreach (ulong key in Tool.TrackedFiles[0x9F].Order())
        {
            var header = STUHelper.GetInstance<STUMapHeader>(key);
            if (header == null || (ulong)header.m_map == 0) continue;
            var map = $"0x{(ulong)header.m_map:X16}";
            if (heights.ContainsKey(map)) continue;
            using var stream = IO.OpenFile(header.m_map);
            if (stream == null) continue;
            if (stream.Length != recordSize)
                throw new InvalidDataException($"Unexpected 104319 map record size for {map}.");
            stream.Position = fallHeightOffset;
            using var reader = new BinaryReader(stream);
            float height = reader.ReadSingle();
            if (!float.IsFinite(height))
                throw new InvalidDataException($"Nonfinite 104319 fall height for {map}.");
            heights.Add(map, height);
        }
        Directory.CreateDirectory(output);
        File.WriteAllText(Path.Combine(output, "fall-heights.json"), System.Text.Json.JsonSerializer.Serialize(heights));
        Console.WriteLine($"Read the fall height in {heights.Count} map records.");
    }

    private static void InitStorage(string install)
    {
        Tool.Flags = new ToolFlags
        {
            OverwatchDirectory = install,
            Language = "enUS",
            SpeechLanguage = "enUS",
            NoLanguageRegistry = true,
            Online = false,
            UseCache = false,
            CacheCDNData = false,
            TryManifestFallback = false,
            SkipKeys = true,
        };
        Tool.InitStorage(false);
        if (Tool.BuildVersion != TargetBuild)
            throw new InvalidDataException($"Expected build {TargetBuild}, found {Tool.BuildVersion}.");
    }

    private static void Export(uint mapIndex, string outputDir)
    {
        if (Path.Exists(outputDir))
            throw new IOException($"Choose a new output directory: {outputDir}");
        STUMapHeader? header = null;
        ulong headerKey = 0;
        foreach (var key in Tool.TrackedFiles[0x9F].Order())
        {
            var h = STUHelper.GetInstance<STUMapHeader>(key);
            if (h != null && (teResourceGUID.Index(h.m_map) & 0xFFFFFFFFUL) == mapIndex)
            {
                header = h;
                headerKey = key;
                break;
            }
        }
        if (header == null)
            throw new InvalidDataException($"No 09F map header found for map 0x{mapIndex:X4}.");

        var pdata = DataTool.SaveLogic.Map.GetPlaceableData(header, TankLib.Enums.teMAP_PLACEABLE_TYPE.ENTITY)
            ?? throw new InvalidDataException($"Map 0x{mapIndex:X4} has no ENTITY placeable data.");

        var rawDir = Path.Combine(outputDir, "raw");
        var entsDir = Path.Combine(outputDir, "ents");
        Directory.CreateDirectory(rawDir);
        Directory.CreateDirectory(entsDir);

        int chunkCount = 0;
        foreach (var key in Tool.TrackedFiles[0xBC].Order())
        {
            if ((teResourceGUID.Index(key) & 0xFFFFFFFFUL) != mapIndex) continue;
            using var stream = IO.OpenFile(key);
            if (stream == null) continue;
            var chunkPath = Path.Combine(rawDir, teResourceGUID.AsString(key));
            using var file = File.Open(chunkPath, FileMode.CreateNew, FileAccess.Write);
            stream.CopyTo(file);
            chunkCount++;
        }
        if (chunkCount == 0)
            throw new InvalidDataException($"No 0BC placeable chunks exported for map 0x{mapIndex:X4}.");

        var settings = new DragonMLSettings
        {
            TypeSerializers = new Dictionary<Type, IDragonMLSerializer>
            {
                [typeof(teStructuredDataAssetRef<>)] = new teResourceGUIDSerializer(),
                [typeof(Guid)] = new GuidSerializer(),
            },
        };
        settings.Namespaces["tank"] = settings.Namespaces["hml"] = "https://yretenai.com/dragonml/v1";

        var worldBuilder = new StringBuilder();
        var mapEntsBuilder = new StringBuilder();
        worldBuilder.AppendLine("<entities>");
        mapEntsBuilder.AppendLine("<entities>");

        int entityIndex = 0;
        foreach (var placeable in pdata.Placeables)
        {
            if (placeable is not teMapPlaceableEntity entity) continue;
            var defName = teResourceGUID.AsString(entity.Header.EntityDefinition);
            worldBuilder.AppendLine($"  <entity index=\"{entityIndex}\" definition=\"{defName}\">");
            mapEntsBuilder.AppendLine($"  <entity index=\"{entityIndex}\" definition=\"{defName}\">");
            if (entity.InstanceData != null)
            {
                foreach (var comp in entity.InstanceData)
                {
                    if (comp == null)
                        throw new InvalidDataException($"Map 0x{mapIndex:X4} entity {entityIndex} has an undecodable component.");
                    var body = StripXmlDeclaration(DragonML.Print(comp, settings) ?? "");
                    worldBuilder.AppendLine(body);
                    mapEntsBuilder.AppendLine("<?xml version=\"1.0\" encoding=\"utf-8\"?>");
                    mapEntsBuilder.AppendLine(body);
                }
            }
            worldBuilder.AppendLine("  </entity>");
            mapEntsBuilder.AppendLine("  </entity>");
            entityIndex++;
        }

        worldBuilder.AppendLine("</entities>");
        mapEntsBuilder.AppendLine("</entities>");

        File.WriteAllText(Path.Combine(outputDir, "entities_world.xml"), worldBuilder.ToString(), Encoding.UTF8);
        var headerIndex = teResourceGUID.Index(headerKey) & 0xFFFFFFFFUL;
        File.WriteAllText(
            Path.Combine(entsDir, $"{headerIndex:X}_entities.xml"),
            mapEntsBuilder.ToString(),
            Encoding.UTF8
        );
        Console.WriteLine($"Exported map 0x{mapIndex:X4}: {chunkCount} 0BC chunks and {entityIndex} entity placements.");
    }

    private sealed class GuidSerializer : IDragonMLSerializer
    {
        public DragonMLType OverrideTarget => DragonMLType.Object;

        public object Print(
            object? value,
            Dictionary<object, int> visited,
            IndentHelperBase indent,
            string? fieldName,
            DragonMLSettings settings
        )
        {
            if (value is not Guid guid)
                throw new InvalidDataException("Expected a System.Guid value.");
            var name = fieldName == null ? "" : $" dragon:name=\"{SecurityElement.Escape(fieldName)}\"";
            if (!visited.TryGetValue(value, out var id))
            {
                id = visited.Count;
                visited.Add(value, id);
            }
            var identity = settings.UseRefId ? $" dragon:id=\"{id}\"" : "";
            return $"{indent}<Guid{identity}{name}>{guid:D}</Guid>\n";
        }
    }
}
