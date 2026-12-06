import json
from pathlib import Path
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))
from runtime_health_packs import health_pack_issue, merge_health_packs


class HealthPackImportTest(unittest.TestCase):
    def test_stale_positions_and_sizes_are_replaced_by_the_same_mirrored_placements(self):
        case = json.loads((ROOT / "fixtures/behavior/map-health-pack-lifecycle-v1.json").read_text())
        map_key = "0x0800000000000001"
        with tempfile.TemporaryDirectory() as folder:
            env, maps, raw = [Path(folder) / name for name in ("env.json", "maps.json", "packs.json")]
            env.write_text(json.dumps({"maps": {map_key: {"fall_height": -40, "health_packs": [
                {"position": [0, 0, 0], "mega": True}
            ]}}}))
            maps.write_text(json.dumps({map_key: {"name": "Fixture", "mirrored": [59]}}))
            rows = [{"modes": None, "client_id": 0} | p for p in case["placements"]]
            raw.write_text(json.dumps({map_key: rows}))
            self.assertTrue(health_pack_issue(env, maps))
            merge_health_packs(env, maps, raw)
            self.assertIsNone(health_pack_issue(env, maps))
            self.assertEqual(json.loads(env.read_text())["maps"][map_key], {
                "health_packs": case["placements"], "fall_height": -40,
            })
            data = json.loads(maps.read_text())
            self.assertEqual(data[map_key]["mirrored"], [50, 59, 72])
            self.assertEqual(data[map_key]["health_packs"], [
                {"placeable": 50, "kind": "small"}, {"placeable": 72, "kind": "large"},
            ])
            data[map_key]["health_packs"][1]["kind"] = "small"
            maps.write_text(json.dumps(data))
            self.assertTrue(health_pack_issue(env, maps))
