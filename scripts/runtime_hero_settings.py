"""Stock per-hero control options used as initial body variables."""

import math
from xml.etree import ElementTree as ET

NAME = "{https://yretenai.com/dragonml/v1}name"


def _field(node, name):
    for child in node:
        if child.get(NAME) == name:
            return child
    raise ValueError(f"Missing {name} in {node.tag}")


def import_hero_settings(bodies, path):
    root = ET.parse(path).getroot()
    if root.tag != "STUGenericSettings_HeroSettings":
        raise ValueError(f"Unexpected hero settings document in {path}")
    by_hero = {}
    for row in _field(root, "m_heroSpecificSettings"):
        hero = _field(row, "m_hero").get("GUID")
        if not hero or not hero.endswith(".075"):
            continue
        booleans, numbers = {}, {}
        for setting in _field(row, "m_settings"):
            if setting.tag not in ("STUHeroSettingBool", "STUHeroSettingFloat"):
                continue
            key = _field(setting, "m_identifier").get("GUID")
            default = setting.get("m_default")
            if not key or not key.endswith(".01C") or default is None:
                raise ValueError(f"Invalid hero option for {hero} in {path}")
            index = str(int(key.split(".")[0], 16))
            if setting.tag == "STUHeroSettingBool":
                if default not in ("0", "1"):
                    raise ValueError(f"Invalid boolean option {key} in {path}")
                booleans[index] = default == "1"
            else:
                value = float(default.replace(",", "."))
                if not math.isfinite(value):
                    raise ValueError(f"Invalid numeric option {key} in {path}")
                numbers[index] = value
        by_hero[int(hero.split(".")[0], 16)] = booleans, numbers
    for body in bodies.values():
        hero = body.get("hero")
        hero_index = int(hero, 16) & 0xFFFFFFFF if hero else None
        body["boolean_settings"], body["numeric_settings"] = by_hero.get(hero_index, ({}, {}))
