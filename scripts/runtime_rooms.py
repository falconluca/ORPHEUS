"""Merge native 104319 room-visibility placements without changing a linked input pack."""

import json
import math
import os
import re

PRACTICE = "0x0800000000000688"
ROOM_GRAPHS = {0x00F6, 0x0D73}


def room_visual_issue(path):
    if not path.is_file():
        return "Missing map environment catalog"
    maps = json.loads(path.read_text(encoding="utf-8")).get("maps", {})
    if not maps.get(PRACTICE, {}).get("spawn_room_visuals"):
        return "Missing authored Practice Range spawn-room visuals"
    return None


def replace_json(path, document):
    replacement = path.with_suffix(".new")
    with replacement.open("w", encoding="utf-8", newline="\n") as stream:
        stream.write(json.dumps(document, ensure_ascii=False, indent=2) + "\n")
        stream.flush()
        os.fsync(stream.fileno())
    replacement.replace(path)
    with path.open("r+b") as stream:
        os.fsync(stream.fileno())


def merge_room_visuals(environment, extracted):
    catalog = json.loads(environment.read_text(encoding="utf-8"))
    placements = json.loads(extracted.read_text(encoding="utf-8"))
    if not placements.get(PRACTICE):
        raise ValueError("No modeled room boundaries found in the 104319 Practice Range")
    for guid, rows in placements.items():
        if rows or guid in catalog["maps"]:
            catalog["maps"].setdefault(guid, {"lethal_volumes": []})["spawn_room_visuals"] = rows
    replace_json(environment, catalog)


def missing_fall_heights(environment, map_catalog):
    if not environment.is_file() or not map_catalog.is_file():
        return True
    settings = json.loads(environment.read_text(encoding="utf-8"))["maps"]
    maps = json.loads(map_catalog.read_text(encoding="utf-8"))
    return any(not valid_fall_height(settings.get(key, {}).get("fall_height")) for key in maps)


def valid_fall_height(value):
    return type(value) in (int, float) and math.isfinite(value)


def merge_fall_heights(environment, extracted, map_catalog):
    catalog = json.loads(environment.read_text(encoding="utf-8"))
    maps = json.loads(map_catalog.read_text(encoding="utf-8"))
    heights = json.loads(extracted.read_text(encoding="utf-8"))
    for key, record in maps.items():
        height = heights.get(key)
        if not valid_fall_height(height):
            raise ValueError(f"Missing 104319 fall height for {key}")
        entry = catalog["maps"].setdefault(key, {"lethal_volumes": []})
        safe = [p["position"][1] for p in (*record.get("spawns", []), *entry.get("health_packs", []))]
        if any(y <= height for y in safe):
            raise ValueError(f"A spawn or health pack is below the fall height for {key}")
        entry["fall_height"] = height
    replace_json(environment, catalog)


def valid_guid(value):
    return isinstance(value, str) and re.fullmatch(r"0x[0-9A-Fa-f]{16}", value) is not None


def valid_hero_rooms(rows):
    if not isinstance(rows, list) or len(rows) > 256:
        return False
    for room in rows:
        if not isinstance(room, dict) or set(room) - {"team", "boxes", "modes"}:
            return False
        if "team" not in room or room["team"] is not None and (
            type(room["team"]) is not int or room["team"] not in (0, 1)
        ):
            return False
        boxes = room.get("boxes")
        if not isinstance(boxes, list) or not 1 <= len(boxes) <= 256:
            return False
        for box in boxes:
            if not isinstance(box, list) or len(box) != 10 or not all(
                type(v) in (int, float) and math.isfinite(v) for v in box
            ):
                return False
            if sum(v * v for v in box[:4]) < 1e-12 or any(v <= 0 for v in box[7:]):
                return False
        modes = room.get("modes")
        if modes is not None and (
            not isinstance(modes, list) or not all(valid_guid(mode) for mode in modes)
        ):
            return False
    return True


def hero_room_issue(environment, map_catalog=None):
    if not environment.is_file():
        return "Missing map environment catalog"
    maps = json.loads(environment.read_text(encoding="utf-8")).get("maps", {})
    practice = maps.get(PRACTICE, {}).get("hero_rooms")
    if not practice:
        return "Missing authored Practice Range hero-change rooms"
    selected = json.loads(map_catalog.read_text(encoding="utf-8")) if map_catalog is not None else maps
    for key in set(selected) | {PRACTICE}:
        rows = maps.get(key, {}).get("hero_rooms")
        if not valid_hero_rooms(rows):
            return f"Missing or invalid authored hero-change rooms for {key}"
    return None


def merge_hero_rooms(environment, extracted, map_catalog):
    catalog = json.loads(environment.read_text(encoding="utf-8"))
    selected = json.loads(map_catalog.read_text(encoding="utf-8"))
    rooms = json.loads(extracted.read_text(encoding="utf-8"))
    if not isinstance(rooms, dict) or not rooms.get(PRACTICE):
        raise ValueError("No authored hero-change AREA found in the 104319 Practice Range")
    if any(not valid_guid(key) or not valid_hero_rooms(rows) for key, rows in rooms.items()):
        raise ValueError("Invalid authored hero-change room metadata")
    missing = set(selected) - rooms.keys()
    if missing:
        raise ValueError(f"Missing hero-change room survey for {sorted(missing)[0]}")
    for key, rows in rooms.items():
        if rows or key in catalog["maps"] or key in selected:
            catalog["maps"].setdefault(key, {"lethal_volumes": []})["hero_rooms"] = rows
    replace_json(environment, catalog)
