"""Import explicitly requested body-animation timings from authored 104319 model sets."""

from copy import deepcopy
import json
import math
from pathlib import Path
import re
from xml.etree import ElementTree as ET

from runtime_rooms import replace_json

ALIASES_FILE = Path(__file__).with_name("runtime_animation_aliases_104319.json")
CATALOG = "greeting_durations_174.json"


def requested_aliases(path=ALIASES_FILE):
    data = json.loads(Path(path).read_text(encoding="utf-8"))
    aliases = data.get("aliases")
    if data.get("target_build") != 104319 or not isinstance(aliases, list) or not aliases:
        raise ValueError("Expected a nonempty 104319 body-animation alias subset")
    if any(not isinstance(alias, str) or not re.fullmatch(r"0x0C80[0-9A-Fa-f]{12}", alias)
           or int(alias, 16) & 0xFFFFFFFF == 0 for alias in aliases):
        raise ValueError("Invalid body-animation alias")
    return tuple(dict.fromkeys(alias.upper().replace("0X", "0x", 1) for alias in aliases))


def body_timing_issue(path, aliases=None):
    aliases = requested_aliases() if aliases is None else aliases
    if not path.is_file():
        return "Missing body-animation timing catalog"
    data = json.loads(path.read_text(encoding="utf-8"))
    missing = [alias for alias in aliases if not any(
        isinstance(table, dict) and isinstance(table.get(alias), dict) and table[alias]
        for table in data.values())]
    return f"Missing requested body-animation aliases: {', '.join(missing)}" if missing else None


def file_guid(text):
    match = re.fullmatch(r"([0-9a-fA-F]{12})\.([0-9a-fA-F]{3})", text)
    if match is None or (kind := int(match[2], 16)) == 0:
        raise ValueError(f"Invalid STU file GUID: {text}")
    # Resource types use the reversed twelve type bits; preserve the full key.
    mangled = int(f"{kind - 1:012b}"[::-1], 2)
    return f"0x{((mangled << 48) | int(match[1], 16)):016X}"


def model_blend_trees(directory):
    sets = {}
    for path in sorted(directory.glob("*.xml")):
        raw = path.read_bytes()
        if b"STUModelComponent" not in raw:
            continue
        root = ET.fromstring(raw)
        for component in root.iter("STUModelComponent"):
            for reference in component:
                if any(key.endswith("}name") and value == "m_animBlendTreeSet"
                       for key, value in reference.attrib.items()):
                    tree = reference.get("GUID")
                    if tree:
                        sets[file_guid(path.name[:-4])] = file_guid(tree)
    return sets


def select_body_timings(existing, sets, durations, aliases):
    # Existing timings are immutable: this is a subset addition, not a global
    # activation of every clip that happens to be available in an animation set.
    result = deepcopy(existing)
    for body, tree in sets.items():
        for alias in aliases:
            categories = durations.get(tree, {}).get(alias)
            if categories is None:
                continue
            if not isinstance(categories, dict) or not categories or any(
                type(seconds) not in (int, float) or not math.isfinite(seconds) or seconds <= 0
                for seconds in categories.values()
            ):
                raise ValueError(f"Invalid authored duration for {tree}/{alias}")
            previous = result.get(body, {}).get(alias)
            if previous is not None and previous != categories:
                raise ValueError(f"Conflicting existing animation timing for {body}/{alias}")
            result.setdefault(body, {})[alias] = deepcopy(categories)
    return result


def write_body_timings(existing_path, durations_path, xml_directory, destination, aliases=None):
    aliases = requested_aliases() if aliases is None else aliases
    existing = json.loads(existing_path.read_text(encoding="utf-8"))
    durations = json.loads(durations_path.read_text(encoding="utf-8"))
    sets = model_blend_trees(xml_directory)
    if not sets:
        raise ValueError("No authored model animation sets were found")
    result = select_body_timings(existing, sets, durations, aliases)
    destination.parent.mkdir(parents=True, exist_ok=True)
    replace_json(destination, result)
    if issue := body_timing_issue(destination, aliases):
        raise ValueError(issue)
    return {"model_sets": len(sets), "aliases": list(aliases),
            "added_entries": sum(len(v) for v in result.values())
                - sum(len(v) for v in existing.values())}
