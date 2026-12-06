"""Asset-independent cases for importing a possessable form into an existing pack."""

import json
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from runtime_possession import possessable_definitions, possession_issue


class PossessableBodyTests(unittest.TestCase):
    def test_possession_flag_selects_a_body_and_requires_its_mover_and_graph_closure(self):
        guid = "0x040000000000AAAA"

        def create(definition, enabled):
            return {"class": "STU_B6E3C77D", "fields": {
                "m_entityDefinition": {"$": "STU_8556841E", "m_entityDef": definition},
                "m_E5312022": {"$": "STUConfigVarBool", "m_value": enabled},
            }}

        bundle = {"graphs": [{"index": 1, "nodes": [
            create(guid.lower(), 1), create(guid, 1), create("0x040000000000BBBB", 0),
        ]}, {"index": 2}, {"index": 3}]}
        self.assertEqual(possessable_definitions(bundle["graphs"]), {guid})
        with tempfile.TemporaryDirectory() as directory:
            movers = Path(directory) / "movers.json"
            self.assertIn(guid, possession_issue(bundle, movers))
            bundle["entities"] = {guid: {"graph_refs": [2], "character_mover": True}}
            self.assertIn("mover", possession_issue(bundle, movers))
            movers.write_text(json.dumps({guid: {"stand_height": 2.0}}), encoding="utf-8")
            bundle["possessable_graph_dependencies"] = {"2": [3], "3": []}
            self.assertIsNone(possession_issue(bundle, movers))
            bundle["graphs"].pop()
            self.assertIn("0003", possession_issue(bundle, movers))


    def test_later_possession_follows_exact_creation_output_not_controller_association(self):
        def dynamic(identifier, shared=0):
            return {"$": "STUConfigVarDynamic", "m_identifier": identifier, "m_60DB8F99": shared}
        def create(guid, output):
            return {"class": "STU_B6E3C77D", "fields": {
                "m_entityDefinition": {"$": "STU_8556841E", "m_entityDef": guid},
                "m_B3019338": output,
                "m_D749D7D8": {"$": "STU_F7262B36", "m_801B298F": {"$": "STU_B5A0CAF0"}},
            }}
        def possess(target):
            return {"class": "STU_CA861E44", "fields": {"m_C98661CF": target}}
        tire = "0x040000000000039C"
        unrelated = "0x040000000000AAAA"
        graphs = [{"index": 0x232, "nodes": [
            create(tire, dynamic(38)), possess(dynamic(38)),
            create(unrelated, dynamic(39)),
            create("0x040000000000BBBB", dynamic(38, 1)),
        ]}, {"index": 0x233, "nodes": [create("0x040000000000CCCC", dynamic(38))]}]
        self.assertEqual(possessable_definitions(graphs), {tire})
        with tempfile.TemporaryDirectory() as directory:
            movers = Path(directory) / "movers.json"
            bundle = {"graphs": graphs}
            self.assertIn(tire, possession_issue(bundle, movers))
            bundle["entities"] = {tire: {"graph_refs": [0x233], "character_mover": True}}
            movers.write_text(json.dumps({tire: {"stand_height": 0.8}}), encoding="utf-8")
            bundle["possessable_graph_dependencies"] = {"563": []}
            self.assertIsNone(possession_issue(bundle, movers))

    def test_unresolved_possession_expression_does_not_select_every_pet(self):
        create = {"class": "STU_B6E3C77D", "fields": {
            "m_entityDefinition": {"$": "STU_8556841E", "m_entityDef": "0x040000000000AAAA"},
            "m_B3019338": {"$": "STUConfigVarDynamic", "m_identifier": 38, "m_60DB8F99": 0},
        }}
        for target in [None, {}, {"$": "STUConfigVarDynamic", "m_identifier": 0},
                       {"$": "STU_919FD47C", "m_expression": {}}]:
            self.assertEqual(possessable_definitions([{"nodes": [create, {
                "class": "STU_CA861E44", "fields": {"m_C98661CF": target},
            }]}]), set())
