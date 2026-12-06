using System.Text.Json;
using DataTool.Helper;
using TankLib;
using TankLib.STU;
using TankLib.STU.Types;
using Tool = DataTool.Program;
using Kind = TankLib.Enums.teMAP_PLACEABLE_TYPE;

internal static class HealthPacks
{
    // Both templates play graph 0046. Their roots 0216/0217 pass 250/75 HP respectively.
    private const ulong Large = 0x0400000000000FC2UL, Small = 0x0400000000000FC3UL;
    private sealed record Pack(uint placeable, float[] position, bool mega, ushort client_id, string[]? modes);

    internal static void Export(string output)
    {
        var modes = new Dictionary<ulong, SortedSet<string>>();
        foreach (ulong key in Tool.TrackedFiles[0xC5].Order())
        {
            var mode = STUHelper.GetInstance<STUGameMode>(key);
            foreach (var id in mode?.m_A43573F4 ?? [])
            {
                if (!modes.TryGetValue(id, out var allowed)) modes.Add(id, allowed = []);
                allowed.Add($"0x{key:X16}");
            }
        }
        var headers = new Dictionary<ulong, STUMapHeader>();
        foreach (ulong key in Tool.TrackedFiles[0x9F].Order())
        {
            var header = STUHelper.GetInstance<STUMapHeader>(key);
            if (header != null && (ulong)header.m_map != 0) headers.TryAdd(header.m_map, header);
        }
        var maps = new SortedDictionary<string, List<Pack>>();
        foreach (var (map, header) in headers)
        {
            var rows = Read(header, modes);
            if (rows == null && headers.TryGetValue(header.m_baseMap, out var basis)) rows = Read(basis, modes);
            maps.Add($"0x{map:X16}", rows ?? []);
        }
        Directory.CreateDirectory(output);
        File.WriteAllText(Path.Combine(output, "health-packs.json"), JsonSerializer.Serialize(maps));
        Console.WriteLine($"Read {maps.Values.Sum(list => list.Count)} health pack placements in {maps.Count} maps.");
    }

    private static List<Pack>? Read(STUMapHeader header, Dictionary<ulong, SortedSet<string>> modes)
    {
        using var stream = IO.OpenFile(header.GetChunkKey(Kind.ENTITY));
        if (stream == null || stream.Length < 16) return null;
        using var reader = new BinaryReader(stream);
        uint count = reader.ReadUInt32();
        reader.ReadUInt32();
        long start = reader.ReadUInt32();
        if (count == 0 || start == 0 || reader.ReadUInt32() != 0) return null;
        var packs = new List<Pack>();
        // The client's flat placement list begins with its lights and areas.
        uint first = Program.FirstEntity(header);
        for (uint i = 0; i < count; i++)
        {
            if (start + 130 > stream.Length) throw new InvalidDataException($"Truncated placement {i} in {header.m_map}.");
            stream.Position = start + 20;
            uint size = reader.ReadUInt32();
            if (size < 130 || start + size > stream.Length)
                throw new InvalidDataException($"Invalid placement {i} in {header.m_map}.");
            ulong definition = reader.ReadUInt64();
            if (definition is Large or Small)
            {
                ulong identifier = reader.ReadUInt64();
                stream.Position = start + 24 + 24;
                float[] pos = [reader.ReadSingle(), reader.ReadSingle(), reader.ReadSingle()];
                if (!pos.All(float.IsFinite)) throw new InvalidDataException($"Invalid pack position in {header.m_map}.");
                stream.Position = start + 24 + 104;
                string[]? allowed = identifier == 0 ? null : modes.GetValueOrDefault(identifier)?.ToArray() ?? [];
                packs.Add(new(checked(first + i), pos, definition == Large, reader.ReadUInt16(), allowed));
            }
            start += size;
        }
        return packs;
    }
}
