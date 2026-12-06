using System.Text.Json;
using DataTool.Helper;
using TankLib;
using TankLib.STU;
using TankLib.STU.Types;
using Tool = DataTool.Program;
using Kind = TankLib.Enums.teMAP_PLACEABLE_TYPE;

internal static class SpawnVisuals
{
    private sealed record Visual(uint placeable, uint graph, bool[] hidden, string[]? modes);

    internal static void Export(string output)
    {
        var modesById = new Dictionary<ulong, List<string>>();
        foreach (ulong key in Tool.TrackedFiles[0xC5].Order())
        {
            var mode = STUHelper.GetInstance<STUGameMode>(key);
            foreach (var id in mode?.m_A43573F4 ?? [])
            {
                if (!modesById.TryGetValue(id, out var modes)) modesById[id] = modes = [];
                modes.Add($"0x{key:X16}");
            }
        }
        var definitions = new Dictionary<ulong, STUStatescriptGraphWithOverrides[]>();
        var maps = new SortedDictionary<string, List<Visual>>();
        foreach (ulong headerKey in Tool.TrackedFiles[0x9F].Order())
        {
            var header = STUHelper.GetInstance<STUMapHeader>(headerKey);
            if (header == null || (ulong)header.m_map == 0) continue;
            var map = $"0x{(ulong)header.m_map:X16}";
            if (maps.ContainsKey(map)) continue;
            using var stream = IO.OpenFile(header.GetChunkKey(Kind.ENTITY));
            if (stream == null || stream.Length < 16) continue;
            var data = new teMapPlaceableData(stream, Kind.ENTITY);
            if (data.Placeables.Length == 0) continue;
            // TankLib closes the stream after reading its structured data. The client-owned
            // instance ID is in the 104319 entity header, outside TankLib's typed prefix.
            using var raw = IO.OpenFile(header.GetChunkKey(Kind.ENTITY));
            using var reader = new BinaryReader(raw);
            long offset = data.Header.PlaceableOffset;
            uint first = Program.FirstEntity(header);
            var visuals = new List<Visual>();
            for (int i = 0; i < data.Placeables.Length; i++)
            {
                var start = offset;
                offset = checked(offset + data.CommonStructures[i].Size);
                if (data.Placeables[i] is not teMapPlaceableEntity entity) continue;
                if (offset - start < 24 + 106 || offset > raw.Length)
                    throw new InvalidDataException($"Invalid entity header in {map} at {i}");
                raw.Position = start + 24 + 104;
                if (reader.ReadUInt16() != 0) continue;
                ulong identifier = entity.Header.Identifier1;
                string[]? allowed = null;
                if (identifier != 0)
                {
                    if (!modesById.TryGetValue(identifier, out var modes)) continue;
                    allowed = modes.Distinct().ToArray();
                }
                var definition = (ulong)entity.Header.EntityDefinition;
                if (!definitions.TryGetValue(definition, out var roots))
                {
                    var component = STUHelper.GetInstance<STUEntityDefinition>(definition)?.m_componentMap?
                        .Values.OfType<STUStatescriptComponent>().FirstOrDefault();
                    definitions[definition] = roots = component?.m_clientOnly == 0 ? component.m_B634821A ?? [] : [];
                }
                var instances = (entity.InstanceData ?? []).OfType<STUStatescriptComponentInstanceData>()
                    .SelectMany(s => (s.m_6D10093E ?? []).Concat(s.m_84D0983B ?? []));
                foreach (var group in roots.Concat(instances).GroupBy(g => (ulong)g.m_graph))
                {
                    if (group.Key is not (0x05800000000000F6UL or 0x0580000000000D73UL)) continue;
                    var flags = new Dictionary<uint, bool>();
                    foreach (var field in group.SelectMany(g => g.m_1EB5A024 ?? []))
                    {
                        uint id = (uint)teResourceGUID.Index(field.m_0D09D2D9);
                        if (id is (0x877 or 0x878 or 0x2A12 or 0x2A13) && field.m_value is STUConfigVarBool flag)
                            flags[id] = flag.m_value != 0;
                    }
                    if (flags.Count == 0) continue;
                    bool overlay = (uint)group.Key == 0xD73;
                    bool[] hidden = [
                        flags.GetValueOrDefault(0x877u) || (overlay && flags.GetValueOrDefault(0x2A13u)),
                        flags.GetValueOrDefault(0x878u) || (overlay && flags.GetValueOrDefault(0x2A12u)),
                    ];
                    visuals.Add(new(checked(first + (uint)i), (uint)group.Key, hidden, allowed));
                }
            }
            maps.Add(map, visuals);
        }
        Directory.CreateDirectory(output);
        File.WriteAllText(Path.Combine(output, "spawn-visuals.json"), JsonSerializer.Serialize(maps));
        Console.WriteLine($"Exported {maps.Values.Sum(rows => rows.Count)} room visuals across {maps.Count} maps.");
    }
}
