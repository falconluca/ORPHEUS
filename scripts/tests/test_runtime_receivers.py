"""Synthetic extraction contracts for shared native receiver geometry."""

import sys
from pathlib import Path
from tempfile import TemporaryDirectory
from types import SimpleNamespace, ModuleType
from unittest.mock import patch
import json
import copy
import unittest

sys.path.insert(0,str(Path(__file__).resolve().parents[1]))
from runtime_receivers import (DEFINITION_TABLES, import_raycast_receivers, model_receiver_triangles,
                               receiver_model_refs, model_asset_guid, receiver_metadata_issue)
import runtime_install


class Pose:
    @staticmethod
    def from_local_bones(_hardpoints,_bones,_outer,_sampled):
        matrix = (0.,1.,0.,0., -1.,0.,0.,0., 0.,0.,1.,0., 2.,3.,4.,1.)
        return SimpleNamespace(bone_matrix=lambda bone: matrix if bone == 7 else None)


def props():
    stu = SimpleNamespace(hashes={1:0x537E56E4,2:0x00066F4C,3:0xB3800E70,4:0x82C2BA2C})
    return SimpleNamespace(
        model_reference_bones=lambda _: {},
        ModelPose=Pose,
        _model_shape_descriptors=lambda _: [(stu,0,1,2,7),(stu,0,3,4,7)],
        _shape_geometry=lambda *_: "synthetic geometry",
        shape_triangles=lambda _: [((1.,0.,0.),(0.,1.,0.),(0.,0.,0.),0x1FFF)],
    )


class ReceiverTests(unittest.TestCase):
    def test_receiver_mesh_uses_its_reference_bone_and_excludes_mover_hulls(self):
        self.assertEqual(model_receiver_triangles(b"synthetic",props()),[
            [[2.,4.,4.],[1.,3.,4.],[2.,3.,4.]]
        ])

    def test_discovery_and_policy_are_shared_across_all_definition_tables(self):
        guid = "0x0400000000007001"
        bundle = {table:{guid:{"graphs":[]}} for table in ("bodies","entities","persistent_projectiles")}
        with TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root/"003").mkdir(); (root/"098").mkdir()
            (root/"003/000000007001.003.xml").write_text("""<STUEntityDefinition xmlns:d="https://yretenai.com/dragonml/v1">
                <STUModelComponent><ref d:name="m_model" GUID="000000007002.00C"/></STUModelComponent>
                <STURayCastReceiverComponent><ref d:name="m_raycastReceiver" GUID="000000007003.098"/></STURayCastReceiverComponent>
                </STUEntityDefinition>""",encoding="utf-8")
            (root/"098/000000007003.098.xml").write_text("""<STURayCastReceiver xmlns:d="https://yretenai.com/dragonml/v1">
                <STURayCastReceiverResult d:name="m_DE3392C3" m_flags="7"/>
                <STURayCastReceiverOverride><array><ref GUID="000000000015.097"/></array>
                <STURayCastReceiverResult d:name="m_C258455A" m_flags="1"/>
                </STURayCastReceiverOverride></STURayCastReceiver>""",encoding="utf-8")
            self.assertEqual(receiver_model_refs(bundle,root),{guid:("000000007002.00C","000000007003.098")})
            requests = []
            def read(model):
                requests.append(model)
                return b"synthetic verified model"
            self.assertEqual(import_raycast_receivers(bundle,root,read,props()),{guid})
            self.assertEqual(requests,["000000007002.00C"])
            receiver = bundle["entities"][guid]["raycast_receiver"]
            self.assertEqual(receiver["default_flags"],7)
            self.assertEqual(receiver["overrides"],[{"queries":["000000000015.097"],"m_8EB25F67":None,"m_C258455A":1}])
            for table in DEFINITION_TABLES:
                self.assertEqual(bundle[table][guid]["raycast_receiver"],receiver)
            self.assertIsNone(receiver_metadata_issue(bundle))
            before = copy.deepcopy(bundle)
            bundle["entities"]["0x0400000000007004"] = {}
            self.assertIn("current definition catalog", receiver_metadata_issue(bundle))
            bundle = copy.deepcopy(before)
            bundle["entities"][guid]["raycast_receiver"]["default_flags"] = 0
            self.assertIsNone(receiver_metadata_issue(bundle))
            bundle["entities"][guid]["raycast_receiver"]["triangles"][0][0][0] = float("nan")
            self.assertIn("triangle", receiver_metadata_issue(bundle))


    def test_missing_authored_definitions_do_not_silently_mark_the_catalog_complete(self):
        bundle = {"bodies": {"0x0400000000007001": {}}}
        with TemporaryDirectory() as temporary:
            with self.assertRaisesRegex(ValueError, "Missing native entity XML"):
                receiver_model_refs(bundle, temporary)
        self.assertIn("Missing native", receiver_metadata_issue(bundle))
        self.assertEqual(model_asset_guid("000000007002.00C"), 0x0D00000000007002)
        for invalid in ["000000007002.003", "../000000007002.00C", "7002.00C"]:
            with self.subTest(invalid=invalid), self.assertRaises(ValueError):
                model_asset_guid(invalid)

    def test_installer_exports_verified_model_records_and_retains_zero_default_policy(self):
        guid = "0x0400000000007001"
        bundle = {table: {guid: {}} for table in DEFINITION_TABLES}
        with TemporaryDirectory() as temporary:
            root = Path(temporary)
            xml = root / "xml"
            (xml / "003").mkdir(parents=True)
            (xml / "098").mkdir()
            (xml / "003/000000007001.003.xml").write_text(
                '<STUEntityDefinition xmlns:d="https://yretenai.com/dragonml/v1">'
                '<STUModelComponent><ref d:name="m_model" GUID="000000007002.00C"/></STUModelComponent>'
                '<STURayCastReceiverComponent><ref d:name="m_raycastReceiver" '
                'GUID="000000007003.098"/></STURayCastReceiverComponent>'
                '</STUEntityDefinition>', encoding="utf-8")
            (xml / "098/000000007003.098.xml").write_text(
                '<STURayCastReceiver xmlns:d="https://yretenai.com/dragonml/v1">'
                '<STURayCastReceiverResult d:name="m_DE3392C3" m_flags="0"/>'
                '</STURayCastReceiver>', encoding="utf-8")
            game = ModuleType("ow174.game")
            game.props = props()
            game.__path__ = []
            casc = ModuleType("ow174.game.casc")
            records = {0x0D00000000007002: {"ckey": "synthetic authenticated content"}}
            casc.RecordCatalog = SimpleNamespace(load=lambda _: SimpleNamespace(records=records))
            reads = []
            casc.Storage = lambda _: SimpleNamespace(read_record=lambda record:
                reads.append(record) or b"synthetic verified model")
            package = ModuleType("ow174")
            package.__path__ = []
            package.game = game
            def export(_helper, _game, locales, catalog, flag, selector):
                self.assertEqual(locales, ("enUS", "enUS"))
                self.assertEqual((flag, selector), ("--asset-guids", "0x0D00000000007002"))
                catalog.write_text("{}", encoding="utf-8")
            with patch.dict(sys.modules, {"ow174": package, "ow174.game": game,
                                         "ow174.game.casc": casc}), \
                    patch.object(runtime_install, "sdk_tool", return_value=["synthetic tool"]), \
                    patch.object(runtime_install, "voice_locales", return_value=("enUS", "enUS")), \
                    patch.object(runtime_install, "_export_records", side_effect=export) as exporter:
                count = runtime_install.import_installed_receivers(
                    bundle, xml, root / "install", root / "raw", root / "scratch", root)
                self.assertEqual(count, 1)
                self.assertEqual(reads, list(records.values()))
                self.assertEqual(bundle["entities"][guid]["raycast_receiver"]["default_flags"], 0)
                self.assertIsNone(receiver_metadata_issue(bundle))
                runtime_install.import_installed_receivers(
                    bundle, xml, root / "install", root / "raw", root / "scratch", root)
                exporter.assert_called_once()


if __name__ == "__main__":
    unittest.main()
