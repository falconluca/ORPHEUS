import json
from pathlib import Path
import sys
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))
from runtime_cast_profiles import DOMINO_BITS, FIELD, import_static_ray_profiles, missing_tracker_profiles


class StaticRayProfileTest(unittest.TestCase):
    def test_tracker_checks_and_imports_its_authored_static_category(self):
        case = json.loads((ROOT / "fixtures/behavior/static-tracker-profile-v1.json").read_text())
        data = case["input"]
        key = data["profile"]
        cast = {"$": "STU_20DB8AB5", "m_C1903771": key}
        track = {"class": "STUStatescriptStateTrackTargets",
                 "fields": {"m_3D667CE3": {"m_C1903771": cast}}}
        bundle = {"graphs": [{"nodes": [track]}]}
        with TemporaryDirectory() as tmp:
            directory = Path(tmp)
            with self.assertRaisesRegex(ValueError, key):
                import_static_ray_profiles(bundle, directory)
            root = ET.Element("STU_8EFC337B")
            for source, expected in [("static_flags", "category_omitted"),
                                     ("category_flags", "explicit_category")]:
                field = "m_category" if source == "category_flags" else "m_CBCB2AB9"
                flags = {name: str(int(name in data[source])) for name in DOMINO_BITS}
                ET.SubElement(root, "STU_933AD0A9", {FIELD: field, **flags})
                ET.ElementTree(root).write(directory / "0000000000AA.097.xml")
                import_static_ray_profiles(bundle, directory)
                self.assertEqual(bundle["static_ray_profiles"][key], case["expected"][expected])
                self.assertFalse(missing_tracker_profiles(bundle))
