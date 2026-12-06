import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import Mock

from runtime_pets import pet_definitions, pet_issue, import_pet_entities


class CreatedEntityClosureTests(unittest.TestCase):
    def test_every_authored_creation_class_imports_literal_body_without_replacing_existing(self):
        fixture = json.loads((Path(__file__).resolve().parents[2] /
            "fixtures/behavior/authored-created-entity-closure-v1.json").read_text())
        for placement in fixture["input"]["placements"]:
            definitions = fixture["input"]["definitions"]
            nodes = [{"class": kind, "pos": placement + index, "fields": {
                "m_entityDefinition": {"$": "STU_8556841E", "m_entityDef": guid}}}
                for index, (kind, guid) in enumerate(zip(fixture["input"]["classes"], definitions))]
            nodes.append({"class": "STU_B6E3C77D", "pos": placement + 4, "fields": {
                "m_entityDefinition": {"$": "STUConfigVarDynamic", "m_identifier": 101}}})
            bundle = {"graphs": [{"index": 42001, "nodes": nodes}], "missing": [],
                "entities": {definitions[0]: {"graphs": [], "name": "preserve-existing"}}}
            self.assertEqual(pet_definitions(bundle["graphs"]), set(definitions))
            self.assertIsNotNone(pet_issue(bundle))
            extractor = Mock()
            extractor.body_record.side_effect = lambda *args, **kwargs: (
                {"graphs": [], "name": args[3], "pet_component_absent": False}, set())
            extractor.target_tags.return_value = []
            with TemporaryDirectory() as directory:
                root = Path(directory)
                (root / "003").mkdir()
                (root / "01B").mkdir()
                for guid in definitions[1:]:
                    (root / "003" / f"{int(guid,16) & 0xffffffffffff:012X}.003.xml").write_text("<fixture/>")
                self.assertEqual(import_pet_entities(bundle, root, None, extractor), set())
            self.assertIsNone(pet_issue(bundle))
            self.assertEqual(set(bundle["entities"]), set(definitions))
            self.assertEqual(bundle["entities"][definitions[0]]["name"], "preserve-existing")
            self.assertEqual(extractor.body_record.call_count, 2)


if __name__ == "__main__":
    unittest.main()
