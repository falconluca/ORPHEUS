"""Static-map ray masks encoded by 104319's 097 collision profiles."""

from xml.etree import ElementTree as ET


FIELD = "{https://yretenai.com/dragonml/v1}name"
# STUDominoFlags packing used by the retail static shapes and cast requests.
DOMINO_BITS = {
    "m_ED819119": 0, "m_34858FD7": 8, "m_1E5EEC85": 12, "m_breakable": 7,
    "m_E552CFAA": 6, "m_B97596D2": 5, "m_27CD5BF8": 2, "m_61BB5D6E": 9,
    "m_DEF2CFF6": 1, "m_A4F2490B": 3, "m_D7E9C136": 4, "m_13F177D2": 10,
    "m_D60821FE": 11,
}


def missing_tracker_profiles(bundle):
    profiles = bundle.get("static_ray_profiles") or {}
    missing = set()
    for graph in bundle.get("graphs", ()):
        for node in graph.get("nodes", ()):
            if node.get("class") != "STUStatescriptStateTrackTargets":
                continue
            sight = node.get("fields", {}).get("m_3D667CE3") or {}
            cast = sight.get("m_C1903771") or {}
            if cast.get("$") != "STU_20DB8AB5":
                continue
            key = cast.get("m_C1903771")
            mask = profiles.get(key)
            if key and not (type(mask) is int and 0 < mask <= 0xffff):
                missing.add(key)
    return missing


def import_static_ray_profiles(bundle, directory):
    profiles = dict(bundle.get("static_ray_profiles", {}))
    for path in sorted(directory.glob("*.097.xml")):
        root = ET.parse(path).getroot()
        if root.tag != "STU_8EFC337B":
            continue
        blocks = {child.get(FIELD): child for child in root if child.tag == "STU_933AD0A9"}
        # Profiles with no explicit category carry their static flags in the CBC block.
        flags = blocks.get("m_category", blocks.get("m_CBCB2AB9"))
        if flags is None:
            continue
        mask = 0
        for field, bit in DOMINO_BITS.items():
            value = flags.get(field)
            if value not in ("0", "1"):
                raise ValueError(f"Invalid {field} in collision profile {path.name}")
            mask |= int(value) << bit
        if mask:
            index = int(path.name.split(".")[0], 16)
            profiles[f"0x{(0x0690 << 48) | index:016X}"] = mask
    bundle["static_ray_profiles"] = profiles
    if missing := missing_tracker_profiles(bundle):
        raise ValueError(f"Missing static collision categories for trackers: {', '.join(sorted(missing))}")
