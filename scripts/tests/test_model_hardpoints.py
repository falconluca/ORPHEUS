import copy
import gzip
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


SCRIPT = Path(__file__).resolve().parents[1] / "build_runtime_state_metadata.py"
BODY = "0x04000000000000AB"
OTHER_BODY = "0x04000000000000AC"
STOCK = "0x0000000000000000"
SKIN = "0x0A60000000000010"
POINT = "0x0DC000000000001A"
OTHER_POINT = "0x0DC000000000001B"


class ModelHardpointImportTest(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        root = Path(temp.name)
        self.source = root / "input.gz"
        self.export = root / "positions.json"
        self.output = root / "enriched.gz"
        self.row = {"skin": STOCK, "hardpoints": [POINT, OTHER_POINT]}
        self.bundle = {
            "version": 1,
            "graphs": [{"value": 0.12345678901234567}],
            "bodies": {BODY: {"model_hardpoints": [self.row]}, OTHER_BODY: {}},
        }
        self.position = [1.1234567890123457, -0.015625, 2.75]
        self.stock = {**self.row, "reference_positions": {POINT: self.position}}

    def run_import(self, rows, output=None, build=104319):
        with gzip.open(self.source, "wt", encoding="utf-8") as handle:
            json.dump(self.bundle, handle)
        self.export.write_text(json.dumps({"build": build, "bodies": rows}), encoding="utf-8")
        return subprocess.run(
            [sys.executable, str(SCRIPT), "--graph-bundle", str(self.source),
             "--model-hardpoints", str(self.export), "--output", str(output or self.output)],
            capture_output=True, text=True,
        )

    def test_adds_only_matching_positions_and_writes_reproducible_new_output(self):
        self.row["reference_positions"] = {OTHER_POINT.lower(): [0.5, 0, 0]}
        skin = {**self.stock, "skin": SKIN, "reference_positions": {POINT: [5, 0, 0]}}
        rows = {BODY.lower(): [self.stock, skin]}
        run = self.run_import(rows)
        self.assertEqual(run.returncode, 0, run.stderr)
        expected = copy.deepcopy(self.bundle)
        expected["bodies"][BODY]["model_hardpoints"][0]["reference_positions"][POINT] = self.position
        expected["bodies"][BODY]["model_hardpoints"].append(skin)
        self.assertEqual(json.loads(gzip.decompress(self.output.read_bytes())), expected)
        previous = self.output.read_bytes()
        alternate = self.output.with_name("second.gz")
        self.assertEqual(self.run_import(rows, alternate).returncode, 0)
        self.assertEqual(previous, alternate.read_bytes())
        for occupied in (self.source, self.export, self.output):
            self.assertNotEqual(self.run_import(rows, occupied).returncode, 0)
        self.assertEqual(json.loads(gzip.decompress(self.source.read_bytes())), self.bundle)
        self.assertEqual(self.output.read_bytes(), previous)

    def test_invalid_or_conflicting_evidence_leaves_no_output(self):
        self.row["reference_positions"] = {POINT: self.position}
        for rows, build in [
            ({BODY: [self.stock]}, 104318),
            ({"0x0400000000000099": [self.stock]}, 104319),
            ({BODY: [self.stock], BODY.lower(): [self.stock]}, 104319),
            ({BODY: [self.stock, self.stock]}, 104319),
            ({BODY: [{**self.stock, "hardpoints": [POINT]}]}, 104319),
            ({BODY: [{**self.stock, "reference_positions": {POINT: [0, 0, 0]}}]}, 104319),
            ({BODY: [{**self.stock, "reference_positions": {OTHER_POINT: [True, 0, 0]}}]}, 104319),
            ({BODY: [{**self.stock, "reference_positions": {OTHER_POINT: [float("nan"), 0, 0]}}]}, 104319),
            ({BODY: [{**self.stock, "reference_positions": {"0x0DC000000000002C": [0, 0, 0]}}]}, 104319),
        ]:
            with self.subTest(rows=rows, build=build):
                self.assertNotEqual(self.run_import(rows, build=build).returncode, 0)
                self.assertFalse(self.output.exists())

    def test_preserves_full_selected_frames_and_rejects_invalid_or_conflicting_basis(self):
        frame = [0, 1, 0, 0, 0, 0, 2, 0, -1, 0, 0, 0, *self.position, 1]
        self.stock["reference_frames"] = {POINT: frame}
        result = self.run_import({BODY: [self.stock]})
        self.assertEqual(result.returncode, 0, result.stderr)
        merged = json.loads(gzip.decompress(self.output.read_bytes()))
        self.assertEqual(merged["bodies"][BODY]["model_hardpoints"][0]["reference_frames"], {POINT: frame})
        self.output.unlink()
        for bad in ([0] * 16, frame[:15], [True, *frame[1:]],
                    [float("nan"), *frame[1:]], [*frame[:12], 0, 0, 0, 1]):
            with self.subTest(frame=bad):
                self.stock["reference_frames"] = {POINT: bad}
                self.assertNotEqual(self.run_import({BODY: [self.stock]}).returncode, 0)
                self.assertFalse(self.output.exists())
        self.stock["reference_frames"] = {POINT: frame}
        self.row["reference_positions"] = {POINT: self.position}
        self.row["reference_frames"] = {POINT: [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, *self.position, 1]}
        self.assertNotEqual(self.run_import({BODY: [self.stock]}).returncode, 0)
        self.assertFalse(self.output.exists())

    def test_first_inventory_for_body_without_model_metadata(self):
        result = self.run_import({OTHER_BODY: [self.stock]})
        self.assertEqual(result.returncode, 0, result.stderr)
        merged = json.loads(gzip.decompress(self.output.read_bytes()))
        self.assertEqual(merged["bodies"][OTHER_BODY]["model_hardpoints"], [self.stock])
        self.assertEqual(merged["bodies"][BODY], self.bundle["bodies"][BODY])

    def test_skeletons_merge_into_the_exact_model_and_validate_affine_transforms(self):
        contract = json.loads((SCRIPT.parents[1] / "fixtures/behavior/owner-model-hardpoints-v1.json").read_bytes())
        rows = contract["input"]["model_hardpoints"][0]["reference_bones"]
        bones = [{"id": index, "model_reference_matrix": matrix} for index, matrix in rows]
        self.bundle["bodies"][BODY]["model_hardpoints"].append({"skin": SKIN, "hardpoints": []})
        with gzip.open(self.source, "wt", encoding="utf-8") as handle:
            json.dump(self.bundle, handle)
        document = {"build": 104319, "units": "metres", "pose": "model reference",
                    "matrix_convention": "row vector, row-major; root parent is -1",
                    "bodies": {BODY: {"skin": SKIN, "bones": bones}}}

        def run(doc, output):
            self.export.write_text(json.dumps(doc), encoding="utf-8")
            return subprocess.run([sys.executable, str(SCRIPT), "--graph-bundle", str(self.source),
                                   "--model-skeletons", str(self.export), "--output", str(output)],
                                  capture_output=True, text=True)

        result = run(document, self.output)
        self.assertEqual(result.returncode, 0, result.stderr)
        merged = json.loads(gzip.decompress(self.output.read_bytes()))
        stock, skin = merged["bodies"][BODY]["model_hardpoints"]
        self.assertNotIn("reference_bones", stock)
        self.assertEqual(skin["reference_bones"], rows)
        bad = self.output.with_name("bad.gz")
        for rig in ({"skin": STOCK, "bones": bones * 2},
                    {"skin": SKIN, "bones": [{"id": -1, "model_reference_matrix": rows[0][1]}]},
                    {"skin": SKIN, "bones": [{"id": 2, "model_reference_matrix": [0] * 16}]},
                    {"skin": "0x0A60000000000099", "bones": bones}):
            with self.subTest(rig=rig):
                self.assertNotEqual(run({**document, "bodies": {BODY: rig}}, bad).returncode, 0)
                self.assertFalse(bad.exists())


if __name__ == "__main__":
    unittest.main()
