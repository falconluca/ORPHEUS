"""Export Practice Range (0688) and Junkenstein (06C9) map geometry keys, props, and map tables without PowerShell 7."""

import json
from pathlib import Path
import subprocess

from runtime_voice import user_locale, voice_locales

JUNKENSTEIN_MAP = 0x08000000000006C9
JUNKENSTEIN_MODES = (0x0230000000000003, 0x023000000000002A)


def missing_junkenstein_spawns(path):
    if not path.is_file():
        return True
    maps = json.loads(path.read_text(encoding="utf-8"))
    return not maps.get(f"0x{JUNKENSTEIN_MAP:016X}", {}).get("spawns")


def defender_spawns(directory):
    from tools import extract_game_maps as game_maps
    header, = (directory / "ents").glob("*_entities.xml")
    base, entities = game_maps.read_map(directory / "raw", JUNKENSTEIN_MAP & 0xffffffff)
    instances = game_maps.instance_data(directory / "ents", int(header.stem.split("_")[0], 16))
    spawns = []
    for ordinal, (entity, data) in enumerate(zip(entities, instances, strict=True)):
        tags = game_maps.target_tags(data)
        if 0x0310 in tags:
            spawns.append({
                "team": 0, "position": [game_maps.f32(v) for v in entity["position"]],
                "yaw": game_maps.yaw(entity["rotation"]), "placeable": base + ordinal,
                "entity_index": ordinal, "rotation": [game_maps.f32(v) for v in entity["rotation"]],
                "tags": [game_maps.hex_guid(game_maps.guid(t, 0x6C)) for t in tags],
                "teams": game_maps.spawn_teams(data),
            })
    if not spawns:
        raise ValueError("No defender spawn points (tag 0310) found for Junkenstein (06C9)")
    return spawns


def _guid_list(guids) -> str:
    return ",".join(f"0x{guid:016X}" for guid in guids)


def _export_records(
    helper: list[str],
    game: Path,
    locales: tuple[str, str],
    catalog_path: Path,
    selector_flag: str,
    selector_value: str,
    *,
    include_root_models: bool = False,
    map_chunks: bool = False,
) -> dict[int, dict]:
    from ow174.game.casc import RecordCatalog

    command = [
        *helper,
        str(game),
        locales[0],
        locales[1],
        selector_flag,
        selector_value,
        "--out",
        str(catalog_path),
    ]
    if include_root_models:
        command.append("--include-root-models")
    subprocess.run(command, check=True, timeout=300)
    return RecordCatalog.load(catalog_path, collision_chunks=map_chunks).records


def junkenstein_map_record(xml, extracted_maps_path, map_06c9_dir):
    from tools import extract_game_maps as game_maps
    defs, models = game_maps.components(xml)
    mode_ids = game_maps.modes(xml)
    english = json.loads(extracted_maps_path.read_text(encoding="utf-8"))
    j_header = next(
        (h for h in game_maps.headers(xml) if h.get("map") == (JUNKENSTEIN_MAP & 0xFFFFFFFF)),
        None,
    )
    if j_header is None:
        raise ValueError("Missing 09F map header for Junkenstein (06C9)")
    j_entry = {"name": game_maps.map_name(j_header, english), "state": j_header["state"]}
    j_entry.update(
        game_maps.build_map(
            j_header,
            map_06c9_dir / "raw",
            map_06c9_dir / "ents",
            defs,
            mode_ids,
            models=models,
        )
    )
    if not j_entry.get("spawns"):
        j_entry["spawns"] = defender_spawns(map_06c9_dir)
    return j_entry


def write_maps_and_geometry(
    game: Path,
    version: str,
    selected: set[int],
    helper: list[str],
    xml: Path,
    extracted_maps_path: Path,
    map_06c9_dir: Path,
    out: Path,
) -> None:
    """Write game_maps_174.json, collision_keys_174.json, and collision_props_174.json for 0688 + 06C9."""
    from ow174.game import props
    from ow174.game.casc import Storage
    from ow174.game.collision import chunk_guid
    from ow174.game.content import PRACTICE_RANGE
    from tools import prepare_map_data as maps

    out.mkdir(parents=True, exist_ok=True)

    # 1. Build game_maps_174.json covering Practice Range (0688) and Junkenstein (06C9).
    practice_tmp = out / "_practice_map.json"
    maps.write_practice_map(practice_tmp)
    combined_maps = json.loads(practice_tmp.read_text(encoding="utf-8"))
    practice_tmp.unlink()

    j_entry = junkenstein_map_record(xml, extracted_maps_path, map_06c9_dir)
    combined_maps[f"0x{JUNKENSTEIN_MAP:016X}"] = j_entry
    (out / "game_maps_174.json").write_text(
        json.dumps(combined_maps, indent=2, ensure_ascii=False) + "\n",
        encoding="utf-8",
        newline="\n",
    )

    # 2. Export collision chunks (0x11) and entity chunks (0x0B) for all selected maps in one pass.
    locales = voice_locales(game, version, user_locale())
    chunks = {map_guid: chunk_guid(map_guid) for map_guid in sorted(selected)}
    entity_chunks = {
        map_guid: 0x0DD0000B00000000 | (map_guid & 0xFFFFFFFF)
        for map_guid in sorted(selected)
    }
    chunk_guids = sorted({*chunks.values(), *entity_chunks.values()})
    chunk_records = _export_records(
        helper,
        game,
        locales,
        out / "collision-records.json",
        "--map-chunks",
        _guid_list(chunk_guids),
        map_chunks=True,
    )
    if not set(chunks.values()).issubset(chunk_records.keys()):
        raise ValueError("The local collision index does not cover the selected map chunks")
    if not set(entity_chunks.values()).issubset(chunk_records.keys()):
        raise ValueError("The local export is missing entity chunks for the selected maps")

    collision_keys = {f"0x{map_guid:016X}": chunk_records[guid] for map_guid, guid in chunks.items()}
    (out / "collision_keys_174.json").write_text(
        json.dumps(collision_keys, indent=2) + "\n",
        encoding="utf-8",
        newline="\n",
    )

    # 3. Collect all movement-blocking prop definitions across Practice Range and Junkenstein.
    storage = Storage(game)
    map_placements = {}
    definitions = set()
    for map_guid, ent_guid in entity_chunks.items():
        placement = chunk_records[ent_guid]
        map_placements[f"0x{map_guid:016X}"] = placement
        placed = props.placements(storage.read_record(placement))
        if not placed:
            raise ValueError(f"Expected client placements for map 0x{map_guid:016X}")
        if map_guid == PRACTICE_RANGE.map_guid and any(identifier for _, identifier, *_ in placed):
            raise ValueError("Expected the Practice Range's unfiltered client placements")
        for definition, *_ in placed:
            if definition >> 48 == 0x0400:
                definitions.add(definition)
    sorted_defs = sorted(definitions)
    if not sorted_defs:
        raise ValueError("The local map export contains no prop definitions")

    guids_file = out / "map-prop-guids.txt"
    guids_file.write_text("\n".join(f"0x{guid:016X}" for guid in sorted_defs) + "\n", encoding="utf-8")
    assets = _export_records(
        helper,
        game,
        locales,
        out / "map-prop-records.json",
        "--guids-file",
        str(guids_file),
        include_root_models=True,
    )

    definitions_to_models = {}
    prop_models = {}
    blocking = {}
    for definition in sorted_defs:
        if definition not in assets:
            raise ValueError(f"Missing prop definition {definition:#018x} in local export")
        refs, _ = props.entity_model_refs(storage.read_record(assets[definition]))
        roots = sorted({model for model, client_only in refs if model and not client_only})
        movement_models = []
        for model in roots:
            if model not in assets:
                raise ValueError(f"Missing root model {model:#018x} in local export")
            if model not in blocking:
                blocking[model] = bool(props.model_shapes(storage.read_record(assets[model])))
            if blocking[model]:
                movement_models.append(model)
        if len(movement_models) > 1:
            raise ValueError(f"Prop definition {definition:#018x} has several blocking root models")
        if movement_models:
            model = movement_models[0]
            model_key = f"0x{model:016X}"
            definitions_to_models[f"0x{definition:016X}"] = model_key
            prop_models[model_key] = assets[model]
    if not prop_models:
        raise ValueError("The local map export produced no movement collision props")

    prop_modes = {f"0x{PRACTICE_RANGE.mode_guid:016X}": []}
    for mode_guid in JUNKENSTEIN_MODES:
        mode_index = mode_guid & 0xFFFFFFFF
        allowed = sorted(mode_ids.get(mode_index, set()))
        prop_modes[f"0x{mode_guid:016X}"] = [f"0x{ident:016X}" for ident in allowed]

    prop_data = {
        "_source": "Local build 104319 Practice Range and Junkenstein movement collision props",
        "maps": map_placements,
        "defs": definitions_to_models,
        "models": prop_models,
        "modes": prop_modes,
    }
    (out / "collision_props_174.json").write_text(
        json.dumps(prop_data, indent=2) + "\n",
        encoding="utf-8",
        newline="\n",
    )
