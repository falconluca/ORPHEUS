"""Finite body-animation timings stay restricted to the requested asset subset."""

import json
import os
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from runtime_animation_timing import (
    body_timing_issue, file_guid, model_blend_trees, requested_aliases,
    select_body_timings, write_body_timings,
)

FIXTURE = Path(__file__).resolve().parents[2] / "fixtures/behavior/body-animation-alias-subset-v1.json"


class BodyAnimationTimingTests(unittest.TestCase):
    def setUp(self):
        self.fixture = json.loads(FIXTURE.read_text(encoding="utf-8"))

    def test_subset_uses_each_authored_model_and_preserves_unrequested_clips(self):
        f = self.fixture
        result = select_body_timings(f["existing"], f["models"], f["durations"], f["aliases"])
        for index, (body, previous) in enumerate(f["existing"].items()):
            self.assertEqual({alias: result[body][alias] for alias in previous}, previous)
            self.assertEqual(next(iter(result[body][f["aliases"][0]].values())),
                             f["expected_new_durations"][index])
        self.assertNotIn(f["aliases"][0], f["existing"]["0x0400000000000001"])
        self.assertEqual(result, select_body_timings(result, f["models"], f["durations"], f["aliases"]))

    def test_invalid_or_conflicting_durations_are_rejected(self):
        f = self.fixture
        for seconds in [0, -1, float("inf"), True]:
            durations = {"0x0040000000000002": {f["aliases"][0]: {"0xFFFFFFFFFFFFFFFF": seconds}}}
            with self.assertRaises(ValueError):
                select_body_timings({}, f["models"], durations, f["aliases"])
        with self.assertRaises(ValueError):
            select_body_timings({"0x0400000000000001": {f["aliases"][0]: {"0xFFFFFFFFFFFFFFFF": 99}}},
                                f["models"], f["durations"], f["aliases"])

    def test_xml_import_keeps_a_linked_input_immutable(self):
        f = self.fixture
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            xml = root / "003"
            xml.mkdir()
            for index, tree in [(1, 2), (2, 3)]:
                (xml / f"{index:012X}.003.xml").write_text(
                    '<STUEntityDefinition xmlns:t="urn:t" xmlns:h="urn:h"><STUModelComponent>'
                    f'<t:ref h:name="m_animBlendTreeSet" GUID="{tree:012X}.021"/>'
                    '</STUModelComponent></STUEntityDefinition>', encoding="utf-8")
            original = root / "original.json"
            original.write_text(json.dumps(f["existing"]), encoding="utf-8")
            output = root / "result.json"
            os.link(original, output)
            durations = root / "durations.json"
            durations.write_text(json.dumps(f["durations"]), encoding="utf-8")
            self.assertEqual(model_blend_trees(xml), f["models"])
            metadata = write_body_timings(output, durations, xml, output, f["aliases"])
            self.assertEqual(metadata["added_entries"], 2)
            self.assertEqual(json.loads(original.read_text(encoding="utf-8")), f["existing"])
            self.assertIsNone(body_timing_issue(output, f["aliases"]))

    def test_alias_input_is_explicit_and_pinned_to_the_build(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "aliases.json"
            for data in [{"target_build": 104318, "aliases": self.fixture["aliases"]},
                         {"target_build": 104319, "aliases": []},
                         {"target_build": 104319, "aliases": ["0x0400000000000001"]}]:
                path.write_text(json.dumps(data), encoding="utf-8")
                with self.assertRaises(ValueError):
                    requested_aliases(path)
            path.write_text(json.dumps({"target_build": 104319, "aliases": self.fixture["aliases"] * 2}), encoding="utf-8")
            self.assertEqual(requested_aliases(path), tuple(self.fixture["aliases"]))
        self.assertEqual(file_guid("000000001424.003"), "0x0400000000001424")
        self.assertEqual(file_guid("0000000005F5.021"), "0x00400000000005F5")


if __name__ == "__main__":
    unittest.main()
