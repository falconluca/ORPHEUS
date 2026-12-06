"""Synthesize clean-room lobby message templates directly from 104319 schemas and local catalogs."""

import json
from pathlib import Path
import re
import struct

# Protocol CRCs matching rust/src/retail_templates.rs & lobby modules.
ARCADE = "00A8654E"
CONFIG = "1732EBF2"
LOBBY = "1A9879A4"
CUSTOM_GAMES = "21286B49"
RANKED = "2372A2E8"
STORE = "4BAD7A7E"
REPLAYS = "5894D085"
HERO_CATALOG = "70E5A247"
OWL_LIVE = "713D7589"
PROGRESSION = "779A8581"
MODE_RULES = "B9DCA497"
FRIENDS = "F470E2AB"
IN_CONNECT = "F5FF548A"

# Protocol constants used by rust/src/lobby_ranked.rs & lobby_presence.rs.
CARD_BASE = 0x0630_0000_0000_0000
QUICK_PLAY = CARD_BASE | 0xED
ROLE_QUEUE = CARD_BASE | 0x1B3
OPEN_QUEUE = CARD_BASE | 0x1B4
COMPETITIVE_CTF = CARD_BASE | 0x1C3
LUCIO_CUP = CARD_BASE | 0x1AD
TANK = 0x0D80_0000_0000_0850
DAMAGE = 0x0D80_0000_0000_084E
SUPPORT = 0x0D80_0000_0000_0851
PC_PLATFORM = 15_959_616
PC_POOL = 16_025_156
CURRENT_SEASON = 32
SUPPORTED_BUILDS_KEY = 0x0422_7E56
CLIENT_BUILD = 104319

# Presence placeholder IDs rewritten by rust/src/lobby_presence.rs::Presence::records.
RETAIL_ACCOUNT = 0x425A_E13F
RETAIL_APP_ACCOUNT = 0x3A16_9DEF
RETAIL_PRO_ACCOUNT = 0x3A16_9E4C
REDACTED_NAME = "XXXXXXXXXXXXXXX"
PRESENCE_PROGRAM = 16_974
ACCOUNT_HIGH = 0x0100_0000_0000_0000
GAME_ACCOUNT_HIGH = 0x0200_0001_0050_726F

# Valid STU datetime encoding matching rust/src/lobby_clock.rs (year 2022 window, shifted to `now` at login).
# Packed STU datetime: ((year - 2000) << 36) | (month << 32) | (day << 27) | (hour << 22) | (min << 16) | (sec << 10)
def _stu_dt(year: int, month: int, day: int, hour: int = 0, minute: int = 0, second: int = 0) -> int:
    return (
        ((year - 2000) << 36)
        | (month << 32)
        | (day << 27)
        | (hour << 22)
        | (minute << 16)
        | (second << 10)
    )


def _varint(value: int) -> bytes:
    out = bytearray()
    while True:
        chunk = value & 0x7F
        value >>= 7
        if value:
            out.append(chunk | 0x80)
        else:
            out.append(chunk)
            return bytes(out)


def _pb_field_key(group: int, field_id: int, unique_id: int = 0) -> str:
    buf = bytearray()
    for num, val in ((1, PRESENCE_PROGRAM), (2, group), (3, field_id), (4, unique_id)):
        buf.extend(_varint((num << 3) | 0))
        buf.extend(_varint(val))
    return buf.hex()


def _pb_bool_variant(flag: bool) -> str:
    return bytes([0x10, 1 if flag else 0]).hex()


def _pb_int_variant(val: int) -> str:
    return (b"\x18" + _varint(val)).hex()


def _pb_str_variant(text: str) -> str:
    raw = text.encode("utf-8")
    return (b"\x2a" + _varint(len(raw)) + raw).hex()


def _pb_entity_variant(high: int, low: int) -> str:
    inner = b"\x09" + struct.pack("<Q", high) + b"\x11" + struct.pack("<Q", low)
    return (b"\x4a" + _varint(len(inner)) + inner).hex()


def _default_value(field: dict):
    """Build a schema-valid zero/empty JSON value for a JAM schema field."""
    typ = field["type"]
    if field.get("array"):
        return []
    count = field.get("count", 0)
    if count > 1:
        single = _default_value({**field, "count": 0, "array": False})
        return [single for _ in range(count)]
    if typ == 0:
        return False
    if typ in (1, 2, 3, 4, 5, 6, 7, 8, 9):
        return 0
    if typ in (10, 11):
        return 0.0
    if typ in (12, 13):
        return ""
    if typ == 14:
        return _default_struct(field.get("fields", ()))
    if typ == 15:
        return {"$bytes": ""}
    return 0


def _default_struct(fields: list[dict]) -> dict:
    return {f"+0x{f['off']:X}": _default_value(f) for f in fields}


def _schema_msg(schemas: dict, crc: str, msg_id: int) -> dict:
    proto = schemas.get(crc)
    if not proto or str(msg_id) not in proto:
        return {}
    return _default_struct(proto[str(msg_id)])


def _parse_guid(text: str) -> int | None:
    if not isinstance(text, str):
        return None
    s = text.strip()
    if s.startswith(("0x", "0X")):
        try:
            return int(s, 16)
        except ValueError:
            return None
    if "." in s:
        idx, kind = s.split(".", 1)
        try:
            type_bits = int(f"{int(kind, 16) - 1:012b}"[::-1], 2)
            return (type_bits << 48) | int(idx, 16)
        except ValueError:
            return None
    return None


def _iter_unlocks(node):
    if isinstance(node, list):
        for entry in node:
            yield from _iter_unlocks(entry)
    elif isinstance(node, dict):
        if "GUID" in node or "SkinThemeGUID" in node:
            yield node
        else:
            for value in node.values():
                if isinstance(value, (list, dict)):
                    yield from _iter_unlocks(value)


DEFAULT_SPRAY = 0x0250_0000_0000_008D
PRELOAD_SHARED_ASSET = 0x0308_0000_0000_0001
NO_UNLOCK_LEVEL = 65_535
_SKIN_THEME_0A6_RE = re.compile(r"\b([0-9A-Fa-f]{12})\.0A6\b")


def _all_heroes(data_dir: Path) -> list[int]:
    """Return every hero GUID (playable heroes AND NPC/training bots) for 20505 preload."""
    guids: list[int] = []
    eh_path = data_dir / "extracted_heroes.json"
    if eh_path.is_file():
        raw = json.loads(eh_path.read_text(encoding="utf-8-sig"))
        if isinstance(raw, dict):
            for key, item in raw.items():
                raw_guid = item.get("GUID") if isinstance(item, dict) else None
                g = _parse_guid(raw_guid or key)
                if g is not None and (g >> 48) == 0x02E0:
                    guids.append(g)
    if not guids:
        guids.extend(_playable_heroes(data_dir))
    return sorted(set(guids))


def _preload_guids(data_dir: Path, xml_075: Path | None = None) -> tuple[list[int], list[int], list[int]]:
    """Return (heroes 0x02E0, skin_themes 0x0A50, map_headers 0x0790) for 20505 preload."""
    heroes = _all_heroes(data_dir)
    maps: list[int] = []
    skins: list[int] = []
    maps_path = data_dir / "extracted_maps.json"
    if maps_path.is_file():
        raw_maps = json.loads(maps_path.read_text(encoding="utf-8-sig"))
        if isinstance(raw_maps, dict):
            for key in raw_maps:
                g = _parse_guid(key)
                if g is not None and (g >> 48) == 0x0790:
                    maps.append(g)
    items_path = data_dir / "extracted_items.json"
    if items_path.is_file():
        raw_items = json.loads(items_path.read_text(encoding="utf-8-sig"))
        for item in _iter_unlocks(raw_items):
            theme = item.get("SkinThemeGUID")
            if isinstance(theme, str) and theme:
                g = _parse_guid(theme)
                if g is not None and (g >> 48) == 0x0A50:
                    skins.append(g)
    if xml_075 is not None and xml_075.is_dir():
        for path in xml_075.glob("*.075.xml"):
            text = path.read_text(encoding="utf-8", errors="ignore")
            for match in _SKIN_THEME_0A6_RE.finditer(text):
                skins.append(0x0A50_0000_0000_0000 | int(match.group(1), 16))
    return sorted(set(heroes)), sorted(set(skins)), sorted(set(maps))


def _arcade_busy(data_dir: Path) -> list[dict]:
    cards_path = data_dir / "arcade_cards_174.json"
    if not cards_path.is_file():
        return []
    raw = json.loads(cards_path.read_text(encoding="utf-8-sig"))
    rows = []
    for key in sorted(raw):
        idx = int(key, 16) if not key.lower().startswith("0x") else int(key, 16)
        rows.append({"+0x0": CARD_BASE | idx, "+0x8": 0.5})
    return rows


def _ranked_rating_entry(role: int) -> dict:
    return {
        "+0x0": role,
        "+0x8": 0.0,
        "+0x10": PC_PLATFORM,
        "+0x14": PC_POOL,
        "+0x18": 0,
        "+0x1A": 0,
        "+0x1C": 0,
        "+0x1E": 0,
        "+0x20": 0,
        "+0x22": 0,
        "+0x23": 0,
        "+0x28": [],
        "+0x40": False,
    }


def _ranked_card(card_id: int, roles: list[int]) -> dict:
    return {
        "+0x0": [_ranked_rating_entry(r) for r in roles],
        "+0x18": card_id,
        "+0x20": 0.0,
        "+0x28": 0,
        "+0x2C": False,
    }


_SR_TIER_RANGES = (
    (1, 1499),
    (1500, 1999),
    (2000, 2499),
    (2500, 2999),
    (3000, 3499),
    (3500, 3999),
    (4000, 5000),
)

_SEASON32_MAPS = [
    576460752303423579, 576460752303423700, 576460752303423845, 576460752303423876,
    576460752303423956, 576460752303423963, 576460752303424175, 576460752303424195,
    576460752303424695, 576460752303424955, 576460752303425122, 576460752303425133,
    576460752303425165, 576460752303425182, 576460752303425366, 576460752303425374,
    576460752303425506, 576460752303425649, 576460752303426116,
]

_SEASON_SPECS: dict[int, dict] = {
    ROLE_QUEUE: {
        "season": CURRENT_SEASON,
        "parent": 0,
        "children": [OPEN_QUEUE],
        "title": 0x0DE0_0000_0001_477E,
        "subtitle": 0x0DE0_0000_0001_477F,
        "banner": 0x0C00_0000_0000_B32E,
        "tier_rewards": [
            166633186212719201, 166633186212719207, 166633186212719203, 166633186212719206,
            166633186212719202, 166633186212719205, 166633186212719204,
        ],
        "placement_rewards": [166633186212728546, 166633186212728544],
        "top500_rewards": [166633186212728547, 166633186212728545],
        "maps": _SEASON32_MAPS,
        "dates": (1517008453632, 1518887501824, 1525195735040, 1525195735040),
        "top500_min": 25,
        "placements": 5,
    },
    OPEN_QUEUE: {
        "season": 0,
        "parent": ROLE_QUEUE,
        "children": [],
        "title": 0x0DE0_0000_0001_4780,
        "subtitle": 0x0DE0_0000_0001_4781,
        "banner": 0x0C00_0000_0000_B32E,
        "tier_rewards": [
            166633186212713103, 166633186212713108, 166633186212713106, 166633186212713107,
            166633186212713104, 166633186212713109, 166633186212713105,
        ],
        "placement_rewards": [166633186212728546, 166633186212728544],
        "top500_rewards": [166633186212728547, 166633186212728545],
        "maps": _SEASON32_MAPS,
        "dates": (1517008453632, 1518887501824, 1525195735040, 1525195735040),
        "top500_min": 50,
        "placements": 10,
    },
    COMPETITIVE_CTF: {
        "season": 0,
        "parent": 0,
        "children": [],
        "title": 0,
        "subtitle": 0,
        "banner": 0,
        "tier_rewards": [
            166633186212714148, 166633186212714149, 166633186212714150, 166633186212714151,
            166633186212714152, 166633186212714153, 166633186212714154,
        ],
        "placement_rewards": [166633186212728677, 166633186212728678],
        "top500_rewards": [166633186212728676, 166633186212728675],
        "maps": [
            576460752303425334, 576460752303425342, 576460752303425349,
            576460752303425357, 576460752303425441, 576460752303426170, 576460752303426182,
        ],
        "dates": (1519558590464, 1520632332288, 1522645598208, 1522645598208),
        "top500_min": 50,
        "placements": 10,
    },
    LUCIO_CUP: {
        "season": 0,
        "parent": 0,
        "children": [],
        "title": 0,
        "subtitle": 0,
        "banner": 0,
        "tier_rewards": [
            166633186212713061, 166633186212713067, 166633186212713063, 166633186212713066,
            166633186212713062, 166633186212713065, 166633186212713064,
        ],
        "placement_rewards": [166633186212728213, 166633186212728215],
        "top500_rewards": [166633186212728214, 166633186212728212],
        "maps": [576460752303425203, 576460752303426780, 576460752303426795],
        "dates": (1475933634560, 1476873158656, 1479020642304, 1479020642304),
        "top500_min": 50,
        "placements": 10,
    },
}


def _ranked_season_entry(schemas: dict, card_id: int) -> dict:
    # Build from the exact 36300 +0x98 struct schema so every field matches 104319 wire layout.
    hist_schema = next(f["fields"] for f in schemas[RANKED]["36300"] if f["off"] == 0x98)
    entry = _default_struct(hist_schema)
    spec = _SEASON_SPECS[card_id]
    d0, d1, d2, d3 = spec["dates"]
    entry["+0x0"] = [
        {"+0x0": [reward], "+0x18": lo, "+0x1C": hi}
        for reward, (lo, hi) in zip(spec["tier_rewards"], _SR_TIER_RANGES)
    ]
    entry["+0x18"] = card_id
    entry["+0x20"] = {"+0x0": d0}
    entry["+0x28"] = {"+0x0": d1}
    entry["+0x30"] = {"+0x0": d2}
    entry["+0x38"] = {"+0x0": d3}
    entry["+0x40"] = spec["title"]
    entry["+0x48"] = spec["subtitle"]
    entry["+0x50"] = list(spec["placement_rewards"])
    entry["+0x68"] = list(spec["top500_rewards"])
    entry["+0xB8"] = spec["banner"]
    entry["+0xD8"] = list(spec["maps"])
    entry["+0xF0"] = spec["parent"]
    entry["+0xF8"] = list(spec["children"])
    entry["+0x110"] = spec["top500_min"]
    entry["+0x114"] = spec["placements"]
    entry["+0x118"] = spec["season"]
    entry["+0x11C"] = True
    return entry


def _build_ranked_state(schemas: dict) -> dict:
    cards = [
        _ranked_card(ROLE_QUEUE, [TANK, DAMAGE, SUPPORT]),
        _ranked_card(OPEN_QUEUE, [0]),
        _ranked_card(COMPETITIVE_CTF, [0]),
    ]
    history = [
        _ranked_season_entry(schemas, ROLE_QUEUE),
        _ranked_season_entry(schemas, OPEN_QUEUE),
        _ranked_season_entry(schemas, COMPETITIVE_CTF),
        _ranked_season_entry(schemas, LUCIO_CUP),
    ]
    running = [
        {"+0x0": ROLE_QUEUE, "+0x8": 2_592_000.0, "+0xC": True},
        {"+0x0": OPEN_QUEUE, "+0x8": 2_592_000.0, "+0xC": True},
        {"+0x0": COMPETITIVE_CTF, "+0x8": 2_592_000.0, "+0xC": True},
    ]
    return {
        "+0x78": ROLE_QUEUE,
        "+0x80": {"+0x0": cards},
        "+0x98": history,
        "+0xB0": running,
        "+0xC8": [ROLE_QUEUE, OPEN_QUEUE, COMPETITIVE_CTF, LUCIO_CUP],
    }


def _presence_field(group: int, field_id: int, value_hex: str) -> dict:
    return {
        "+0x0": 0,
        "+0x8": {"$bytes": _pb_field_key(group, field_id)},
        "+0x30": {"$bytes": value_hex},
    }


def _build_presence_messages() -> list[list]:
    now_us = 1_700_000_000 * 1_000_000
    account_record = {
        "+0x0": {"+0x0": RETAIL_ACCOUNT, "+0x8": ACCOUNT_HIGH},
        "+0x10": {"+0x0": 0, "+0x8": 0},
        "+0x20": [
            _presence_field(1, 1, _pb_str_variant("ExampleUser")),
            _presence_field(1, 4, _pb_str_variant(f"{REDACTED_NAME}#0001")),
            _presence_field(1, 7, _pb_bool_variant(False)),
            _presence_field(1, 11, _pb_bool_variant(False)),
            _presence_field(1, 12, _pb_bool_variant(False)),
            _presence_field(1, 6, _pb_int_variant(now_us)),
        ],
    }
    app_record = {
        "+0x0": {"+0x0": RETAIL_APP_ACCOUNT, "+0x8": GAME_ACCOUNT_HIGH},
        "+0x10": {"+0x0": 0, "+0x8": 0},
        "+0x20": [
            _presence_field(2, 1, _pb_bool_variant(True)),
            _presence_field(2, 2, _pb_bool_variant(False)),
            _presence_field(2, 3, _pb_int_variant(now_us)),
            _presence_field(2, 5, _pb_entity_variant(ACCOUNT_HIGH, RETAIL_ACCOUNT)),
        ],
    }
    pro_record = {
        "+0x0": {"+0x0": RETAIL_PRO_ACCOUNT, "+0x8": GAME_ACCOUNT_HIGH},
        "+0x10": {"+0x0": 0, "+0x8": 0},
        "+0x20": [
            _presence_field(2, 1, _pb_bool_variant(True)),
            _presence_field(2, 2, _pb_bool_variant(False)),
            _presence_field(2, 3, _pb_int_variant(now_us)),
            _presence_field(2, 5, _pb_entity_variant(ACCOUNT_HIGH, RETAIL_ACCOUNT)),
        ],
    }
    return [
        [FRIENDS, 27113, {"+0x78": [account_record]}],
        [FRIENDS, 27113, {"+0x78": [app_record]}],
        [FRIENDS, 27113, {"+0x78": [pro_record]}],
    ]


def _playable_heroes(data_dir: Path) -> list[int]:
    """Return sorted playable hero GUIDs from game_heroes_174.json or extracted_heroes.json."""
    gh_path = data_dir / "game_heroes_174.json"
    if gh_path.is_file():
        raw = json.loads(gh_path.read_text(encoding="utf-8-sig"))
        if isinstance(raw, dict):
            guids = [_parse_guid(k) for k in raw]
            out = sorted({g for g in guids if g is not None})
            if out:
                return out
    eh_path = data_dir / "extracted_heroes.json"
    if eh_path.is_file():
        raw = json.loads(eh_path.read_text(encoding="utf-8-sig"))
        if isinstance(raw, dict):
            guids = [
                _parse_guid(item.get("GUID") or key)
                for key, item in raw.items()
                if isinstance(item, dict) and item.get("IsHero")
            ]
            out = sorted({g for g in guids if g is not None})
            if out:
                return out
    return []


def _store_price(unlock: dict, source: str) -> int:
    item_type = unlock.get("Type") or ""
    rarity = unlock.get("Rarity") or "Common"
    categories = unlock.get("Categories") or []
    if source == "LevelUnlocks":
        return 0
    if item_type == "WeaponSkin":
        return 3000
    if unlock.get("EsportsTeam") or "OWL" in categories:
        return 100
    if source == "LootBoxesUnlocks":
        if item_type == "Icon":
            return 0
        return {"Common": 25, "Rare": 75, "Epic": 250, "Legendary": 1000}.get(rarity, 0)
    return 0


def _store_entry(guid: int, unlock_level: int, price: int, starter: bool) -> dict:
    return {
        "+0x0": guid,
        "+0x8": 0,
        "+0x10": unlock_level,
        "+0x14": price,
        "+0x16": -1,
        "+0x17": starter,
    }


def _hero_name_by_guid(data_dir: Path) -> dict[int, str]:
    eh_path = data_dir / "extracted_heroes.json"
    if not eh_path.is_file():
        return {}
    raw = json.loads(eh_path.read_text(encoding="utf-8-sig"))
    out: dict[int, str] = {}
    if isinstance(raw, dict):
        for key, item in raw.items():
            if not isinstance(item, dict) or not item.get("Name"):
                continue
            g = _parse_guid(item.get("GUID") or key)
            if g is not None:
                out[g] = item["Name"]
    return out


def _pick_default_unlock(candidates: list[tuple[int, str]]) -> int:
    if not candidates:
        return 0
    for guid, name in candidates:
        lower = name.strip().lower()
        if lower not in ("random", "随机"):
            return guid
    return candidates[0][0]


def _build_hero_catalog(schemas: dict, data_dir: Path) -> dict:
    msg = _schema_msg(schemas, HERO_CATALOG, 24900)
    heroes = _playable_heroes(data_dir)
    hero_names = _hero_name_by_guid(data_dir)
    items_path = data_dir / "extracted_items.json"
    raw_items = json.loads(items_path.read_text(encoding="utf-8-sig")) if items_path.is_file() else {}
    hero_records = []
    store_records = []
    for hero in heroes:
        groups = raw_items.get(hero_names.get(hero, "")) if isinstance(raw_items, dict) else None
        defaults_guids: list[int] = []
        by_type: dict[str, list[tuple[int, str]]] = {}
        store_by_guid: dict[int, dict] = {}
        if isinstance(groups, dict):
            for grp in groups.get("LevelUnlocks") or ():
                if not isinstance(grp, dict):
                    continue
                level = int(grp.get("Level", 0))
                for u in grp.get("Unlocks") or ():
                    if not isinstance(u, dict):
                        continue
                    g = _parse_guid(u.get("GUID", ""))
                    if g is None or (g >> 48) != 0x0250:
                        continue
                    if level == 0:
                        if g not in defaults_guids:
                            defaults_guids.append(g)
                        by_type.setdefault(u.get("Type") or "", []).append((g, u.get("Name") or ""))
                    store_by_guid.setdefault(g, _store_entry(g, level, 0, level == 0))
            for source in ("LootBoxesUnlocks", "OtherUnlocks", "UnknownUnlocks"):
                for entry in groups.get(source) or ():
                    if not isinstance(entry, dict):
                        continue
                    ulist = entry.get("Unlocks") if "Unlocks" in entry else [entry]
                    for u in ulist or ():
                        if not isinstance(u, dict):
                            continue
                        g = _parse_guid(u.get("GUID", ""))
                        if g is None or (g >> 48) != 0x0250:
                            continue
                        store_by_guid.setdefault(
                            g,
                            _store_entry(g, NO_UNLOCK_LEVEL, _store_price(u, source), False),
                        )
        default_skin = _pick_default_unlock(by_type.get("Skin", []))
        default_intro = _pick_default_unlock(by_type.get("HighlightIntro", []))
        default_pose = _pick_default_unlock(by_type.get("VictoryPose", []))
        default_weapon = _pick_default_unlock(by_type.get("WeaponSkin", []))
        default_voice = _pick_default_unlock(by_type.get("VoiceLine", []))
        default_emote = _pick_default_unlock(by_type.get("Emote", []))
        hero_records.append({
            "+0x0": [{"+0x0": g, "+0x8": True} for g in sorted(defaults_guids)],
            "+0x18": [],
            "+0x30": hero,
            "+0x38": default_skin,
            "+0x40": default_intro,
            "+0x48": default_pose,
            "+0x50": default_weapon,
            "+0x58": [DEFAULT_SPRAY] if defaults_guids else [],
            "+0x70": [default_voice] if default_voice else [],
            "+0x88": [default_emote] if default_emote else [],
        })
        store_records.append({"+0x0": list(store_by_guid.values()), "+0x18": hero})
    msg["+0x78"] = 1
    msg["+0x80"] = hero_records
    msg["+0x98"] = store_records
    msg["+0xB0"] = []
    return msg


def _build_progression(schemas: dict, data_dir: Path) -> dict:
    prog = _schema_msg(schemas, PROGRESSION, 24300)
    if "+0x110" in prog:
        prog["+0x110"] = 3000
    if "+0x114" in prog:
        prog["+0x114"] = 6000
    gen_path = data_dir / "extracted_general_unlocks.json"
    if not gen_path.is_file():
        return prog
    raw = json.loads(gen_path.read_text(encoding="utf-8-sig"))
    if not isinstance(raw, dict):
        return prog
    default_account: list[int] = []
    store_by_guid: dict[int, dict] = {}
    for grp in raw.get("AdditionalUnlocks") or ():
        if not isinstance(grp, dict):
            continue
        level = int(grp.get("Level", 0))
        for u in grp.get("Unlocks") or ():
            if not isinstance(u, dict):
                continue
            g = _parse_guid(u.get("GUID", ""))
            if g is None or (g >> 48) != 0x0250:
                continue
            if level == 0 and g not in default_account:
                default_account.append(g)
            store_by_guid.setdefault(g, _store_entry(g, level, 0, level == 0))
    for source in ("LootBoxesUnlocks", "OtherUnlocks"):
        for entry in raw.get(source) or ():
            if not isinstance(entry, dict):
                continue
            ulist = entry.get("Unlocks") if "Unlocks" in entry else [entry]
            for u in ulist or ():
                if not isinstance(u, dict):
                    continue
                g = _parse_guid(u.get("GUID", ""))
                if g is None or (g >> 48) != 0x0250:
                    continue
                store_by_guid.setdefault(
                    g,
                    _store_entry(g, NO_UNLOCK_LEVEL, _store_price(u, source), False),
                )
    if isinstance(prog.get("+0x78"), dict) and "+0x30" in prog["+0x78"]:
        prog["+0x78"]["+0x30"] = [{"+0x0": g, "+0x8": True} for g in sorted(default_account)]
    if isinstance(prog.get("+0xF8"), dict) and "+0x0" in prog["+0xF8"]:
        prog["+0xF8"]["+0x0"] = list(store_by_guid.values())
    return prog


def synthesize_lobby_templates(
    schemas_path: Path,
    data_dir: Path,
    xml_075: Path | None = None,
) -> dict:
    """Synthesize a clean-room format-1 lobby template corpus validated against schemas_174.json."""
    schemas = json.loads(schemas_path.read_text(encoding="utf-8"))
    heroes, skins, maps = _preload_guids(data_dir, xml_075=xml_075)

    arcade_39802 = _schema_msg(schemas, ARCADE, 39802)
    arcade_inner = next(f["fields"] for f in schemas[ARCADE]["39802"] if f["off"] == 0x78)
    comp_card_schema = next(f["fields"] for f in arcade_inner if f["off"] == 0xD0)
    quick_play_card = _default_struct(comp_card_schema)
    quick_play_card["+0x0"] = QUICK_PLAY
    for flag in ("+0xA8", "+0xAB", "+0xAC", "+0xAD", "+0xAE", "+0xAF"):
        if flag in quick_play_card:
            quick_play_card[flag] = True
    arcade_39802["+0x78"]["+0x18"] = quick_play_card

    main_comp_card = _default_struct(comp_card_schema)
    main_comp_card["+0x0"] = ROLE_QUEUE
    main_comp_card["+0x88"] = [OPEN_QUEUE]
    for flag in ("+0xA8", "+0xA9"):
        if flag in main_comp_card:
            main_comp_card[flag] = True
    open_comp_card = _default_struct(comp_card_schema)
    open_comp_card["+0x0"] = OPEN_QUEUE
    open_comp_card["+0x80"] = ROLE_QUEUE
    arcade_39802["+0x78"]["+0xD0"] = [main_comp_card, open_comp_card]

    lobby_20814 = _schema_msg(schemas, LOBBY, 20814)
    if "+0x79" in lobby_20814:
        lobby_20814["+0x79"] = True

    lobby_20813 = _schema_msg(schemas, LOBBY, 20813)
    if "+0x80" in lobby_20813:
        lobby_20813["+0x80"] = 20
    if "+0x88" in lobby_20813:
        lobby_20813["+0x88"] = 0.3
    if "+0x90" in lobby_20813:
        lobby_20813["+0x90"] = 0.2

    prog_24300 = _build_progression(schemas, data_dir)
    hero_24900 = _build_hero_catalog(schemas, data_dir)

    # Emit only required templates and validated non-blob login messages.
    # Omit raw opaque-blob messages (20820 WMP, 27104 ZpmC) because empty blobs crash the client.
    server: list[list] = [
        [IN_CONNECT, 20504, {"+0x78": [], "+0x90": []}],
        [IN_CONNECT, 20505, {"+0x78": heroes, "+0x90": skins, "+0xA8": maps, "+0xC0": [PRELOAD_SHARED_ASSET]}],
        [PROGRESSION, 24300, prog_24300],
        [HERO_CATALOG, 24900, hero_24900],
        [MODE_RULES, 27202, {"+0x78": [], "+0x90": [], "+0xA8": [], "+0xC0": []}],
        [LOBBY, 20814, lobby_20814],
        [LOBBY, 20806, _schema_msg(schemas, LOBBY, 20806)],
        [LOBBY, 20813, lobby_20813],
        [LOBBY, 20821, _schema_msg(schemas, LOBBY, 20821)],
        [ARCADE, 39802, arcade_39802],
        [ARCADE, 39804, {"+0x78": _arcade_busy(data_dir)}],
        [CONFIG, 36600, {"+0x78": [{"+0x0": SUPPORTED_BUILDS_KEY, "+0x8": f"[{CLIENT_BUILD}]"}]}],
        [CONFIG, 36603, _schema_msg(schemas, CONFIG, 36603)],
        [CONFIG, 36602, {"+0x78": 1_700_000_000}],
        [LOBBY, 20805, _schema_msg(schemas, LOBBY, 20805)],
        [RANKED, 36300, _build_ranked_state(schemas)],
        *_build_presence_messages(),
    ]

    return {
        "format": 1,
        "description": "Clean-room synthesized 104319 lobby message templates derived from local schemas and catalogs.",
        "server": server,
    }


def write_lobby_templates(
    schemas_path: Path,
    data_dir: Path,
    output: Path,
    xml_075: Path | None = None,
) -> int:
    corpus = synthesize_lobby_templates(schemas_path, data_dir, xml_075=xml_075)
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(json.dumps(corpus), encoding="utf-8")
    return len(corpus["server"])
