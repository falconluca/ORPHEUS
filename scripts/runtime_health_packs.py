"""Keep the gameplay and mirrored health pack lists tied to the same 104319 placements."""

import json
import math

from runtime_rooms import PRACTICE, replace_json


def health_pack_issue(environment, map_catalog):
    if not environment.is_file() or not map_catalog.is_file():
        return "Missing health pack catalogs"
    settings = json.loads(environment.read_text(encoding="utf-8")).get("maps", {})
    maps = json.loads(map_catalog.read_text(encoding="utf-8"))
    for key, record in maps.items():
        table = record.get("health_packs")
        packs = settings.get(key, {}).get("health_packs", [])
        if not isinstance(table, list) or not isinstance(packs, list):
            return f"Missing health pack placements for {key}"
        if any(not isinstance(p, dict) or type(p.get("placeable")) is not int for p in table):
            return f"Invalid mirrored health pack in {key}"
        if any(not isinstance(p, dict) or type(p.get("placeable")) is not int
               or type(p.get("mega")) is not bool for p in packs):
            return f"Missing health pack identity or size in {key}"
        mirrored = set(record.get("mirrored", []))
        ids = {p["placeable"] for p in table}
        if (len(ids) != len(table) or not ids <= mirrored or len(packs) != len(table)
                or {p["placeable"]: p.get("kind") for p in table}
                != {p["placeable"]: "large" if p["mega"] else "small" for p in packs}
                or key == PRACTICE and not ids):
            return f"Mismatched health pack placements in {key}"
    return None


def merge_health_packs(environment, map_catalog, placements):
    catalog = json.loads(environment.read_text(encoding="utf-8"))
    maps = json.loads(map_catalog.read_text(encoding="utf-8"))
    rows = json.loads(placements.read_text(encoding="utf-8"))
    for key in maps.keys() | catalog["maps"].keys():
        if key not in rows:
            if key in maps:
                raise ValueError(f"No 104319 health pack inventory for {key}")
            continue
        specs, table, seen = [], [], set()
        for pack in rows[key]:
            if pack["client_id"] != 0:
                raise ValueError(f"Unexpected client-local health pack for {key}")
            flat, pos, mega = pack["placeable"], pack["position"], pack["mega"]
            if (type(flat) is not int or not 0 <= flat < 0x80000000 or flat in seen
                    or len(pos) != 3 or not all(math.isfinite(n) for n in pos)
                    or type(mega) is not bool):
                raise ValueError(f"Invalid health pack for {key}")
            seen.add(flat)
            spec = {"placeable": flat, "position": pos, "mega": mega}
            if pack["modes"] is not None:
                spec["modes"] = pack["modes"]
            specs.append(spec)
            table.append({"placeable": flat, "kind": "large" if mega else "small"})
        if key == PRACTICE and not specs:
            raise ValueError("No 104319 health packs in the Practice Range")
        catalog["maps"].setdefault(key, {"lethal_volumes": []})["health_packs"] = specs
        if key in maps:
            maps[key]["health_packs"] = table
            maps[key]["mirrored"] = sorted(seen.union(maps[key].get("mirrored", [])))
    replace_json(environment, catalog)
    replace_json(map_catalog, maps)
