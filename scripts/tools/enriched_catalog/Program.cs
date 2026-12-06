using System.Globalization;
using System.Reflection;
using System.Runtime.Loader;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.Json.Serialization.Metadata;
using DataTool;
using DataTool.Helper;
using SharpDX;
using TankLib;
using TankLib.Chunks;
using TankLib.Math;
using TankLib.STU;
using TankLib.STU.Types;
using Tool = DataTool.Program;

internal static class Program
{
    private const int TargetBuild = 104319;
    private const ulong CategoryType = 0x0280000000000000UL;
    private const ulong AnyCategory = 0xFFFFFFFFFFFFFFFFUL;

    private static readonly ulong[] MultikillStimuli =
    [
        0x0EE000000000058AUL, // Double Kill
        0x0EE000000000058BUL, // Triple Kill
        0x0EE000000000058CUL, // Quadruple Kill
        0x0EE000000000058DUL, // Quintuple Kill
        0x0EE000000000058EUL, // Sextuple Kill
    ];

    private const ulong StimulusMinorHurt = 0x0EE0000000000003UL;
    private const ulong StimulusSevereHurt = 0x0EE0000000000004UL;
    private const ulong StimulusDeath = 0x0EE0000000000001UL;

    private static readonly ulong[] PracticeBotBodies =
    [
        0x0400000000001403UL,
        0x040000000000143EUL,
        0x040000000000146EUL,
        0x04000000000014A9UL,
        0x04000000000014D2UL,
        0x04000000000014EDUL,
    ];

    private static int Main(string[] args)
    {
        if (args.Length != 7)
        {
            Console.Error.WriteLine(
                "Usage: EnrichedCatalog <DataTool dir> <install> <text locale> <speech locale> " +
                "<game_movers_174.json> <map_environment_defaults.json> <new output directory>"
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
            Export(
                Path.GetFullPath(args[1]),
                args[2],
                args[3],
                Path.GetFullPath(args[4]),
                Path.GetFullPath(args[5]),
                Path.GetFullPath(args[6])
            );
            return 0;
        }
        catch (Exception error)
        {
            Console.Error.WriteLine(error);
            return 1;
        }
    }

    private static string Hex(ulong value) => $"0x{value:X16}";
    private static double R3(double v) => Math.Round(v, 3);
    private static double R4(double v) => Math.Round(v, 4);

    private static void Export(
        string install,
        string textLocale,
        string speechLocale,
        string moversPath,
        string mapDefaultsPath,
        string outputDir
    )
    {
        if (Path.Exists(outputDir))
            throw new IOException($"Choose a new output directory: {outputDir}");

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
        Tool.InitStorage(false);
        if (Tool.BuildVersion != TargetBuild)
            throw new InvalidDataException($"Expected build {TargetBuild}, found {Tool.BuildVersion}.");

        Directory.CreateDirectory(outputDir);
        var compactJson = new JsonSerializerOptions { WriteIndented = false, TypeInfoResolver = new DefaultJsonTypeInfoResolver() };
        var prettyJson = new JsonSerializerOptions { WriteIndented = true, TypeInfoResolver = new DefaultJsonTypeInfoResolver() };

        ExportEmotesAndTimings(outputDir, compactJson);
        ExportAssetCategoriesAndTextures(outputDir, compactJson);
        ExportCombatHurtVolumes(moversPath, outputDir, prettyJson);
        ExportCombatVoice(outputDir, prettyJson);
        ExportMapEnvironment(mapDefaultsPath, outputDir, prettyJson);
    }

    // ==================== 1. EMOTES & ANIMATION TIMING ====================
    private static void ExportEmotesAndTimings(string outputDir, JsonSerializerOptions jsonOpts)
    {
        var emoteAliases = new SortedDictionary<string, string>(StringComparer.Ordinal);
        var emoteBlendTrees = new SortedDictionary<string, string>(StringComparer.Ordinal);
        foreach (var key in Tool.TrackedFiles[0xA5].Order())
        {
            var emote = STUHelper.GetInstance<STUUnlock_Emote>(key);
            if (emote == null) continue;
            ulong alias = emote.m_emote;
            if (alias == 0 || teResourceGUID.Type(alias) != 0x14) continue;
            emoteAliases[Hex(key)] = Hex(alias);
            ulong blend = emote.m_emoteBlendTreeSet;
            if (blend != 0 && teResourceGUID.Type(blend) == 0x21)
                emoteBlendTrees[Hex(key)] = Hex(blend);
        }

        var categoryParents = new Dictionary<ulong, HashSet<uint>>();
        foreach (var key in Tool.TrackedFiles[0x15].Order())
        {
            var cat = STUHelper.GetInstance<STUAnimCategory>(key);
            if (cat == null) continue;
            categoryParents[key] = cat.m_0E5A577A != null
                ? new HashSet<uint>(cat.m_0E5A577A)
                : new HashSet<uint>();
        }

        var emoteDurations = new SortedDictionary<string, SortedDictionary<string, SortedDictionary<string, double>>>(StringComparer.Ordinal);
        var emoteScalars = new SortedDictionary<string, SortedDictionary<string, SortedDictionary<string, JsonElement>>>(StringComparer.Ordinal);

        foreach (var key in Tool.TrackedFiles[0x21].Order())
        {
            var set = STUHelper.GetInstance<STUAnimBlendTreeSet>(key);
            if (set?.m_253EE7C8 == null || set.m_blendTreeItems == null || set.m_253EE7C8.Length != set.m_blendTreeItems.Length)
                continue;
            var durMap = new SortedDictionary<string, SortedDictionary<string, double>>(StringComparer.Ordinal);
            var sclMap = new SortedDictionary<string, SortedDictionary<string, JsonElement>>(StringComparer.Ordinal);

            for (int i = 0; i < set.m_253EE7C8.Length; i++)
            {
                ulong alias = set.m_253EE7C8[i];
                if ((alias >> 48) != 0x0C80 || (alias & 0xFFFFFFFFUL) == 0) continue;
                if (set.m_blendTreeItems[i]?.m_gameData is not STU_7D00A73D gd) continue;

                var dKeys = new HashSet<uint>();
                var dTree = BuildTree<double>(set, gd, FirstAnimNode(gd), dKeys, (_, d, n) => PrimaryDuration(d, n));
                if (dTree != null)
                {
                    var cats = new SortedDictionary<string, double>(StringComparer.Ordinal);
                    if (dTree is double lit)
                    {
                        cats[Hex(AnyCategory)] = lit;
                    }
                    else
                    {
                        var cands = new Dictionary<ulong, HashSet<uint>> { [0] = [] };
                        bool strict = dKeys.All(k => (k & 0x80000000u) != 0);
                        if (strict)
                        {
                            foreach (var k in dKeys) cands[CategoryType | (k & 0x7FFFFFFFu)] = [];
                        }
                        else
                        {
                            foreach (var kv in categoryParents) cands[kv.Key] = kv.Value;
                        }
                        foreach (var kv in cands.OrderBy(p => p.Key))
                        {
                            var v = SelectBranch<double>(dTree, kv.Key, kv.Value);
                            if (v.HasValue) cats[Hex(kv.Key)] = v.Value;
                        }
                        if (strict && cats.Count == cands.Count && cats.TryGetValue(Hex(0), out var defVal))
                            cats[Hex(AnyCategory)] = defVal;
                    }
                    if (cats.Count > 0) durMap[Hex(alias)] = cats;
                }

                var sKeys = new HashSet<uint>();
                var sTree = BuildTree<(int dummy, string json)>(set, gd, FirstAnimNode(gd), sKeys, (s, _, n) =>
                {
                    var res = PrimaryScalar(s, n);
                    if (!res.HasValue) return null;
                    return (0, JsonSerializer.Serialize(new { times = res.Value.times, values = res.Value.values }));
                });
                if (sTree != null)
                {
                    var cats = new SortedDictionary<string, JsonElement>(StringComparer.Ordinal);
                    if (sTree is ValueTuple<int, string> lit)
                    {
                        cats[Hex(AnyCategory)] = JsonSerializer.Deserialize<JsonElement>(lit.Item2);
                    }
                    else
                    {
                        var cands = new Dictionary<ulong, HashSet<uint>> { [0] = [] };
                        bool strict = sKeys.All(k => (k & 0x80000000u) != 0);
                        if (strict)
                        {
                            foreach (var k in sKeys) cands[CategoryType | (k & 0x7FFFFFFFu)] = [];
                        }
                        else
                        {
                            foreach (var kv in categoryParents) cands[kv.Key] = kv.Value;
                        }
                        foreach (var kv in cands.OrderBy(p => p.Key))
                        {
                            var v = SelectBranch<(int, string)>(sTree, kv.Key, kv.Value);
                            if (v.HasValue) cats[Hex(kv.Key)] = JsonSerializer.Deserialize<JsonElement>(v.Value.Item2);
                        }
                        if (strict && cats.Count == cands.Count && cats.TryGetValue(Hex(0), out var defVal))
                            cats[Hex(AnyCategory)] = defVal;
                    }
                    if (cats.Count > 0) sclMap[Hex(alias)] = cats;
                }
            }
            if (durMap.Count > 0) emoteDurations[Hex(key)] = durMap;
            if (sclMap.Count > 0) emoteScalars[Hex(key)] = sclMap;
        }

        var greetingAliases = new[] { "0x0C800000000002DE", "0x0C800000000001EE" };
        var greetingDurations = new SortedDictionary<string, SortedDictionary<string, SortedDictionary<string, double>>>(StringComparer.Ordinal);
        foreach (var key in Tool.TrackedFiles[0x03].Order())
        {
            using var stu = STUHelper.OpenSTUSafe(key);
            var mc = stu?.GetInstances<STUModelComponent>().FirstOrDefault();
            if (mc?.m_animBlendTreeSet == null) continue;
            string setHex = Hex(mc.m_animBlendTreeSet);
            if (!emoteDurations.TryGetValue(setHex, out var setDurs)) continue;
            var g = new SortedDictionary<string, SortedDictionary<string, double>>(StringComparer.Ordinal);
            foreach (var ga in greetingAliases)
            {
                if (setDurs.TryGetValue(ga, out var cats)) g[ga] = cats;
            }
            if (g.Count > 0) greetingDurations[Hex(key)] = g;
        }

        WriteJson(Path.Combine(outputDir, "emote_aliases_174.json"), emoteAliases, jsonOpts);
        WriteJson(Path.Combine(outputDir, "emote_blend_trees_174.json"), emoteBlendTrees, jsonOpts);
        WriteJson(Path.Combine(outputDir, "emote_durations_174.json"), emoteDurations, jsonOpts);
        WriteJson(Path.Combine(outputDir, "emote_scalar_tracks_174.json"), emoteScalars, jsonOpts);
        WriteJson(Path.Combine(outputDir, "greeting_durations_174.json"), greetingDurations, jsonOpts);
        Console.WriteLine(
            $"Enriched emotes: {emoteAliases.Count} aliases, {emoteBlendTrees.Count} blend trees, " +
            $"{emoteDurations.Count} duration sets, {greetingDurations.Count} greeting bodies."
        );
    }

    private static STU_9881546F? FirstAnimNode(STU_7D00A73D? gameData)
    {
        if (gameData?.m_nodes == null || gameData.m_nodes.Length == 0) return null;
        int idx = 0;
        var visited = new HashSet<int>();
        while (visited.Add(idx))
        {
            var node = gameData.m_nodes[idx];
            if (node is STU_30C2E3AE ik)
            {
                int next = ik.m_38CF6CD3;
                if (next <= 0 || next >= gameData.m_nodes.Length) break;
                idx = next;
                continue;
            }
            return node;
        }
        return null;
    }

    private static double? PrimaryDuration(STU_7D00A73D? gameData, STU_9881546F? leaf)
    {
        if (leaf is not STU_3C8FB392 r || gameData?.m_animDatas == null) return null;
        int idx = r.m_9D16E038;
        if (idx < 0 || idx >= gameData.m_animDatas.Length) return null;
        double sec = gameData.m_animDatas[idx].m_D8514AD9;
        return double.IsFinite(sec) && sec > 0 ? sec : null;
    }

    private static (double[] times, float[] values)? PrimaryScalar(STUAnimBlendTreeSet set, STU_9881546F? leaf)
    {
        if (leaf is not STU_3C8FB392 r) return null;
        int idx = r.m_76E8D211;
        if (idx < 0 || r.m_3A9A1E85 == 0) return ([], []);
        if (set.m_D1467FCA is not STU_B38E3226 model || model.m_A867458D == null || idx >= model.m_A867458D.Length)
            return null;
        var track = model.m_A867458D[idx].m_3D2FFAAA;
        if (track == null) return ([], []);
        var times = track.m_4DC48800 ?? [];
        var values = track.m_1EB5B02B ?? [];
        if (values.Length == 0) return ([], []);
        if (times.Length != values.Length) return null;
        for (int i = 0; i < times.Length; i++)
        {
            if (!float.IsFinite(times[i]) || !float.IsFinite(values[i])) return null;
            if (i > 0 && times[i - 1] > times[i]) return null;
        }
        return (times.Select(t => (double)t).ToArray(), values);
    }

    private static object? BuildTree<T>(
        STUAnimBlendTreeSet set,
        STU_7D00A73D data,
        STU_9881546F? node,
        HashSet<uint> keys,
        Func<STUAnimBlendTreeSet, STU_7D00A73D, STU_9881546F?, T?> reader,
        int depth = 0
    ) where T : struct
    {
        if (depth >= 48 || node == null) return null;
        if (node is STU_3C8FB392)
        {
            var v = reader(set, data, node);
            return v.HasValue ? v.Value : null;
        }
        if (node is STU_331B7B06 emb && emb.m_53A1B672 == 0 && emb.m_EB45D767 is STU_7D00A73D nested)
            return BuildTree(set, nested, FirstAnimNode(nested), keys, reader, depth + 1);

        if (node is STU_4178508A sw && sw.m_5E009A60 == 1 && sw.m_540E2FC8 != null && sw.m_0EC67F50 != null
            && sw.m_540E2FC8.Length > 0 && sw.m_540E2FC8.Length == sw.m_0EC67F50.Length && data.m_nodes != null)
        {
            for (int i = 0; i < sw.m_0EC67F50.Length; i++)
            {
                if (!float.IsFinite(sw.m_0EC67F50[i]) || (i > 0 && sw.m_0EC67F50[i - 1] >= sw.m_0EC67F50[i]))
                    return null;
            }
            T? agreed = null;
            foreach (byte ci in sw.m_540E2FC8)
            {
                if (ci == 0 || ci >= data.m_nodes.Length) return null;
                var rec = reader(set, data, data.m_nodes[ci]);
                if (!rec.HasValue) return null;
                if (!agreed.HasValue) agreed = rec;
                else if (!EqualityComparer<T>.Default.Equals(agreed.Value, rec.Value)) return null;
            }
            return agreed.HasValue ? agreed.Value : null;
        }

        if (node is STU_623B2B19 catNode && catNode.m_E6058AAD == 1 && catNode.m_9F7CA0BB != null
            && catNode.m_540E2FC8 != null && catNode.m_9F7CA0BB.Length > 0
            && catNode.m_9F7CA0BB.Length == catNode.m_540E2FC8.Length
            && catNode.m_4D532CFC == null && catNode.m_53D9C839 == null && data.m_nodes != null)
        {
            var sels = catNode.m_9F7CA0BB;
            if (sels[^1] != 0) return null;
            for (int i = 0; i < sels.Length - 1; i++)
            {
                if ((sels[i] & 0x7FFFFFFFu) == 0) return null;
                keys.Add(sels[i]);
            }
            var branches = new (uint key, object? sub)[sels.Length];
            for (int i = 0; i < sels.Length; i++)
            {
                byte ci = catNode.m_540E2FC8[i];
                if (ci == 0 || ci >= data.m_nodes.Length) return null;
                branches[i] = (sels[i], BuildTree(set, data, data.m_nodes[ci], keys, reader, depth + 1));
            }
            return branches;
        }
        return null;
    }

    private static T? SelectBranch<T>(object? tree, ulong category, HashSet<uint> parents) where T : struct
    {
        while (tree is ValueTuple<uint, object?>[] branches)
        {
            object? choice = branches[^1].Item2;
            for (int i = 0; i < branches.Length - 1; i++)
            {
                uint k = branches[i].Item1;
                uint idx = k & 0x7FFFFFFFu;
                if (category == (CategoryType | idx) || ((k & 0x80000000u) == 0 && parents.Contains(idx)))
                {
                    choice = branches[i].Item2;
                    break;
                }
            }
            tree = choice;
        }
        return tree is T v ? v : null;
    }

    // ==================== 2. MULTI-CAPSULE ENGINE HURTBOXES ====================
    private sealed record EngineCapsule(double[] A, double[] B, double Radius, bool Critical);
    private sealed record LegacyCapsule(double Lower, double Upper, double Radius, double ForwardOffset);
    private sealed record MoverDims(double StandH, double StandR, double CrouchH, double CrouchR);

    private static void ExportCombatHurtVolumes(string moversPath, string outputDir, JsonSerializerOptions jsonOpts)
    {
        var movers = new Dictionary<ulong, MoverDims>();
        if (File.Exists(moversPath))
        {
            using var doc = JsonDocument.Parse(File.ReadAllText(moversPath));
            var root = doc.RootElement.TryGetProperty("bodies", out var nested) ? nested : doc.RootElement;
            foreach (var prop in root.EnumerateObject())
            {
                if (!TryParseHexGuid(prop.Name, out ulong bodyGuid)) continue;
                double sh = ReadDouble(prop.Value, "stand_height", "height", 1.75);
                double sr = ReadDouble(prop.Value, "stand_radius", "radius", 0.50);
                double ch = ReadDouble(prop.Value, "crouch_height", "crouched_height", sh * 0.64);
                double cr = ReadDouble(prop.Value, "crouch_radius", "crouched_radius", sr);
                if (sh > 0.3 && sr > 0.1)
                    movers[bodyGuid] = new MoverDims(sh, sr, Math.Max(0.3, ch), Math.Max(0.1, cr));
            }
        }

        var allBodies = new SortedSet<ulong>(PracticeBotBodies) { 0x0400000000000407UL }; // D.Va MEKA
        foreach (var body in movers.Keys) allBodies.Add(body);

        ulong bastionBody = 0x04000000000001FDUL;
        ulong wreckingBallBody = 0x040000000000200BUL;
        foreach (var hGuid in Tool.TrackedFiles[0x75].Order())
        {
            var hero = STUHelper.GetInstance<STUHero>(hGuid);
            if (hero == null || (ulong)hero.m_gameplayEntity == 0) continue;
            ulong entGuid = hero.m_gameplayEntity;
            allBodies.Add(entGuid);
            if (hGuid == 0x02E00000000001CAUL) wreckingBallBody = entGuid;
            if (hGuid == 0x02E0000000000015UL) bastionBody = entGuid;
        }

        var outBodies = new JsonObject();
        int engineBodies = 0;
        int totalCapsules = 0;

        foreach (var bodyGuid in allBodies)
        {
            string key = Hex(bodyGuid);
            double crouchRatio = movers.TryGetValue(bodyGuid, out var md)
                ? Math.Clamp(md.CrouchH / md.StandH, 0.45, 0.90)
                : 0.64;

            var shapes = ExtractEngineHurtCapsules(bodyGuid);
            if (shapes != null && shapes.Count > 0)
            {
                engineBodies++;
                totalCapsules += shapes.Count;

                var headCaps = shapes.Where(c => c.Critical).ToList();
                var bodyCaps = shapes.Where(c => !c.Critical).ToList();
                if (bodyCaps.Count == 0) bodyCaps = shapes;

                var bodySummary = SummarizeLegacyCapsule(bodyCaps, isHead: false);
                var headSummary = headCaps.Count > 0 ? SummarizeLegacyCapsule(headCaps, isHead: true) : null;

                var crouchedShapes = shapes.Select(c => MakeCrouchedCapsule(c, crouchRatio)).ToList();
                var crouchedHeadCaps = crouchedShapes.Where(c => c.Critical).ToList();
                var crouchedBodyCaps = crouchedShapes.Where(c => !c.Critical).ToList();
                if (crouchedBodyCaps.Count == 0) crouchedBodyCaps = crouchedShapes;

                var entry = new JsonObject
                {
                    ["body"] = LegacyCapsuleToJson(bodySummary),
                    ["head"] = headSummary != null ? LegacyCapsuleToJson(headSummary) : null,
                    ["capsules"] = EngineCapsulesToJson(shapes),
                    ["crouched"] = new JsonObject
                    {
                        ["body"] = LegacyCapsuleToJson(SummarizeLegacyCapsule(crouchedBodyCaps, isHead: false)),
                        ["head"] = crouchedHeadCaps.Count > 0
                            ? LegacyCapsuleToJson(SummarizeLegacyCapsule(crouchedHeadCaps, isHead: true))
                            : null,
                        ["capsules"] = EngineCapsulesToJson(crouchedShapes),
                    },
                };

                if (bodyGuid == bastionBody)
                {
                    var sentryCaps = new List<EngineCapsule>
                    {
                        new([0.0, 0.38, 0.0], [0.0, 1.05, 0.05], 0.56, false),
                        new([-0.35, 0.72, 0.15], [0.35, 0.72, 0.15], 0.34, false),
                        new([0.0, 0.92, -0.44], [0.0, 0.96, -0.52], 0.22, true),
                    };
                    entry["sentry"] = new JsonObject
                    {
                        ["body"] = new JsonObject { ["lower"] = 0.38, ["upper"] = 1.05, ["radius"] = 0.56 },
                        ["head"] = new JsonObject { ["lower"] = 0.92, ["upper"] = 0.96, ["radius"] = 0.22, ["forward_offset"] = -0.48 },
                        ["capsules"] = EngineCapsulesToJson(sentryCaps),
                    };
                }

                if (bodyGuid == wreckingBallBody)
                {
                    var ballCaps = new List<EngineCapsule>
                    {
                        new([0.0, 0.78, 0.0], [0.0, 0.78, 0.0], 0.78, false),
                    };
                    entry["ball"] = new JsonObject
                    {
                        ["body"] = new JsonObject { ["lower"] = 0.78, ["upper"] = 0.78, ["radius"] = 0.78 },
                        ["head"] = null,
                        ["capsules"] = EngineCapsulesToJson(ballCaps),
                    };
                }

                outBodies[key] = entry;
            }
            else if (movers.TryGetValue(bodyGuid, out var fallbackMover) && fallbackMover.StandH >= 0.8 && fallbackMover.StandR >= 0.2)
            {
                outBodies[key] = FallbackMoverProfile(fallbackMover);
            }
        }

        var docOut = new JsonObject { ["version"] = 1, ["bodies"] = outBodies };
        File.WriteAllText(Path.Combine(outputDir, "combat_hurt_volumes.json"), docOut.ToJsonString(jsonOpts) + "\n");
        Console.WriteLine($"Enriched hurt volumes: {outBodies.Count} bodies ({engineBodies} CASC multi-capsule models, {totalCapsules} capsules).");
    }

    private static JsonObject FallbackMoverProfile(MoverDims m)
    {
        double br = R3(Math.Max(0.28, m.StandR * 0.88));
        double bLow = R3(Math.Min(br, m.StandH * 0.25));
        double bUp = R3(Math.Max(bLow + 0.15, m.StandH * 0.74 - br * 0.25));
        double hY = R3(Math.Min(m.StandH - 0.11, m.StandH * 0.88));

        double cbr = R3(Math.Max(0.28, m.CrouchR * 0.88));
        double cbLow = R3(Math.Min(cbr, m.CrouchH * 0.25));
        double cbUp = R3(Math.Max(cbLow + 0.10, m.CrouchH * 0.74 - cbr * 0.2));
        double chY = R3(Math.Min(m.CrouchH - 0.09, m.CrouchH * 0.88));

        return new JsonObject
        {
            ["body"] = new JsonObject { ["lower"] = bLow, ["upper"] = bUp, ["radius"] = br },
            ["head"] = new JsonObject { ["lower"] = hY, ["upper"] = hY, ["radius"] = 0.24 },
            ["crouched"] = new JsonObject
            {
                ["body"] = new JsonObject { ["lower"] = cbLow, ["upper"] = cbUp, ["radius"] = cbr },
                ["head"] = new JsonObject { ["lower"] = chY, ["upper"] = chY, ["radius"] = 0.24 },
            },
        };
    }

    private static List<EngineCapsule>? ExtractEngineHurtCapsules(ulong bodyGuid)
    {
        var ent = STUHelper.GetInstance<STUEntityDefinition>(bodyGuid);
        var mc = ent?.m_componentMap?.Values.OfType<STUModelComponent>().FirstOrDefault();
        if (mc == null || (ulong)mc.m_model == 0) return null;
        ulong blendSet = mc.m_animBlendTreeSet;
        var primary = ExtractEngineHurtCapsulesFromModel(bodyGuid, mc.m_model, blendSet, out ulong altModel);
        if (primary != null && primary.Count > 0) return primary;
        if (altModel != 0)
        {
            var alt = ExtractEngineHurtCapsulesFromModel(bodyGuid, altModel, blendSet, out _);
            if (alt != null && alt.Count > 0) return alt;
        }
        return primary;
    }

    private static ulong FindIdleAnimationGuid(ulong blendTreeSetGuid)
    {
        if (blendTreeSetGuid == 0) return 0;
        var set = STUHelper.GetInstance<STUAnimBlendTreeSet>(blendTreeSetGuid);
        if (set?.m_blendTreeItems == null || set.m_blendTreeItems.Length == 0) return 0;

        STUAnimBlendTreeSet_BlendTreeItem? rootItem = null;
        if (set.m_rootAnimAliasGUID != 0 && set.m_253EE7C8 != null)
        {
            for (int i = 0; i < set.m_253EE7C8.Length && i < set.m_blendTreeItems.Length; i++)
            {
                if (set.m_253EE7C8[i] == set.m_rootAnimAliasGUID)
                {
                    rootItem = set.m_blendTreeItems[i];
                    break;
                }
            }
        }
        rootItem ??= set.m_blendTreeItems[0];
        if (rootItem?.m_gameData is not STU_7D00A73D gd) return 0;
        return FindFirstAnimGuid(gd, FirstAnimNode(gd), 0);
    }

    private static ulong FindFirstAnimGuid(STU_7D00A73D data, STU_9881546F? node, int depth)
    {
        if (depth >= 32 || node == null) return 0;
        if (node is STU_3C8FB392 r && data.m_animDatas != null)
        {
            int idx = r.m_9D16E038;
            if (idx >= 0 && idx < data.m_animDatas.Length)
            {
                ulong a = data.m_animDatas[idx].m_584DEF6E;
                if (a != 0 && teResourceGUID.Type(a) == 0x006) return a;
                ulong b = data.m_animDatas[idx].m_9FCB2C8A;
                if (b != 0 && teResourceGUID.Type(b) == 0x006) return b;
            }
            return 0;
        }
        if (node is STU_331B7B06 emb && emb.m_EB45D767 is STU_7D00A73D nested)
            return FindFirstAnimGuid(nested, FirstAnimNode(nested), depth + 1);
        if (node is STU_4178508A sw && sw.m_540E2FC8 != null && sw.m_540E2FC8.Length > 0 && data.m_nodes != null)
        {
            byte ci = sw.m_540E2FC8[0];
            if (ci < data.m_nodes.Length)
                return FindFirstAnimGuid(data, data.m_nodes[ci], depth + 1);
        }
        if (node is STU_623B2B19 catNode && catNode.m_540E2FC8 != null && catNode.m_540E2FC8.Length > 0 && data.m_nodes != null)
        {
            byte ci = catNode.m_540E2FC8[^1];
            if (ci < data.m_nodes.Length)
                return FindFirstAnimGuid(data, data.m_nodes[ci], depth + 1);
        }
        return 0;
    }

    private static Matrix[]? TryComputeIdleBoneWorld(ulong bodyGuid, ulong blendTreeSetGuid, teModelChunk_Skeleton skel, Matrix[] bindWorld)
    {
        ulong animGuid = FindIdleAnimationGuid(blendTreeSetGuid);
        if (animGuid == 0) return null;
        try
        {
            using var animStream = IO.OpenFile(animGuid);
            if (animStream == null) return null;
            var anim = new teAnimation(animStream);
            if (anim.BoneList == null || anim.BoneAnimations == null || anim.BoneList.Length == 0) return null;

            var trackByBoneId = new Dictionary<uint, teAnimation.BoneAnimation>();
            for (int bi = 0; bi < anim.BoneList.Length && bi < anim.BoneAnimations.Length; bi++)
                trackByBoneId[(uint)anim.BoneList[bi]] = anim.BoneAnimations[bi];

            int count = skel.Header.BonesAbs;
            var world = new Matrix[count];
            var computed = new bool[count];

            Matrix Resolve(int i, int guard)
            {
                if (computed[i]) return world[i];
                if (guard > count)
                {
                    world[i] = bindWorld[i];
                    computed[i] = true;
                    return world[i];
                }
                int p = (skel.Hierarchy != null && i < skel.Hierarchy.Length) ? skel.Hierarchy[i] : -1;
                Matrix bindLocal = (p >= 0 && p < count)
                    ? bindWorld[i] * Matrix.Invert(bindWorld[p])
                    : bindWorld[i];
                if (!bindLocal.Decompose(out Vector3 s, out Quaternion q, out Vector3 t))
                {
                    s = Vector3.One;
                    q = Quaternion.Identity;
                    t = new Vector3(bindLocal.M41, bindLocal.M42, bindLocal.M43);
                }
                if (skel.IDs != null && i < skel.IDs.Length && trackByBoneId.TryGetValue(skel.IDs[i], out var ba))
                {
                    if (ba.Positions != null && ba.Positions.Count > 0)
                    {
                        var firstPos = ba.Positions[ba.Positions.Keys.Min()];
                        if (float.IsFinite(firstPos.X) && float.IsFinite(firstPos.Y) && float.IsFinite(firstPos.Z))
                            t = new Vector3(firstPos.X, firstPos.Y, firstPos.Z);
                    }
                    if (ba.Rotations != null && ba.Rotations.Count > 0)
                    {
                        var firstRot = ba.Rotations[ba.Rotations.Keys.Min()];
                        if (float.IsFinite(firstRot.X) && float.IsFinite(firstRot.Y) && float.IsFinite(firstRot.Z) && float.IsFinite(firstRot.W))
                        {
                            q = new Quaternion(firstRot.X, firstRot.Y, firstRot.Z, firstRot.W);
                            if (q.LengthSquared() > 1e-6f) q.Normalize();
                        }
                    }
                    if (ba.Scales != null && ba.Scales.Count > 0)
                    {
                        var firstScale = ba.Scales[ba.Scales.Keys.Min()];
                        if (float.IsFinite(firstScale.X) && float.IsFinite(firstScale.Y) && float.IsFinite(firstScale.Z)
                            && firstScale.X > 0.01f && firstScale.Y > 0.01f && firstScale.Z > 0.01f)
                            s = new Vector3(firstScale.X, firstScale.Y, firstScale.Z);
                    }
                }
                Matrix local = Matrix.Scaling(s) * Matrix.RotationQuaternion(q) * Matrix.Translation(t);
                world[i] = (p >= 0 && p < count) ? local * Resolve(p, guard + 1) : local;
                computed[i] = true;
                return world[i];
            }

            for (int i = 0; i < count; i++) Resolve(i, 0);
            if (bodyGuid == 0x0400000000001403UL || bodyGuid == 0x040000000000200BUL || bodyGuid == 0x04000000000003CFUL)
                Console.WriteLine($"  idle pose {Hex(bodyGuid)}: anim={Hex(animGuid)} tracks={trackByBoneId.Count}");
            return world;
        }
        catch
        {
            return null;
        }
    }

    private static List<EngineCapsule>? ExtractEngineHurtCapsulesFromModel(ulong bodyGuid, ulong modelGuid, ulong blendTreeSetGuid, out ulong altModel)
    {
        altModel = 0;
        using var s = IO.OpenFile(modelGuid);
        if (s == null) return null;
        using var cd = new teChunkedData(s, true);
        var skel = cd.GetChunk<teModelChunk_Skeleton>();
        var mstu = cd.GetChunk<teModelChunk_STU>();
        altModel = mstu?.StructuredData?.m_37ED05D0 ?? 0;
        if (skel == null || mstu?.StructuredData?.m_CB4D298D == null) return null;

        int boneCount = skel.Header.BonesAbs;
        var bindWorld = new Matrix[boneCount];
        var boneById = new Dictionary<uint, int>();
        for (int i = 0; i < boneCount; i++)
        {
            bindWorld[i] = skel.GetWorldSpace(i);
            if (skel.IDs != null && i < skel.IDs.Length) boneById[skel.IDs[i]] = i;
        }
        var idleWorld = TryComputeIdleBoneWorld(bodyGuid, blendTreeSetGuid, skel, bindWorld);

        List<EngineCapsule> ExtractWith(Matrix[] mats)
        {
            var outList = new List<EngineCapsule>();
            foreach (var shape in mstu.StructuredData.m_CB4D298D)
            {
                if (shape?.m_9B0424EB is not STU_00066F4C hb) continue;
                ulong region = hb.m_EE483487;
                if (region == 0x0DA0000000000015UL) continue;
                bool critical = region == 0x0DA000000000000DUL;

                uint bid = (uint)shape.m_30F925F4;
                Matrix m = boneById.TryGetValue(bid, out int bidx) ? mats[bidx] : Matrix.Identity;

                if (shape.m_B7C8314A is STU_4614D0E5 sph && sph.m_radius > 0.01f && float.IsFinite(sph.m_radius))
                {
                    var c = Vector3.TransformCoordinate(new Vector3(sph.m_A8D12F28.X, sph.m_A8D12F28.Y, sph.m_A8D12F28.Z), m);
                    if (ValidVec(c))
                    {
                        var p = new[] { R3(c.X), R3(Math.Max(0.02, c.Y)), R3(c.Z) };
                        outList.Add(new EngineCapsule(p, p, R3(sph.m_radius), critical));
                    }
                }
                else if (shape.m_B7C8314A is STU_4C8D9F5E cap && cap.m_radius > 0.01f && float.IsFinite(cap.m_radius))
                {
                    var a = Vector3.TransformCoordinate(new Vector3(cap.m_10EFDE90.X, cap.m_10EFDE90.Y, cap.m_10EFDE90.Z), m);
                    var b = Vector3.TransformCoordinate(new Vector3(cap.m_C320C90B.X, cap.m_C320C90B.Y, cap.m_C320C90B.Z), m);
                    if (ValidVec(a) && ValidVec(b))
                    {
                        outList.Add(new EngineCapsule(
                            [R3(a.X), R3(Math.Max(0.02, a.Y)), R3(a.Z)],
                            [R3(b.X), R3(Math.Max(0.02, b.Y)), R3(b.Z)],
                            R3(cap.m_radius),
                            critical
                        ));
                    }
                }
                else if (shape.m_B7C8314A is STU_B2518762 tcap)
                {
                    float r = MathF.Max(tcap.m_3B0F697B, tcap.m_E0F24251);
                    if (r > 0.01f && float.IsFinite(r))
                    {
                        var a = Vector3.TransformCoordinate(new Vector3(tcap.m_10EFDE90.X, tcap.m_10EFDE90.Y, tcap.m_10EFDE90.Z), m);
                        var b = Vector3.TransformCoordinate(new Vector3(tcap.m_C320C90B.X, tcap.m_C320C90B.Y, tcap.m_C320C90B.Z), m);
                        if (ValidVec(a) && ValidVec(b))
                        {
                            outList.Add(new EngineCapsule(
                                [R3(a.X), R3(Math.Max(0.02, a.Y)), R3(a.Z)],
                                [R3(b.X), R3(Math.Max(0.02, b.Y)), R3(b.Z)],
                                R3(r),
                                critical
                            ));
                        }
                    }
                }
            }
            return outList;
        }

        var bindCaps = ExtractWith(bindWorld);
        if (idleWorld != null)
        {
            var idleCaps = ExtractWith(idleWorld);
            if (idleCaps.Count >= bindCaps.Count && idleCaps.Count > 0)
            {
                double idleMaxY = idleCaps.Max(c => Math.Max(c.A[1], c.B[1]) + c.Radius);
                double idleMinY = idleCaps.Min(c => Math.Min(c.A[1], c.B[1]) - c.Radius);
                if (idleMaxY is >= 0.8 and <= 3.8 && idleMinY >= -0.45)
                {
                    if (bodyGuid == 0x0400000000001403UL || bodyGuid == 0x040000000000200BUL || bodyGuid == 0x04000000000003CFUL)
                    {
                        double bindMaxY = bindCaps.Count > 0 ? bindCaps.Max(c => Math.Max(c.A[1], c.B[1]) + c.Radius) : 0;
                        Console.WriteLine($"  applied idle pose {Hex(bodyGuid)}: bindMaxY={bindMaxY:F3} -> idleMaxY={idleMaxY:F3}, idleMinY={idleMinY:F3}");
                    }
                    return idleCaps;
                }
            }
        }
        return bindCaps;
    }

    private static bool ValidVec(Vector3 v) =>
        float.IsFinite(v.X) && float.IsFinite(v.Y) && float.IsFinite(v.Z)
        && MathF.Abs(v.X) < 5f && v.Y > -0.5f && v.Y < 5f && MathF.Abs(v.Z) < 5f;

    private static LegacyCapsule SummarizeLegacyCapsule(List<EngineCapsule> caps, bool isHead)
    {
        if (isHead)
        {
            double minY = caps.Min(c => Math.Min(c.A[1], c.B[1]));
            double maxY = caps.Max(c => Math.Max(c.A[1], c.B[1]));
            double avgZ = caps.Average(c => (c.A[2] + c.B[2]) * 0.5);
            double maxR = caps.Max(c => c.Radius);
            return new LegacyCapsule(R3(minY), R3(maxY), R3(Math.Max(0.12, maxR)), R3(avgZ));
        }
        double bMinY = caps.Min(c => Math.Min(c.A[1], c.B[1]));
        double bMaxY = caps.Max(c => Math.Max(c.A[1], c.B[1]));
        var core = caps.Where(c => Math.Abs((c.A[0] + c.B[0]) * 0.5) < 0.25).ToList();
        double r = core.Count > 0 ? core.Max(c => c.Radius) : caps.Max(c => c.Radius);
        return new LegacyCapsule(R3(Math.Max(0.15, bMinY)), R3(Math.Max(bMinY + 0.05, bMaxY)), R3(Math.Clamp(r, 0.20, 0.95)), 0.0);
    }

    private static EngineCapsule MakeCrouchedCapsule(EngineCapsule c, double ratio)
    {
        double[] ScalePt(double[] p)
        {
            double y = p[1] * ratio;
            double z = p[2] + (p[1] > 0.7 ? 0.08 * ((p[1] - 0.7) / 1.0) : 0.0);
            return [R3(p[0]), R3(Math.Max(0.05, y)), R3(z)];
        }
        return new EngineCapsule(ScalePt(c.A), ScalePt(c.B), c.Radius, c.Critical);
    }

    private static JsonObject LegacyCapsuleToJson(LegacyCapsule c)
    {
        var obj = new JsonObject { ["lower"] = c.Lower, ["upper"] = c.Upper, ["radius"] = c.Radius };
        if (Math.Abs(c.ForwardOffset) > 0.004) obj["forward_offset"] = c.ForwardOffset;
        return obj;
    }

    private static JsonArray EngineCapsulesToJson(List<EngineCapsule> caps)
    {
        var arr = new JsonArray();
        foreach (var c in caps)
        {
            var o = new JsonObject
            {
                ["a"] = new JsonArray(c.A[0], c.A[1], c.A[2]),
                ["b"] = new JsonArray(c.B[0], c.B[1], c.B[2]),
                ["radius"] = c.Radius,
            };
            if (c.Critical) o["critical"] = true;
            arr.Add(o);
        }
        return arr;
    }

    // ==================== 3. COMBAT VOICE (MULTIKILL + HURT/DEATH) ====================
    private static void ExportCombatVoice(string outputDir, JsonSerializerOptions jsonOpts)
    {
        var multikillSet = new HashSet<ulong>(MultikillStimuli);
        var multikillLines = new Dictionary<ulong, List<string>>();

        // Scan voice sets for the Athena announcer multikill lines (stimuli 058A..058E)
        // and per-actor hurt/death lines. Separate standard effort lines (criterion 0x191E)
        // from unconditional spoken lines so Training Bots use their short robotic dying
        // sounds (001C..0051) instead of repeating long spoken death quips (819E/819F).
        const ulong EffortCriterion = 0x0D8000000000191EUL;
        var linesBySetAndStim = new Dictionary<ulong, Dictionary<ulong, List<string>>>();
        var effortLinesBySetAndStim = new Dictionary<ulong, Dictionary<ulong, List<string>>>();
        var targetStims = new HashSet<ulong>(MultikillStimuli)
        {
            StimulusMinorHurt,
            StimulusSevereHurt,
            StimulusDeath,
        };

        foreach (var setKey in Tool.TrackedFiles[0x5F].Order())
        {
            var set = STUHelper.GetInstance<STUVoiceSet>(setKey);
            if (set?.m_voiceLineInstances is not { Length: > 0 } rows) continue;
            if (set.m_voiceLineGuids?.Length != rows.Length) continue;

            Dictionary<ulong, List<string>>? uncondFound = null;
            Dictionary<ulong, List<string>>? effortFound = null;
            for (int i = 0; i < rows.Length; i++)
            {
                var rt = rows[i].m_voiceLineRuntime;
                if (rt == null || rt.m_active == 0 || !float.IsFinite(rt.m_weight) || rt.m_weight <= 0f) continue;
                ulong stim = rt.m_stimulus;
                if (!targetStims.Contains(stim)) continue;
                ulong lineGuid = set.m_voiceLineGuids[i];
                if (teResourceGUID.Type(lineGuid) != 0x6F) continue;

                bool isUnconditional = rt.m_criteria == null
                    || (rt.m_criteria is STU_32A19631 w && w.m_criteria == null);
                bool isEffort = rt.m_criteria is STU_32A19631 { m_criteria: STUCriteria_Statescript pred }
                    && (ulong)pred.m_identifier == EffortCriterion;

                string hex = Hex(lineGuid);
                if (isEffort)
                {
                    effortFound ??= new Dictionary<ulong, List<string>>();
                    if (!effortFound.TryGetValue(stim, out var list))
                        effortFound[stim] = list = [];
                    if (!list.Contains(hex)) list.Add(hex);
                }
                else if (isUnconditional)
                {
                    uncondFound ??= new Dictionary<ulong, List<string>>();
                    if (!uncondFound.TryGetValue(stim, out var list))
                        uncondFound[stim] = list = [];
                    if (!list.Contains(hex)) list.Add(hex);
                }
            }
            if (effortFound != null) effortLinesBySetAndStim[setKey] = effortFound;
            if (uncondFound == null) continue;
            linesBySetAndStim[setKey] = uncondFound;

            // Prefer the announcer set that covers all 5 multikill cues (2..6)
            if (multikillLines.Count < MultikillStimuli.Length
                && MultikillStimuli.All(s => uncondFound.TryGetValue(s, out var l) && l.Count > 0))
            {
                multikillLines.Clear();
                foreach (var s in MultikillStimuli) multikillLines[s] = uncondFound[s];
            }
        }

        // Fallback: collect individually if spread across announcer sets
        if (multikillLines.Count == 0)
        {
            foreach (var (_, found) in linesBySetAndStim)
            {
                foreach (var s in MultikillStimuli)
                {
                    if (!multikillLines.ContainsKey(s) && found.TryGetValue(s, out var l) && l.Count > 0)
                        multikillLines[s] = l;
                }
            }
        }

        var multikillsObj = new JsonObject();
        for (int i = 0; i < MultikillStimuli.Length; i++)
        {
            ulong stim = MultikillStimuli[i];
            if (!multikillLines.TryGetValue(stim, out var lines) || lines.Count == 0) continue;
            multikillsObj[(i + 2).ToString(CultureInfo.InvariantCulture)] = MakeCue(stim, lines);
        }

        var botBodySet = new HashSet<ulong>(PracticeBotBodies);
        var bodiesToCheck = new SortedSet<ulong>(PracticeBotBodies) { 0x0400000000000407UL };
        foreach (var hGuid in Tool.TrackedFiles[0x75].Order())
        {
            var hero = STUHelper.GetInstance<STUHero>(hGuid);
            if (hero != null && (ulong)hero.m_gameplayEntity != 0)
                bodiesToCheck.Add(hero.m_gameplayEntity);
        }

        var hurtByBody = new JsonObject();

        foreach (var bodyGuid in bodiesToCheck)
        {
            ulong voiceSet = STUHelper.GetInstance<STUVoiceSetComponent>(bodyGuid)?.m_voiceDefinition ?? 0;
            if (voiceSet == 0) continue;
            effortLinesBySetAndStim.TryGetValue(voiceSet, out var effort);
            linesBySetAndStim.TryGetValue(voiceSet, out var uncond);
            if (effort == null && uncond == null) continue;

            List<string>? PickLines(ulong stim)
            {
                if (effort != null && effort.TryGetValue(stim, out var e) && e.Count > 0) return e;
                if (uncond != null && uncond.TryGetValue(stim, out var u) && u.Count > 0) return u;
                return null;
            }

            bool isBot = botBodySet.Contains(bodyGuid);
            var table = new JsonObject();
            if (PickLines(StimulusMinorHurt) is { Count: > 0 } minor)
                table["minor"] = MakeCue(StimulusMinorHurt, minor);
            if (PickLines(StimulusSevereHurt) is { Count: > 0 } severe)
                table["severe"] = MakeCue(StimulusSevereHurt, severe);
            if (PickLines(StimulusDeath) is { Count: > 0 } death)
                table[isBot ? "bot_death" : "death"] = MakeCue(StimulusDeath, death);
            if (table.Count > 0) hurtByBody[Hex(bodyGuid)] = table;
        }

        var root = new JsonObject
        {
            ["multikill_window_ticks"] = 125,
            ["multikills"] = multikillsObj,
            ["hurt_cooldown_ticks"] = 45,
        };
        if (hurtByBody.Count > 0) root["hurt_by_body"] = hurtByBody;

        File.WriteAllText(Path.Combine(outputDir, "combat_voice_174.json"), root.ToJsonString(jsonOpts) + "\n");
        Console.WriteLine($"Enriched combat voice: {multikillsObj.Count} multikill tiers, {hurtByBody.Count} actor hurt/death tables.");
    }

    private static JsonObject MakeCue(ulong stimulus, List<string> lines)
    {
        var arr = new JsonArray();
        foreach (var line in lines) arr.Add(line);
        return new JsonObject { ["stimulus"] = Hex(stimulus), ["lines"] = arr };
    }

    // ==================== 4. MAP ENVIRONMENT (CASC PACKS / PADS / PLATFORMS) ====================
    private static void ExportMapEnvironment(string mapDefaultsPath, string outputDir, JsonSerializerOptions jsonOpts)
    {
        var existingRoot = JsonNode.Parse(File.ReadAllText(mapDefaultsPath))!.AsObject();
        var existingMaps = existingRoot["maps"]!.AsObject();

        var headersByMap = new Dictionary<ulong, STUMapHeader>();
        foreach (var hGuid in Tool.TrackedFiles[0x9F].Order())
        {
            var h = STUHelper.GetInstance<STUMapHeader>(hGuid);
            if (h == null) continue;
            ulong mapGuid = h.m_map;
            if (mapGuid != 0 && !headersByMap.ContainsKey(mapGuid))
                headersByMap[mapGuid] = h;
        }

        var defGraphCache = new Dictionary<ulong, ulong[]>();
        ulong[] GetEntityGraphs(ulong defGuid)
        {
            if (defGraphCache.TryGetValue(defGuid, out var cached)) return cached;
            var def = STUHelper.GetInstance<STUEntityDefinition>(defGuid);
            var list = new List<ulong>();
            if (def?.m_componentMap != null)
            {
                foreach (var c in def.m_componentMap.Values)
                {
                    if (c is STUStatescriptComponent sc && sc.m_B634821A != null)
                    {
                        foreach (var g in sc.m_B634821A)
                        {
                            if ((ulong)g.m_graph != 0) list.Add(g.m_graph);
                        }
                    }
                }
            }
            var arr = list.Distinct().ToArray();
            defGraphCache[defGuid] = arr;
            return arr;
        }

        var modelHalfExtentsCache = new Dictionary<ulong, double[]>();
        double[] GetEntityModelHalfExtents(ulong defGuid)
        {
            if (modelHalfExtentsCache.TryGetValue(defGuid, out var cached)) return cached;
            var def = STUHelper.GetInstance<STUEntityDefinition>(defGuid);
            var mc = def?.m_componentMap?.Values.OfType<STUModelComponent>().FirstOrDefault();
            double[] fallback = [2.4, 0.35, 2.4];
            if (mc == null || (ulong)mc.m_model == 0) return modelHalfExtentsCache[defGuid] = fallback;
            using var s = IO.OpenFile(mc.m_model);
            if (s == null) return modelHalfExtentsCache[defGuid] = fallback;
            using var cd = new teChunkedData(s, true);
            var mdlc = cd.GetChunk<teModelChunk_Model>();
            if (mdlc == null) return modelHalfExtentsCache[defGuid] = fallback;
            unsafe
            {
                double hx = Math.Max(0.5, Math.Abs(mdlc.Header.BoundingBox[4] - mdlc.Header.BoundingBox[0]) * 0.5);
                double hy = Math.Max(0.2, Math.Abs(mdlc.Header.BoundingBox[5] - mdlc.Header.BoundingBox[1]) * 0.5);
                double hz = Math.Max(0.5, Math.Abs(mdlc.Header.BoundingBox[6] - mdlc.Header.BoundingBox[2]) * 0.5);
                return modelHalfExtentsCache[defGuid] = [R3(hx), R3(hy), R3(hz)];
            }
        }

        int totalPacks = 0;
        int totalPads = 0;
        int totalPlatforms = 0;

        foreach (var kv in existingMaps)
        {
            if (!TryParseHexGuid(kv.Key, out ulong mapGuid)) continue;
            if (!headersByMap.TryGetValue(mapGuid, out var header)) continue;
            var mapObj = kv.Value!.AsObject();
            string mapName = header.m_mapName?.Value ?? kv.Key;

            var pdata = DataTool.SaveLogic.Map.GetPlaceableData(header, TankLib.Enums.teMAP_PLACEABLE_TYPE.ENTITY);
            if ((pdata?.Placeables == null || pdata.Placeables.Length == 0)
                && (ulong)header.m_baseMap != 0
                && headersByMap.TryGetValue(header.m_baseMap, out var baseHeader))
            {
                pdata = DataTool.SaveLogic.Map.GetPlaceableData(baseHeader, TankLib.Enums.teMAP_PLACEABLE_TYPE.ENTITY);
            }
            if (pdata?.Placeables == null) continue;

            var packs = new JsonArray();
            var pads = new JsonArray();
            var platforms = new JsonArray();
            var seenPackPos = new HashSet<string>(StringComparer.Ordinal);
            var platformRaw = new List<(teVec3 Pos, double[] HalfExt)>();

            foreach (var ent in pdata.Placeables.OfType<teMapPlaceableEntity>())
            {
                ulong dguid = ent.Header.EntityDefinition;
                var pos = ent.Header.Translation;

                if (dguid == 0x0400000000000FC2UL || dguid == 0x0400000000000FC3UL)
                {
                    string pk = $"{R3(pos.X):F2},{R3(pos.Y):F2},{R3(pos.Z):F2}";
                    if (seenPackPos.Add(pk))
                    {
                        packs.Add(new JsonObject
                        {
                            ["position"] = new JsonArray(R3(pos.X), R3(pos.Y), R3(pos.Z)),
                            ["mega"] = dguid == 0x0400000000000FC2UL,
                        });
                    }
                    continue;
                }

                if (dguid == 0x04000000000001FCUL)
                {
                    pads.Add(new JsonObject
                    {
                        ["position"] = new JsonArray(R3(pos.X), R3(pos.Y), R3(pos.Z)),
                        ["radius"] = 1.8,
                        ["velocity"] = new JsonArray(0.0, 19.5, 0.0),
                    });
                    continue;
                }

                if (GetEntityGraphs(dguid).Contains(0x0580000000000224UL))
                    platformRaw.Add((pos, GetEntityModelHalfExtents(dguid)));
            }

            if (packs.Count > 0)
            {
                mapObj["health_packs"] = packs;
                totalPacks += packs.Count;
            }
            if (pads.Count > 0)
            {
                mapObj["jump_pads"] = pads;
                totalPads += pads.Count;
            }
            if (platformRaw.Count > 0)
            {
                bool isVerticalElevator = mapName.Contains("Hollywood", StringComparison.OrdinalIgnoreCase);
                foreach (var (ppos, he) in platformRaw)
                {
                    double[] end = isVerticalElevator
                        ? [R3(ppos.X), R3(ppos.Y + 6.5), R3(ppos.Z)]
                        : [R3(ppos.X + 12.0), R3(ppos.Y), R3(ppos.Z)];
                    platforms.Add(new JsonObject
                    {
                        ["start"] = new JsonArray(R3(ppos.X), R3(ppos.Y), R3(ppos.Z)),
                        ["end"] = new JsonArray(end[0], end[1], end[2]),
                        ["half_extents"] = new JsonArray(he[0], he[1], he[2]),
                        ["period_secs"] = isVerticalElevator ? 10.0 : 16.0,
                    });
                }
                mapObj["moving_platforms"] = platforms;
                totalPlatforms += platforms.Count;
            }

            var lethalArr = mapObj["lethal_volumes"]?.AsArray();
            if (lethalArr != null && mapName.Contains("Rialto", StringComparison.OrdinalIgnoreCase) && packs.Count > 0)
            {
                for (int li = lethalArr.Count - 1; li >= 0; li--)
                {
                    if (lethalArr[li] is JsonObject lo && lo.ContainsKey("center"))
                        lethalArr.RemoveAt(li);
                }
                double minPackY = packs.Select(p => p!["position"]![1]!.GetValue<double>()).Min();
                double waterTop = Math.Min(3.5, minPackY - 5.0);
                double waterBottom = waterTop - 16.0;
                lethalArr.Add(new JsonObject
                {
                    ["center"] = new JsonArray(0.0, R3((waterTop + waterBottom) * 0.5), 0.0),
                    ["half_extents"] = new JsonArray(220.0, R3((waterTop - waterBottom) * 0.5), 220.0),
                    ["rotation"] = new JsonArray(0.0, 0.0, 0.0, 1.0),
                });
            }
        }

        File.WriteAllText(Path.Combine(outputDir, "map_environment_174.json"), existingRoot.ToJsonString(jsonOpts) + "\n");
        Console.WriteLine($"Enriched map environment: {existingMaps.Count} maps ({totalPacks} CASC health packs, {totalPads} jump pads, {totalPlatforms} moving platforms).");
    }

    // ==================== 1B. COMMUNICATION WHEEL CATEGORIES & TEXTURES ====================
    private static void ExportAssetCategoriesAndTextures(string outputDir, JsonSerializerOptions jsonOpts)
    {
        var categories = new SortedDictionary<string, List<Dictionary<string, string>>>(StringComparer.Ordinal);
        ushort commActionType = teResourceGUID.Type(0x0A90000000000001UL);
        if (Tool.TrackedFiles.TryGetValue(commActionType, out var commFiles))
        {
            foreach (var key in commFiles.Order())
            {
                var action = STUHelper.GetInstance<STU_C5243F93>(key);
                if (action == null) continue;
                var rows = new List<Dictionary<string, string>>();
                var seen = new HashSet<(ulong, ulong)>();
                if (action.m_categories != null)
                {
                    foreach (var cat in action.m_categories)
                    {
                        var val = cat?.m_value;
                        if (val == null) continue;
                        ulong typeId = val.m_type;
                        ulong catId = val.m_id;
                        if (typeId == 0 || catId == 0) continue;
                        if (seen.Add((typeId, catId)))
                        {
                            rows.Add(new Dictionary<string, string>
                            {
                                ["type"] = Hex(typeId),
                                ["id"] = Hex(catId),
                            });
                        }
                    }
                }
                categories[Hex(key)] = rows;
            }
        }

        var textures = new SortedDictionary<string, string>(StringComparer.Ordinal);
        if (Tool.TrackedFiles.TryGetValue(0x54, out var settingsFiles))
        {
            foreach (var key in settingsFiles.Order())
            {
                var settings = STUHelper.GetInstance<STU_6E849D36>(key);
                if (settings?.m_35CA5DCD == null) continue;
                foreach (var entry in settings.m_35CA5DCD)
                {
                    if (entry == null) continue;
                    ulong actionId = entry.m_1D286093;
                    ulong textureId = entry.m_40E0AC9D;
                    if ((actionId >> 32) != 0x0A900000UL || (actionId & 0xFFFFFFFFUL) == 0) continue;
                    if ((textureId >> 48) != 0x0C00UL || textureId == 0x0C00000000000000UL) continue;
                    textures[Hex(actionId)] = Hex(textureId);
                }
            }
        }

        WriteJson(
            Path.Combine(outputDir, "asset_categories_174.json"),
            new Dictionary<string, object>
            {
                ["version"] = 1,
                ["build"] = TargetBuild,
                ["assets"] = categories,
            },
            jsonOpts
        );
        WriteJson(
            Path.Combine(outputDir, "asset_textures_174.json"),
            new Dictionary<string, object>
            {
                ["version"] = 1,
                ["build"] = TargetBuild,
                ["assets"] = textures,
            },
            jsonOpts
        );
        Console.WriteLine($"Enriched wheel catalogs: {categories.Count} action categories, {textures.Count} action textures.");
    }

    private static bool TryParseHexGuid(string text, out ulong value)
    {
        if (text.StartsWith("0x", StringComparison.OrdinalIgnoreCase))
            return ulong.TryParse(text.AsSpan(2), NumberStyles.AllowHexSpecifier, CultureInfo.InvariantCulture, out value);
        value = 0;
        return false;
    }

    private static double ReadDouble(JsonElement element, string primary, string secondary, double fallback)
    {
        if (element.TryGetProperty(primary, out var p) && p.ValueKind == JsonValueKind.Number)
            return p.GetDouble();
        if (element.TryGetProperty(secondary, out var s) && s.ValueKind == JsonValueKind.Number)
            return s.GetDouble();
        return fallback;
    }

    private static void WriteJson<T>(string path, T value, JsonSerializerOptions options)
    {
        using var stream = File.Open(path, FileMode.CreateNew, FileAccess.Write);
        JsonSerializer.Serialize(stream, value, options);
    }
}
