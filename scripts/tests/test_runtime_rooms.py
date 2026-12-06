import copy
import json
import os
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from runtime_rooms import (PRACTICE, hero_room_issue, merge_fall_heights, merge_hero_rooms,
                           missing_fall_heights, valid_hero_rooms)


class MapFallHeightTest(unittest.TestCase):
    def test_upgrade_existing_pack_and_reject_unsafe_or_incomplete_input(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            env = root / "environment.json"
            catalog = root / "maps.json"
            heights = root / "heights.json"
            env.write_text(json.dumps({"maps": {"a": {"spawn_room_visuals": [7]}}}))
            catalog.write_text(json.dumps({"a": {"spawns": [{"position": [0, -2, 0]}]}, "b": {}}))
            self.assertTrue(missing_fall_heights(env, catalog))
            heights.write_text(json.dumps({"a": -10, "b": 18}))
            merge_fall_heights(env, heights, catalog)
            self.assertFalse(missing_fall_heights(env, catalog))
            upgraded = env.read_bytes()
            self.assertEqual(json.loads(upgraded)["maps"]["a"]["spawn_room_visuals"], [7])
            for invalid in ({"b": 18}, {"a": -2, "b": 18}, {"a": -10, "b": True}):
                with self.subTest(heights=invalid):
                    heights.write_text(json.dumps(invalid))
                    with self.assertRaises(ValueError):
                        merge_fall_heights(env, heights, catalog)
                    self.assertEqual(env.read_bytes(), upgraded)


class HeroRoomImportTest(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        root = Path(temporary.name)
        self.environment = root / "environment.json"
        self.catalog = root / "maps.json"
        self.extracted = root / "rooms.json"
        fixture = Path(__file__).resolve().parents[2] / "fixtures/behavior/hero-change-room-v1.json"
        self.room = json.loads(fixture.read_text(encoding="utf-8"))["room"]
        self.other = "0x0800000000007100"
        self.catalog.write_text(json.dumps({PRACTICE:{}, self.other:{}}), encoding="utf-8")
        self.environment.write_text(json.dumps({"version":1, "maps":{
            PRACTICE:{"lethal_volumes":[], "spawn_room_visuals":[42]}
        }}), encoding="utf-8")

    def publish(self, rooms):
        self.extracted.write_text(json.dumps(rooms), encoding="utf-8")
        merge_hero_rooms(self.environment, self.extracted, self.catalog)

    def test_explicit_survey_includes_empty_maps_and_preserves_linked_source(self):
        source = self.environment.with_name("source.json")
        os.link(self.environment, source)
        original = source.read_bytes()
        dynamic = copy.deepcopy(self.room)
        dynamic["team"] = None
        self.assertIsNotNone(hero_room_issue(self.environment, self.catalog))
        self.publish({PRACTICE:[self.room], self.other:[dynamic]})
        self.assertEqual(source.read_bytes(), original, "never edit a linked input pack in place")
        data = json.loads(self.environment.read_text(encoding="utf-8"))["maps"]
        self.assertEqual(data[PRACTICE]["spawn_room_visuals"], [42])
        self.assertIsNone(data[self.other]["hero_rooms"][0]["team"])
        self.assertIsNone(hero_room_issue(self.environment, self.catalog))
        self.publish({PRACTICE:[self.room], self.other:[]})
        self.assertEqual(json.loads(self.environment.read_text())["maps"][self.other]["hero_rooms"], [])
        self.assertIsNone(hero_room_issue(self.environment, self.catalog))

    def test_rejects_incomplete_survey_without_mutating_previous_pack(self):
        original = self.environment.read_bytes()
        for exported in ({self.other:[]}, {PRACTICE:[self.room]}):
            with self.subTest(exported=exported):
                with self.assertRaises(ValueError):
                    self.publish(exported)
                self.assertEqual(self.environment.read_bytes(), original)

    def test_rejects_malformed_geometry_team_and_mode(self):
        invalid = []
        for key,value in (("team",True),("team",2),("boxes",[]),("modes",["bad"])):
            row = copy.deepcopy(self.room)
            row[key] = value
            invalid.append(row)
        for slot,value in ((0,False),(7,-1),(8,float("nan"))):
            row = copy.deepcopy(self.room)
            row["boxes"][0][slot] = value
            invalid.append(row)
        row = copy.deepcopy(self.room)
        row["boxes"][0][:4] = [0,0,0,0]
        invalid.append(row)
        row = copy.deepcopy(self.room)
        row["unrecognized"] = True
        invalid.append(row)
        original = self.environment.read_bytes()
        for room in invalid:
            with self.subTest(room=room):
                self.assertFalse(valid_hero_rooms([room]))
                with self.assertRaises(ValueError):
                    self.publish({PRACTICE:[room],self.other:[]})
                self.assertEqual(self.environment.read_bytes(), original)
