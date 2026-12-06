import gzip
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from runtime_receivers import receiver_catalog_sha256
from runtime_validation import (
    GRAPH,
    PRACTICE_MODE,
    REQUIRED_COLLISION,
    REQUIRED_ENRICHED,
    REQUIRED_JUNKENSTEIN,
    validate_pack,
    verify_manifest,
)


class RuntimeValidationTest(unittest.TestCase):
    def test_stock_model_frames_are_required_for_every_positioned_attachment(self):
        from runtime_validation import stock_model_issue
        body = {"model_hardpoints": [{
            "skin": "0x0000000000000000",
            "reference_positions": {"0x0DC0000000000042": [0, 1, 0]},
            "reference_frames": {"0x0DC0000000000042": [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 1, 0, 1]},
            "reference_bones": [[1, [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]]],
        }]}
        bodies = {f"0x0400{index:012X}": json.loads(json.dumps(body)) for index in range(1, 33)}
        self.assertIsNone(stock_model_issue(bodies))
        selected = sorted(bodies)[7]
        del bodies[selected]["model_hardpoints"][0]["reference_frames"]
        self.assertTrue(stock_model_issue(bodies).endswith(selected))
        bodies[selected] = json.loads(json.dumps(body))
        bodies[selected]["model_hardpoints"][0]["reference_positions"]["0x0DC0000000000043"] = [2, 3, 4]
        self.assertTrue(stock_model_issue(bodies).endswith(selected))

    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name) / "runtime"
        (self.root / "data").mkdir(parents=True)
        source = "0x058000000000002A"
        team = {"controller": source, "body": source}
        body = {
            "target_tags": ["0x0D60000000000012"],
            "model_hardpoints": [{
                "skin": "0x0000000000000000",
                "reference_positions": {"0x0DC0000000000042": [0, 1, 0]},
                "reference_frames": {"0x0DC0000000000042": [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 1, 0, 1]},
                "reference_bones": [[1, [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]]],
            }],
        }
        self.graphs = {
            "version": 1,
            "graphs": [{"index": 42}, {"index": 246}, {"index": 3443}],
            "status_graph_dependencies": {"42": []},
            "mode_scripts": {PRACTICE_MODE: {"graph": source, "teams": {"0": team, "1": team}}},
            "mode_variables": {PRACTICE_MODE: {"19": False}},
            "mode_rulesets": [{"mode": PRACTICE_MODE, "rules": [{"id": 30, "value": 12}]}],
            "bodies": {f"0x0400{i:012X}": body for i in range(1, 33)},
            "junkenstein": {"pairs": {"0x02E0000000000175": {"body": "0x04000000000016BE", "controller": "0x04000000000016C0"}}},
            "asset_categories": {"0x0A90000000000001": [{"type": "0x0C88000000000001", "id": "0x0D80000000000001"}]},
            "asset_textures": {"0x0A90000000000001": "0x0C00000000000001"},
        }
        self.graphs["raycast_receiver_metadata"] = {
            "version": 1, "build": 104319,
            "definition_catalog_sha256": receiver_catalog_sha256(self.graphs), "imported": [],
        }
        self.extra = self.root / "extra.bin"
        self.extra.write_bytes(b"fixture")
        for name in REQUIRED_COLLISION:
            p = self.root / name
            p.parent.mkdir(parents=True, exist_ok=True)
            p.write_bytes(b"synthetic collision")
        for name in (*REQUIRED_JUNKENSTEIN, *REQUIRED_ENRICHED):
            p = self.root / name
            p.parent.mkdir(parents=True, exist_ok=True)
            p.write_text("{}", encoding="utf-8")
        (self.root / "data/game_maps_174.json").write_text(json.dumps({
            "0x08000000000006C9": {"health_packs": [], "spawns":[{"team":0,"position":[0,0,0],"yaw":0}]}
        }), encoding="utf-8")
        (self.root / "data/map_environment_174.json").write_text(json.dumps({
            "version": 1, "maps": {"0x0800000000000688": {"spawn_room_visuals": [
                {"placeable": 42, "graph": 246, "hidden": [False, True], "modes": None}
            ], "hero_rooms":[{"team":None,"boxes":[[0,0,0,1,0,1,0,4,3,4]],"modes":None}],
            "lethal_volumes": []}, "0x08000000000006C9":{"lethal_volumes":[],"hero_rooms":[]}}
        }), encoding="utf-8")
        (self.root / "data/player_voice_174.json").write_text(json.dumps({
            "durations": {"0x0B20000000000001": 1.0},
            "heroes": {"0x02E0000000000001": "0x07A0000000000001"},
            "criteria": {"0x0D80000000000001": ["0x0EE0000000000001"]},
            "sets": {"0x07A0000000000001": {"0x0EE0000000000001": ["0x0760000000000001"]}},
            "equipped": {"0x0300000000000001": "0x0EE0000000000001"},
        }), encoding="utf-8")
        (self.root / "data/voice_effects_174.json").write_text(
            '{"0x0250000000000001":"0x0300000000000001"}', encoding="utf-8"
        )
        (self.root / "data/status_scripts_174.json").write_text(json.dumps({
            "version": 1, "on_apply": {"0x04A0000000000001": 42},
        }), encoding="utf-8")
        self.write_graphs(self.graphs)

    def write_graphs(self, graphs):
        graph = self.root / GRAPH
        graph.write_bytes(gzip.compress(json.dumps(graphs).encode()))
        self.entries = {
            path.relative_to(self.root).as_posix(): hashlib.sha256(path.read_bytes()).hexdigest()
            for path in sorted(self.root.rglob("*"))
            if path.is_file() and path.name != "manifest.json"
        }
        self.write_manifest(self.entries)

    def write_manifest(self, entries):
        (self.root / "manifest.json").write_text(json.dumps({
            "schema": "orpheus-runtime-copy-v1", "sha256": entries,
        }), encoding="utf-8")

    def test_checks_digests_and_enriched_practice_graph(self):
        self.assertIsNone(validate_pack(self.root))
        self.extra.write_bytes(b"changed")
        with self.assertRaisesRegex(ValueError, "SHA-256 mismatch for extra.bin"):
            validate_pack(self.root)
        self.extra.unlink()
        with self.assertRaises(ValueError):
            validate_pack(self.root)

    def test_pet_import_copy_refreshes_only_its_own_graph_hash(self):
        from patch_runtime_pets import copy_pack

        dest = self.root.parent / "with-pets"
        new_graph = gzip.compress(b'{"entities":{"synthetic":{}}}', mtime=0)
        copy_pack(self.root, dest, new_graph)
        expected = {**self.entries, GRAPH: hashlib.sha256(new_graph).hexdigest()}
        self.assertEqual(verify_manifest(self.root), self.entries)
        self.assertEqual(verify_manifest(dest), expected)
        self.assertEqual((dest / GRAPH).read_bytes(), new_graph)

    def test_supplement_manifest_is_independent_of_gameplay_metadata(self):
        (self.root / GRAPH).unlink()
        entries = {self.extra.name: self.entries[self.extra.name]}
        self.write_manifest(entries)
        self.assertEqual(verify_manifest(self.root), entries)
        with self.assertRaisesRegex(ValueError, "must include"):
            validate_pack(self.root)
        self.extra.write_bytes(b"changed")
        with self.assertRaisesRegex(ValueError, "SHA-256 mismatch"):
            verify_manifest(self.root)
        self.write_manifest({})
        with self.assertRaisesRegex(ValueError, "nonempty"):
            verify_manifest(self.root)

    def test_finished_pack_requires_checksums_for_all_server_payloads(self):
        (self.root / "local-notes.txt").write_text("operator notes", encoding="utf-8")
        self.assertIsNone(validate_pack(self.root))
        for name in ("data/statescript_names_174.json", "bnet/descriptors.pb", "collision/005B.col"):
            with self.subTest(name=name):
                payload = self.root / name
                payload.parent.mkdir(parents=True, exist_ok=True)
                payload.write_bytes(b"optional test input")
                self.assertEqual(verify_manifest(self.root), self.entries)
                with self.assertRaisesRegex(ValueError, f"unlisted runtime payload: {name}"):
                    validate_pack(self.root)
                self.entries[name] = hashlib.sha256(payload.read_bytes()).hexdigest()
                self.write_manifest(self.entries)
                self.assertIsNone(validate_pack(self.root))

    def test_missing_checksum_and_invalid_graph_metadata(self):
        self.write_manifest({self.extra.name: self.entries[self.extra.name]})
        with self.assertRaisesRegex(ValueError, "must include"):
            validate_pack(self.root)
        for field, value in [
            ("mode_scripts", {}),
            ("mode_scripts", {PRACTICE_MODE: {"graph": "0x058000000000002B", "teams": {}}}),
            ("mode_variables", {PRACTICE_MODE: {}}),
            ("mode_rulesets", [{"mode": PRACTICE_MODE, "rules": []}]),
            ("bodies", {}),
            ("bodies", {**self.graphs["bodies"], "0x0400000000000001": {"target_tags": []}}),
        ]:
            with self.subTest(field=field, value=value):
                self.write_graphs({**self.graphs, field: value})
                with self.assertRaises(ValueError):
                    validate_pack(self.root)

    def test_rejects_path_aliases_and_traversal(self):
        outside = self.root.parent / "outside"
        outside.write_bytes(b"fixture")
        for name in ["../outside", "/outside", "C:/outside", "C:outside", "data/../outside",
                     r"..\outside", r"\\host\share", "./extra.bin", "extra.bin:stream", "NUL"]:
            with self.subTest(name=name):
                self.write_manifest({**self.entries, name: self.entries[self.extra.name]})
                with self.assertRaisesRegex(ValueError, "invalid manifest path"):
                    validate_pack(self.root)

    def test_directory_link_cannot_read_outside_runtime(self):
        outside = self.root.parent / "outside"
        outside.mkdir()
        (outside / "extra.bin").write_bytes(b"fixture")
        link = self.root / "data/linked"
        try:
            link.symlink_to(outside, target_is_directory=True)
        except OSError as error:
            if os.name != "nt":
                self.skipTest(f"symlinks unavailable: {error}")
            subprocess.run(
                ["powershell", "-NoProfile", "-NonInteractive", "-Command",
                 "New-Item -ItemType Junction -Path $env:ORPHEUS_TEST_LINK "
                 "-Target $env:ORPHEUS_TEST_TARGET -ErrorAction Stop | Out-Null"],
                env={**os.environ, "ORPHEUS_TEST_LINK": str(link), "ORPHEUS_TEST_TARGET": str(outside)},
                check=True, capture_output=True,
            )
        self.write_manifest({**self.entries, "data/linked/extra.bin": self.entries[self.extra.name]})
        with self.assertRaisesRegex(ValueError, "inside the runtime"):
            validate_pack(self.root)
        self.write_manifest(self.entries)
        self.assertEqual(verify_manifest(self.root), self.entries)
        with self.assertRaisesRegex(ValueError, "payload directory escapes"):
            validate_pack(self.root)


if __name__ == "__main__":
    unittest.main()
