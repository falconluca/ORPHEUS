"""Extract data/resource_keys_174.json from local DataTool 090 (STUResourceKey) XML exports."""

import json
from pathlib import Path
import re
from xml.etree import ElementTree as ET

NS = "{https://yretenai.com/dragonml/v1}"
KEY_BYTES = 16


def _reverse_key_id(hex_id: str) -> str | None:
    text = hex_id.strip()
    if not re.fullmatch(r"[0-9a-fA-F]{16}", text):
        return None
    raw = bytes.fromhex(text)
    if not any(raw):
        return None
    return raw[::-1].hex().upper()


def _parse_key_xml(path: Path) -> tuple[str | None, str] | None:
    raw = path.read_text(encoding="utf-8-sig")
    if "<dragon:null" in raw:
        return None
    try:
        root = ET.fromstring(raw)
    except ET.ParseError as error:
        raise ValueError(f"Malformed resource key XML {path.name}: {error}") from error
    if root.tag != "STUResourceKey":
        return None
    key_id_el = next((c for c in root if c.get(NS + "name") == "m_keyID"), None)
    key_el = next((c for c in root if c.get(NS + "name") == "m_key"), None)
    if key_el is None:
        return None
    try:
        key_bytes = bytes(int((child.text or "").strip()) for child in key_el)
    except ValueError as error:
        raise ValueError(f"Invalid key byte in {path.name}: {error}") from error
    if len(key_bytes) != KEY_BYTES:
        raise ValueError(f"Expected {KEY_BYTES} key bytes in {path.name}, found {len(key_bytes)}")
    name = _reverse_key_id(key_id_el.get("Value", "")) if key_id_el is not None else None
    return name, key_bytes.hex().upper()


def _load_casc_keyring(game_dir: Path | None) -> dict[str, str]:
    """Read local CASC keyring config -> {KEY_HEX_UPPER: REVERSED_NAME_HEX_UPPER}."""
    if game_dir is None or not game_dir.is_dir():
        return {}
    candidates: list[Path] = []
    build_info = game_dir / ".build.info"
    if build_info.is_file():
        lines = build_info.read_text(encoding="utf-8", errors="ignore").splitlines()
        if len(lines) >= 2:
            headers = [h.split("!", 1)[0] for h in lines[0].split("|")]
            if "Keyring" in headers:
                idx = headers.index("Keyring")
                for line in lines[1:]:
                    cols = line.split("|")
                    if idx < len(cols):
                        kr = cols[idx].strip().lower()
                        if re.fullmatch(r"[0-9a-f]{32}", kr):
                            p = game_dir / "data" / "casc" / "config" / kr[:2] / kr[2:4] / kr
                            if p.is_file():
                                candidates.append(p)
    if not candidates:
        cfg_dir = game_dir / "data" / "casc" / "config"
        if cfg_dir.is_dir():
            for p in sorted(cfg_dir.rglob("*")):
                if p.is_file() and p.stat().st_size < 1_000_000:
                    head = p.read_bytes()[:64]
                    if b"key-" in head:
                        candidates.append(p)
    by_key: dict[str, str] = {}
    for path in candidates:
        for line in path.read_text(encoding="utf-8", errors="ignore").splitlines():
            if not line.startswith("key-") or "=" not in line:
                continue
            left, right = line.split("=", 1)
            raw_name = left.strip()[4:]
            val = right.strip().upper()
            if re.fullmatch(r"[0-9a-fA-F]{16}", raw_name) and re.fullmatch(r"[0-9A-F]{32}", val):
                rev_name = _reverse_key_id(raw_name)
                if rev_name is not None:
                    by_key.setdefault(val, rev_name)
    return by_key


def collect_resource_keys(
    xml_dir: Path,
    game_dir: Path | None = None,
) -> dict[str, dict[str, str | None]]:
    """Parse STUResourceKey (.090.xml) records and enrich missing key IDs from local CASC keyring."""
    if not xml_dir.is_dir():
        raise ValueError(f"Missing 090 resource key XML directory: {xml_dir}")
    casc_keys = _load_casc_keyring(game_dir)
    records: list[tuple[int, str | None, str]] = []
    seen_names: set[str] = set()
    for path in sorted(xml_dir.glob("*.090.xml")):
        stem = path.name.split(".", 1)[0]
        if not re.fullmatch(r"[0-9a-fA-F]+", stem):
            continue
        parsed = _parse_key_xml(path)
        if parsed is None:
            continue
        name, key_hex = parsed
        if name is None:
            name = casc_keys.get(key_hex)
        if name is not None:
            seen_names.add(name)
        records.append((int(stem, 16), name, key_hex))
    if not records:
        raise ValueError(f"No valid STUResourceKey records found in {xml_dir}")
    # Append any active CASC keyring entries not represented by a non-null 090 XML record
    # so lobby 20504 delivers every decryption key required by the local CASC archives.
    next_id = max(idx for idx, _, _ in records) + 1
    for key_hex, name in sorted(casc_keys.items(), key=lambda pair: pair[1]):
        if name not in seen_names:
            records.append((next_id, name, key_hex))
            seen_names.add(name)
            next_id += 1
    records.sort(key=lambda item: item[0])
    return {
        f"{index:X}": {"name": name, "key": key_hex, "note": ""}
        for index, name, key_hex in records
    }


def write_resource_keys(xml_dir: Path, output: Path, game_dir: Path | None = None) -> int:
    catalog = collect_resource_keys(xml_dir, game_dir=game_dir)
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(json.dumps(catalog, indent=2) + "\n", encoding="utf-8")
    return len(catalog)
