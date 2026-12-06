using System.Text.Json;
using DataTool.Helper;
using TankLib;
using TankLib.STU;
using TankLib.STU.Types;
using Tool = DataTool.Program;
using Kind = TankLib.Enums.teMAP_PLACEABLE_TYPE;

internal static class HeroRooms
{
    private sealed record Room(int? team, float[][] boxes, string[]? modes);
    internal static void Export(string output)
    {
        var modeIds = new Dictionary<ulong, List<string>>();
        foreach (ulong key in Tool.TrackedFiles[0xC5].Order())
            foreach (var id in STUHelper.GetInstance<STUGameMode>(key)?.m_A43573F4 ?? [])
            {
                if (!modeIds.TryGetValue(id, out var modes)) modeIds[id] = modes = [];
                modes.Add($"0x{key:X16}");
            }
        var maps = new SortedDictionary<string, List<Room>>();
        foreach (ulong headerKey in Tool.TrackedFiles[0x9F].Order())
        {
            var header = STUHelper.GetInstance<STUMapHeader>(headerKey);
            if (header == null || (ulong)header.m_map == 0) continue;
            string map = $"0x{(ulong)header.m_map:X16}";
            if (maps.ContainsKey(map)) continue;
            var areas = ReadAreas(header);
            using var stream = IO.OpenFile(header.GetChunkKey(Kind.ENTITY));
            if (stream == null || stream.Length < 16) continue;
            var entities = new teMapPlaceableData(stream, Kind.ENTITY);
            var rooms = new List<Room>();
            foreach (var entity in entities.Placeables.OfType<teMapPlaceableEntity>())
            {
                var link = (entity.InstanceData ?? []).OfType<STUTargetTagInstanceData>().FirstOrDefault();
                if (link == null || !areas.TryGetValue(link.m_2746D7E4.Value, out var boxes)) continue;
                var root = STUHelper.GetInstance<STUEntityDefinition>(entity.Header.EntityDefinition)?
                    .m_componentMap?.Values.OfType<STUStatescriptComponent>().FirstOrDefault();
                var overrides = (entity.InstanceData ?? []).OfType<STUStatescriptComponentInstanceData>()
                    .SelectMany(s => (s.m_6D10093E ?? []).Concat(s.m_84D0983B ?? []));
                var groups = (root?.m_B634821A ?? []).Concat(overrides).GroupBy(g => (ulong)g.m_graph);
                foreach (var group in groups.Where(g => g.Key == 0x0580000000000D62UL))
                {
                    var teamValue = group.SelectMany(g => g.m_1EB5A024 ?? [])
                        .LastOrDefault(v => teResourceGUID.Index(v.m_0D09D2D9) == 0x6F1)?.m_value;
                    // In objective modes 0D62 receives the active room's team in
                    // message0724; its schema default is -1. A missing static team
                    // therefore remains dynamic. The server requires the current
                    // allied spawn inside the same AREA before permitting a change.
                    int? team = teamValue switch {
                        null => null,
                        STU_BD6CC023 literal when (int)literal.m_6CE7A900 == -1 => null,
                        STU_BD6CC023 literal when (int)literal.m_6CE7A900 is 0 or 1
                            => (int)literal.m_6CE7A900,
                        _ => throw new InvalidDataException($"Unsupported room team config in {map}."),
                    };
                    ulong id = entity.Header.Identifier1;
                    string[]? modes = id == 0 ? null : modeIds.GetValueOrDefault(id)?.Distinct().ToArray() ?? [];
                    rooms.Add(new(team, boxes, modes));
                }
            }
            maps[map] = rooms;
        }
        Directory.CreateDirectory(output);
        File.WriteAllText(Path.Combine(output, "hero-rooms.json"), JsonSerializer.Serialize(maps));
        Console.WriteLine($"Read {maps.Values.Sum(rows => rows.Count)} authored healing rooms in {maps.Count} maps.");
    }

    private static Dictionary<Guid, float[][]> ReadAreas(STUMapHeader header)
    {
        var areas = new Dictionary<Guid, float[][]>();
        using var stream = IO.OpenFile(header.GetChunkKey(Kind.AREA));
        if (stream == null || stream.Length < 16) return areas;
        using var reader = new BinaryReader(stream);
        uint count = reader.ReadUInt32(); reader.ReadUInt32();
        long offset = reader.ReadUInt32(); reader.ReadUInt32();
        for (uint i = 0; i < count; i++)
        {
            if (offset < 16 || offset + 68 > stream.Length) throw new InvalidDataException("Truncated 104319 AREA.");
            stream.Position = offset;
            var id = new Guid(reader.ReadBytes(16));
            stream.Position = offset + 20;
            uint size = reader.ReadUInt32();
            long body = offset + 24, end = offset + size;
            if (size < 68 || end > stream.Length) throw new InvalidDataException("Invalid 104319 AREA size.");
            stream.Position = body + 12;
            ushort boxes = reader.ReadUInt16();
            bool others = false;
            for (int j = 0; j < 4; j++) others |= reader.ReadUInt16() != 0;
            stream.Position = body + 24;
            long start = body + reader.ReadUInt32();
            if (boxes > 0 && !others && start >= body + 44 && start <= end - boxes * 40L)
            {
                stream.Position = start;
                var bounds = new float[boxes][];
                for (int j = 0; j < boxes; j++)
                {
                    bounds[j] = Enumerable.Range(0, 10).Select(_ => reader.ReadSingle()).ToArray();
                    if (!bounds[j].All(float.IsFinite)) throw new InvalidDataException("Nonfinite AREA bounds.");
                }
                areas[id] = bounds;
            }
            offset = end;
        }
        return areas;
    }
}
