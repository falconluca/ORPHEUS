"""Client-derived stages for scripts/runtime.py. Source builds and data caches are private."""

import gzip
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

from build_runtime_state_metadata import (
    asset_categories,
    asset_textures,
    import_model_hardpoints,
    import_model_skeletons,
    write_bundle,
)
from runtime_map_records import (
    JUNKENSTEIN_MAP, JUNKENSTEIN_MODES, defender_spawns, junkenstein_map_record,
    missing_junkenstein_spawns, write_maps_and_geometry, _export_records,
)
from runtime_health_packs import health_pack_issue, merge_health_packs
from runtime_rooms import (ROOM_GRAPHS, hero_room_issue, merge_fall_heights, merge_hero_rooms,
                           merge_room_visuals, missing_fall_heights, replace_json, room_visual_issue)
from runtime_tools import extraction_tools, preflight_host_tools
from runtime_status import STATUS_SCRIPTS, read_status_roots, status_scripts
from runtime_validation import REQUIRED_COLLISION, REQUIRED_JUNKENSTEIN, stock_model_issue
from runtime_voice import VOICE_CATALOGS, user_locale, voice_locales, voice_catalog_issue
from runtime_animation_timing import ALIASES_FILE, CATALOG as BODY_TIMINGS, body_timing_issue, write_body_timings


def variant(files):
    digest = hashlib.sha256()
    for file in sorted(files):
        digest.update(file.name.encode() + b"\0")
        with file.open("rb") as stream:
            digest.update(hashlib.file_digest(stream, "sha256").digest())
    return digest.hexdigest()[:16]


def checkpoint(dest, produce):
    """Publish each completed export once; a failed process leaves the last good stage intact."""
    if dest.is_dir():
        return dest
    dest.parent.mkdir(parents=True, exist_ok=True)
    print(f"Generating {dest.name} ...", flush=True)
    with tempfile.TemporaryDirectory(dir=dest.parent, prefix=".extract-") as tmp:
        output = Path(tmp) / "result"
        produce(output)
        try:
            output.rename(dest)
        except OSError:
            if not dest.is_dir():
                raise
    return dest


def sdk_tool(project, scratch, dependencies):
    workspace = scratch / project.stem
    binary = workspace / "release" / (project.stem + ".dll")
    if not binary.exists():
        workspace.mkdir()
        for file in (project, *project.parent.glob("*.cs")):
            shutil.copyfile(file, workspace / file.name)
        subprocess.run(["dotnet", "build", str(workspace / project.name), "-c", "Release",
                        f"-p:DataToolDir={dependencies}", "--output", str(binary.parent)], check=True)
    return ["dotnet", str(binary), str(dependencies)]


def import_stock_models(graph, directory):
    points = import_model_hardpoints(graph, directory / "stock-model-anchors.json")
    bones = import_model_skeletons(graph, directory / "stock-skeletons.json")
    if issue := stock_model_issue(graph["bodies"]):
        raise ValueError(issue)
    return points, bones



def import_installed_receivers(graph, xml, game, raw, scratch, dependencies):
    """Read model content through the pinned, verified local CASC record exporter."""
    from runtime import ROOT, VERSION
    from runtime_receivers import import_raycast_receivers, model_asset_guid, receiver_model_refs
    from ow174.game import props
    from ow174.game.casc import RecordCatalog, Storage

    models = sorted({model_asset_guid(model) for model, _ in receiver_model_refs(graph, xml).values()})
    if not models:
        return len(import_raycast_receivers(graph, xml, lambda _: None, props))
    project = ROOT / "scripts/tools/casc_records/CascRecords.csproj"
    schema = variant([project, *project.parent.glob("*.cs")])
    selector = ",".join(f"0x{guid:016X}" for guid in models)
    stage = hashlib.sha256((schema + selector).encode()).hexdigest()[:16]
    def export(out):
        out.mkdir()
        helper = sdk_tool(project, scratch, dependencies)
        locales = voice_locales(game, VERSION, user_locale())
        _export_records(helper, game, locales, out / "records.json", "--asset-guids", selector)
    output = checkpoint(raw / f"raycast-receiver-records-v1-{stage}", export)
    records = RecordCatalog.load(output / "records.json").records
    missing = set(models) - records.keys()
    if missing:
        raise ValueError("Missing verified native receiver models: " +
                         ", ".join(f"0x{guid:016X}" for guid in sorted(missing)))
    storage = Storage(game)
    count = import_raycast_receivers(
        graph, xml, lambda model: storage.read_record(records[model_asset_guid(model)]), props)
    return len(count)


def generate(game, cache, raw, view, scratch, mode, tags, anchors, need_rules, projectiles, statuses, junkenstein=False, wheel_assets=False, possession=False, room_graphs=False, hero_settings=False, cast_profiles=False, receivers=False):
    from runtime import ENRICHED_CATALOGS, GRAPH, ROOT, VERSION, link_input

    require_cargo = not (os.environ.get("ORPHEUS_SERVER_BIN") and os.environ.get("ORPHEUS_PACKER_BIN"))
    preflight_host_tools(require_cargo=require_cargo)
    # Allow net6.0 DataTool.exe to roll forward seamlessly to the installed .NET 8+ runtime
    # when .NET 6 runtime is absent (when .NET 6 is installed, Major still prefers 6.x).
    os.environ.setdefault("DOTNET_ROLL_FORWARD", "Major")

    reference, owlib, tool = extraction_tools(cache / "tools")
    sys.path[:0] = [str(reference), str(reference / "src"), str(reference / "tools")]
    from ow174.game.content import PRACTICE_RANGE
    from ow174.paths import CLIENT_CATALOGS
    from tools import (
        extract_game_graphs,
        extract_map_world,
        extract_pve_npcs,
        prepare_client_gameplay as gameplay,
        prepare_junkenstein_runtime,
    )
    from tools.prepare_client_catalogs import prepare_catalogs, run_data_tool

    selected = {PRACTICE_RANGE.map_guid, JUNKENSTEIN_MAP}
    data = view / "data"
    core = set(gameplay.XML_TYPES) - {GRAPH, "game_queues_174.json"}
    missing_core = {name for name in core if not (data / name).is_file()}
    need_queues = not (data / "game_queues_174.json").is_file()
    need_resource_keys = not (data / "resource_keys_174.json").is_file()
    need_schemas = (
        not (data / "schemas_174.json").is_file()
        or not (data / "game_schemas_174.json").is_file()
        or not (data / "lobby_state_blob.key").is_file()
    )
    geo_names = ("game_maps_174.json", "collision_keys_174.json", "collision_props_174.json")
    need_geo = any(not (data / name).is_file() for name in geo_names)
    maps_path = data / "game_maps_174.json"
    need_defender_spawns = maps_path.is_file() and missing_junkenstein_spawns(maps_path)
    need_junkenstein_files = any(not (view / name).is_file() for name in REQUIRED_JUNKENSTEIN)

    def use(file, *, replace=False):
        dest = data / file.name
        if replace and dest.is_file():
            # Replace only the temporary view link, preserving supplied inputs.
            temporary = dest.with_name(dest.name + ".refresh")
            link_input(file, temporary)
            os.replace(temporary, dest)
        elif not dest.is_file():
            link_input(file, dest)

    if need_schemas:
        from runtime_pe_schemas import write_pe_schemas
        pe_schemas = checkpoint(raw / "pe-schemas-v2", lambda out: write_pe_schemas(game, out))
        for name in ("schemas_174.json", "game_schemas_174.json", "lobby_state_blob.key"):
            use(pe_schemas / name)

    if not all((data / name).is_file() for name in CLIENT_CATALOGS):
        catalogs = checkpoint(raw / "catalogs", lambda out: prepare_catalogs(game, tool, out))
        for name in CLIENT_CATALOGS:
            use(catalogs / name)

    if (any(not (data / name).is_file() for name in VOICE_CATALOGS)
            or voice_catalog_issue(data / "player_voice_174.json")):
        text, speech = voice_locales(game, VERSION, user_locale())
        project = ROOT / "scripts/tools/voice_catalog/VoiceCatalog.csproj"
        def export_voice(out):
            helper = sdk_tool(project, scratch, tool.parent)
            subprocess.run([*helper, str(game), text, speech, str(out)], check=True)
        schema = variant([project, *project.parent.glob("*.cs")])
        voice = checkpoint(raw / f"voice-{text}-{speech}-{schema}", export_voice)
        for name in VOICE_CATALOGS:
            use(voice / name, replace=True)

    # Keep a separate atomic cache for each STU family. Export XML before map geometry so
    # both Practice Range + Junkenstein map tables and Junkenstein NPC/world files share it.
    xml = raw / "xml-guid-v1"
    families = {family for name in missing_core for family in gameplay.XML_TYPES[name]}
    need_body_timings = bool(body_timing_issue(data / BODY_TIMINGS))
    if need_body_timings:
        families.add("003")
    if not hero_settings:
        families.add("054")
    if not cast_profiles:
        families.add("097")
    if not (receivers and projectiles and statuses and junkenstein and possession and room_graphs):
        families.update(("003", "098"))
    if need_geo or need_junkenstein_files or need_defender_spawns:
        families.update(("003", "09F", "0C5"))
    if need_junkenstein_files or not junkenstein:
        families.update(("003", "01B", "075"))
    if not mode:
        families.update((*gameplay.XML_TYPES[GRAPH], "0C5"))
    if not tags or not projectiles or not statuses or not possession:
        families.add("003")
    if not projectiles or not statuses or not possession or not room_graphs:
        families.add("01B")
    if need_rules or not (data / "retail_templates.json").is_file():
        families.add("075")
    if need_rules:
        families.update(("0C5", "0C6"))
    if not (data / STATUS_SCRIPTS).is_file():
        families.add("053")
    if need_queues:
        families.update(gameplay.XML_TYPES["game_queues_174.json"])

    def export_xml(out, kind):
        helper = sdk_tool(ROOT / "scripts/tools/stu_xml/StuXml.csproj", scratch, tool.parent)
        subprocess.run([*helper, str(game), kind, str(out)], check=True)
        if not any(out.glob("*.xml")):
            raise ValueError(f"DataTool returned no {kind} XML records")

    for family in sorted(families):
        checkpoint(xml / family, lambda out, kind=family: export_xml(out, kind))

    if "053" in families and not (data / STATUS_SCRIPTS).is_file():
        output = scratch / STATUS_SCRIPTS
        output.write_text(json.dumps(status_scripts(xml / "053"), allow_nan=False), encoding="utf-8")
        use(output)

    if need_resource_keys:
        def export_090(out):
            run_data_tool(tool, game, "extract-stu-type", str(out.parent), "090", "--xml")
            folder = out.parent / "090"
            if not any(folder.glob("*.xml")):
                raise ValueError("DataTool returned no 090 XML records")
            folder.rename(out)

        checkpoint(xml / "090", export_090)
        from runtime_resource_keys import write_resource_keys
        rk_dir = checkpoint(
            raw / "resource-keys-v2",
            lambda out: write_resource_keys(xml / "090", out / "resource_keys_174.json", game_dir=game),
        )
        use(rk_dir / "resource_keys_174.json")

    map_06c9 = None
    map_project = ROOT / "scripts/tools/map_entities/MapEntities.csproj"
    map_schema = variant([map_project, *map_project.parent.glob("*.cs")])
    if need_geo or need_junkenstein_files or need_defender_spawns:
        def export_map_06c9(out):
            helper = sdk_tool(map_project, scratch, tool.parent)
            subprocess.run([*helper, str(game), "06C9", str(out)], check=True)
        map_06c9 = checkpoint(raw / f"map-06C9-{map_schema}", export_map_06c9)

    if need_defender_spawns:
        maps = json.loads(maps_path.read_text(encoding="utf-8"))
        key = f"0x{JUNKENSTEIN_MAP:016X}"
        if key in maps:
            maps[key]["spawns"] = defender_spawns(map_06c9)
        else:
            maps[key] = junkenstein_map_record(xml, data / "extracted_maps.json", map_06c9)
        replace_json(maps_path, maps)

    if need_geo:
        def geometry(out):
            helper = sdk_tool(ROOT / "scripts/tools/casc_records/CascRecords.csproj", scratch, tool.parent)
            write_maps_and_geometry(
                game, VERSION, selected, helper, xml, data / "extracted_maps.json", map_06c9, out
            )
        geo = checkpoint(raw / "practice-and-junkenstein-maps-v2", geometry)
        for name in geo_names:
            use(geo / name)

    caches = [view / name for name in REQUIRED_COLLISION]
    if any(not file.is_file() for file in caches):
        inputs = {f"data/{name}": data / name for name in geo_names}
        def collision(out):
            workspace = out.parent / "map-runtime"
            for name, file in inputs.items():
                link_input(file, workspace / name)
            env = {**os.environ, "PYTHONPATH": str(reference / "src"),
                   "ORPHEUS_RUNTIME_DIR": str(workspace)}
            command = [sys.executable, "-B", str(reference / "tools/build_collision.py"),
                       "0688", "06C9", "--game", str(game)]
            for flags in ([], ["--ray-geometry"]):
                subprocess.run(command + flags, env=env, check=True)
            (workspace / "collision").rename(out)
        local = checkpoint(raw / f"collision-v3-{variant(inputs.values())}", collision)
        for file in caches:
            if not file.is_file():
                link_input(local / file.name, file)

    if need_junkenstein_files:
        def export_junkenstein(out):
            out.mkdir(parents=True)
            enums = extract_game_graphs.EnumTables(owlib / "TankLib/STU/Types")
            npcs = extract_pve_npcs.extract(
                xml, enums, ["1=175=Zomnic", "2=176=Shock-Tire", "3=177=Zombardier"]
            )
            (out / "junkenstein-npcs.json").write_text(
                json.dumps(npcs, indent=2) + "\n", encoding="utf-8"
            )
            chunk = next((map_06c9 / "raw").glob("000B*06C9.0BC"), None)
            if chunk is None:
                raise ValueError("Missing 000B000006C9.0BC entity chunk in map-06C9 export")
            world_types = extract_map_world.WorldTypes(owlib / "TankLib/STU/Types")
            world = extract_map_world.collect(
                0x6C9, map_06c9 / "entities_world.xml", chunk, xml / "003", world_types
            )
            (out / "junkenstein-map-world.json").write_text(
                json.dumps(world, ensure_ascii=False, separators=(",", ":")), encoding="utf-8"
            )
            print(
                f"Prepared Junkenstein PvE data ({len(npcs['definitions'])} NPCs, "
                f"{len(world['entities'])} map entities).",
                flush=True,
            )
        j_out = checkpoint(raw / "junkenstein-v1", export_junkenstein)
        for rel in REQUIRED_JUNKENSTEIN:
            target = view / rel
            if not target.is_file():
                link_input(j_out / Path(rel).name, target)

    def strings(out):
        out.mkdir()
        run_data_tool(tool, game, "dump-strings", "--json", f"--out={out / 'strings_enUS.json'}", "--language=enUS")
        if not (out / "strings_enUS.json").is_file():
            raise ValueError("DataTool did not export the requested English string catalog")

    if need_queues:
        checkpoint(xml / "07C", strings)
    if missing_core:
        paths = {p.name: p for p in data.iterdir()}
        for name in core:
            paths.setdefault(name, data / name)
        dependency_names = {"collision_props_174.json", "extracted_heroes.json",
                            "ai_spawners_174.json", "game_heroes_174.json"}
        inputs = [data / name for name in dependency_names - missing_core if (data / name).is_file()]
        stage = hashlib.sha256(",".join(sorted(missing_core)).encode()).hexdigest()[:8]
        output = checkpoint(raw / f"tables-{stage}-{variant(inputs)}", lambda out:
                            gameplay.prepare_gameplay(xml, owlib, out, paths, missing_core, game=game, maps=selected))
        for name in missing_core:
            use(output / name)
    enriched = None
    if not wheel_assets or any(not (data / name).is_file() for name in ENRICHED_CATALOGS):
        text, speech = voice_locales(game, VERSION, user_locale())
        project = ROOT / "scripts/tools/enriched_catalog/EnrichedCatalog.csproj"
        movers_file = data / "game_movers_174.json"
        map_defaults = ROOT / "rust/src/map_environment_defaults.json"
        def export_enriched(out):
            helper = sdk_tool(project, scratch, tool.parent)
            subprocess.run(
                [*helper, str(game), text, speech, str(movers_file), str(map_defaults), str(out)],
                check=True,
            )
        schema = variant([project, *project.parent.glob("*.cs"), movers_file, map_defaults])
        enriched = checkpoint(raw / f"enriched-{text}-{speech}-{schema}", export_enriched)
        for name in ENRICHED_CATALOGS:
            if not (data / name).is_file():
                use(enriched / name)
    if need_body_timings:
        timing_source = ROOT / "scripts/runtime_animation_timing.py"
        timing_schema = variant([timing_source, ALIASES_FILE,
                                 data / BODY_TIMINGS, data / "emote_durations_174.json"])
        def export_body_timings(out):
            write_body_timings(data / BODY_TIMINGS, data / "emote_durations_174.json",
                               xml / "003", out / BODY_TIMINGS)
        timing = checkpoint(raw / f"body-animation-timings-{timing_schema}", export_body_timings)
        use(timing / BODY_TIMINGS, replace=True)
    environment = data / "map_environment_174.json"
    if health_pack_issue(environment, maps_path):
        def export_packs(out):
            helper = sdk_tool(map_project, scratch, tool.parent)
            subprocess.run([*helper, str(game), "--health-packs", str(out)], check=True)
        packs = checkpoint(raw / f"map-health-packs-{map_schema}", export_packs)
        merge_health_packs(environment, maps_path, packs / "health-packs.json")
    if room_visual_issue(environment):
        def export_rooms(out):
            helper = sdk_tool(map_project, scratch, tool.parent)
            subprocess.run([*helper, str(game), "--spawn-visuals", str(out)], check=True)
        rooms = checkpoint(raw / f"spawn-visuals-{map_schema}", export_rooms)
        merge_room_visuals(environment, rooms / "spawn-visuals.json")
    if hero_room_issue(environment, maps_path):
        def export_hero_rooms(out):
            helper = sdk_tool(map_project, scratch, tool.parent)
            subprocess.run([*helper, str(game), "--hero-rooms", str(out)], check=True)
        hero_rooms = checkpoint(raw / f"hero-rooms-{map_schema}", export_hero_rooms)
        merge_hero_rooms(environment, hero_rooms / "hero-rooms.json", maps_path)
    if missing_fall_heights(environment, maps_path):
        def export_fall_heights(out):
            helper = sdk_tool(map_project, scratch, tool.parent)
            subprocess.run([*helper, str(game), "--fall-heights", str(out)], check=True)
        boundaries = checkpoint(raw / f"map-fall-heights-{map_schema}", export_fall_heights)
        merge_fall_heights(environment, boundaries / "fall-heights.json", maps_path)
    if not (data / "retail_templates.json").is_file():
        from runtime_lobby_templates import write_lobby_templates
        count = write_lobby_templates(
            data / "schemas_174.json",
            data,
            data / "retail_templates.json",
            xml_075=xml / "075",
        )
        print(f"Synthesized {count} clean-room lobby template messages.", flush=True)
    if need_queues:
        paths = {p.name: p for p in data.iterdir()}
        paths.setdefault("game_queues_174.json", data / "game_queues_174.json")
        queue_deps = [
            data / name
            for name in ("collision_props_174.json", "extracted_heroes.json", "retail_templates.json")
            if (data / name).is_file()
        ]
        q_stage = hashlib.sha256(b"game_queues_174.json").hexdigest()[:8]
        q_out = checkpoint(raw / f"tables-{q_stage}-{variant(queue_deps)}", lambda out:
                           gameplay.prepare_gameplay(xml, owlib, out, paths, {"game_queues_174.json"}, game=game, maps=selected))
        use(q_out / "game_queues_174.json")

    args = []
    if need_rules:
        from runtime_rulesets import collect_rulesets
        mode_guids = [
            f"0x{PRACTICE_RANGE.mode_guid:016X}",
            *(f"0x{m:016X}" for m in JUNKENSTEIN_MODES),
        ]
        profiles = collect_rulesets(xml, data / "game_heroes_174.json", mode_guids)
        (scratch / "mode-rulesets.json").write_text(json.dumps(profiles, allow_nan=False), encoding="utf-8")
    if not tags:
        args.extend(["--target-tags-xml", xml / "003"])
    stored = data / GRAPH
    if not mode:
        if stored.exists():
            raise ValueError(f"The supplied {GRAPH} lacks mode data. Use an inputs directory without this partial graph to regenerate it.")
        def export_graph(out):
            out.mkdir()
            graphs = extract_game_graphs.collect(
                xml, extract_game_graphs.EnumTables(owlib / "TankLib/STU/Types"),
                mode_xml=xml / "0C5", hero_table=data / "game_heroes_174.json",
                ai_spawners=data / "ai_spawners_174.json", selected_maps=selected)
            unavailable = xml / "01B/unreadable.txt"
            if unavailable.is_file():
                names = unavailable.read_text(encoding="utf-8-sig").splitlines()
                failed = {int(name.split(".")[0], 16) for name in names if name.strip()}
                required = sorted(failed.intersection(graphs["missing"]))
                if required:
                    raise ValueError("DataTool could not decode referenced graphs: " +
                                     ", ".join(f"{index:012X}.01B" for index in required))
            extract_game_graphs.write_bundle(out / GRAPH, graphs)
        sources = [data / "game_heroes_174.json", data / "ai_spawners_174.json"]
        exported = checkpoint(raw / f"graphs-guid-v1-{variant(sources)}", export_graph)
        use(exported / GRAPH)
    update_bundle = not (anchors and projectiles and statuses and junkenstein and wheel_assets and possession and room_graphs and hero_settings and cast_profiles and receivers)
    if update_bundle:
        with gzip.open(stored, "rt", encoding="utf-8") as stream:
            graph = json.load(stream)
    if not hero_settings:
        from runtime_hero_settings import import_hero_settings
        import_hero_settings(graph["bodies"], xml / "054/000000000126.054.xml")
    if not (projectiles and statuses and junkenstein and possession and room_graphs):
        from runtime_graph_closure import import_graph_dependencies
        from runtime_projectiles import import_persistent_entities, persistent_entity_issue
        from runtime_possession import import_possessable_bodies, possession_issue
        from tools import extract_game_movers
        enums = extract_game_graphs.EnumTables(owlib / "TankLib/STU/Types")
        added = set()
        if not room_graphs:
            known = {row["index"] for row in graph["graphs"]}
            rows = import_graph_dependencies(ROOM_GRAPHS - known, xml / "01B", enums, extract_game_graphs, known, {})
            graph["graphs"] = sorted([*graph["graphs"], *rows], key=lambda row: row["index"])
            added.update(row["index"] for row in rows)
            graph["missing"] = sorted(set(graph.get("missing", [])) - added)
        if not statuses:
            roots = read_status_roots(data / STATUS_SCRIPTS)
            known = {row["index"] for row in graph["graphs"]}
            edges = {}
            rows = import_graph_dependencies(roots, xml / "01B", enums, extract_game_graphs, known, edges)
            graph["status_graph_dependencies"] = edges
            graph["graphs"] = sorted([*graph["graphs"], *rows], key=lambda row: row["index"])
            added.update(row["index"] for row in rows)
            graph["missing"] = sorted(set(graph.get("missing", [])) - added)
            print(f"Resolved {len(roots)} status roots and {len(edges)} reachable StateScript graphs.", flush=True)
        if not junkenstein:
            graph = prepare_junkenstein_runtime.prepare(graph, xml, enums)
            added.update(graph["junkenstein"]["added_graphs"])
            print(
                f"Prepared Junkenstein graph overlay ({len(graph['junkenstein']['pairs'])} enemy pairs, "
                f"{len(graph['junkenstein']['added_graphs'])} additional graphs).",
                flush=True,
            )
        mover_path = data / "game_movers_174.json"
        if not possession or possession_issue(graph, mover_path):
            movers = json.loads(mover_path.read_text(encoding="utf-8"))
            added.update(import_possessable_bodies(graph, xml, enums, extract_game_graphs, extract_game_movers, movers))
            # The staged catalog can be a hard link to the caller's verified input.
            updated = scratch / "possessable-movers.json"
            updated.write_text(json.dumps(movers, sort_keys=True, indent=2) + "\n", encoding="utf-8")
            updated.replace(mover_path)
        # Additional body and status graphs can declare new persistent projectiles.
        if not projectiles or persistent_entity_issue(graph):
            added.update(import_persistent_entities(graph, xml / "003", enums, extract_game_graphs))
        if mode and added:
            groups = scratch / "additional-state-groups"
            groups.mkdir()
            for index in sorted(added):
                name = f"{index:012X}.01B.xml"
                link_input(xml / "01B" / name, groups / name)
            args.extend(["--state-groups-xml", groups])
        print(f"Imported {len(graph['persistent_projectiles'])} persistent projectile definitions "
              f"and {len(added)} additional StateScript graphs.", flush=True)
    if not mode:
        args.extend(["--state-groups-xml", xml / "01B"])
    if not anchors:
        hero_table = data / "game_heroes_174.json"
        def export_models(out):
            helper = sdk_tool(ROOT / "scripts/tools/model_anchors/ModelAnchors.csproj", scratch, tool.parent)
            subprocess.run([*helper, str(game), str(hero_table), str(out)], check=True)
        # Include the exporter in the identity so an older position-only
        # checkpoint cannot masquerade as the new full-frame metadata.
        exporter = ROOT / "scripts/tools/model_anchors/Program.cs"
        models = checkpoint(raw / f"models-frames-{variant([hero_table, exporter])}", export_models)
        count, bones = import_stock_models(graph, models)
        print(f"Imported {count} attachment positions and {bones} reference bone transforms.", flush=True)
    if not wheel_assets:
        graph["asset_categories"] = asset_categories(enriched / "asset_categories_174.json")
        graph["asset_textures"] = asset_textures(enriched / "asset_textures_174.json")
        print(
            f"Imported wheel metadata ({len(graph['asset_categories'])} action categories, "
            f"{len(graph['asset_textures'])} action textures).",
            flush=True,
        )
    if update_bundle:
        from runtime_receivers import receiver_metadata_issue
        if not receivers or receiver_metadata_issue(graph):
            count = import_installed_receivers(graph, xml, game, raw, scratch, tool.parent)
            print(f"Imported {count} authored native ray receiver meshes and policies.", flush=True)
        if not cast_profiles:
            from runtime_cast_profiles import import_static_ray_profiles
            import_static_ray_profiles(graph, xml / "097")
        output = scratch / GRAPH
        write_bundle(output, graph)
        args.extend(["--game-graphs", output])
    if not (data / "statescript_codecs_174.json").is_file():
        from runtime_statescript_codecs import write_statescript_codecs
        active_graph = (scratch / GRAPH) if (scratch / GRAPH).is_file() else stored
        count = write_statescript_codecs(
            data / "statescript_codecs_174.json",
            graph_bundle=active_graph,
            owlib_types=owlib / "TankLib/STU/Types",
        )
        print(f"Generated StateScript codec table ({count} state classes).", flush=True)
    return args
