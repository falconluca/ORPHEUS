"""Unit tests for zero-private-input runtime generators (synthetic fixtures only)."""

import gzip
import json
from pathlib import Path
import struct
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import runtime_bnet_descriptors
import runtime_lobby_templates
import runtime_pe_schemas
import runtime_resource_keys
import runtime_statescript_codecs


class ZeroPrivateInputGeneratorsTest(unittest.TestCase):
    def test_resource_keys_parses_090_xml_and_reverses_key_id(self):
        with tempfile.TemporaryDirectory() as td:
            d = Path(td)
            (d / "000000000016.090.xml").write_text(
                '<?xml version="1.0" encoding="utf-8"?>'
                '<STUResourceKey xmlns:dragon="https://yretenai.com/dragonml/v1">'
                '<teString dragon:name="m_keyID" Value="98edbfd6d8d92c40" />'
                '<dragon:array dragon:name="m_key">'
                + "".join(f"<Byte>{i}</Byte>" for i in range(16))
                + "</dragon:array></STUResourceKey>",
                encoding="utf-8",
            )
            (d / "0000000000B9.090.xml").write_text(
                '<?xml version="1.0" encoding="utf-8"?>'
                '<STUResourceKey xmlns:dragon="https://yretenai.com/dragonml/v1">'
                '<teString dragon:name="m_keyID" Value="0000000000000000" />'
                '<dragon:array dragon:name="m_key">'
                + "".join(f"<Byte>{255 - i}</Byte>" for i in range(16))
                + "</dragon:array></STUResourceKey>",
                encoding="utf-8",
            )
            (d / "0000000001A3.090.xml").write_text(
                '<?xml version="1.0" encoding="utf-8"?><dragon:null />',
                encoding="utf-8",
            )
            game = d / "game"
            kr_hash = "0123456789abcdef0123456789abcdef"
            (game / "data" / "casc" / "config" / kr_hash[:2] / kr_hash[2:4]).mkdir(parents=True)
            (game / ".build.info").write_text(
                f"Branch!STRING:0|Keyring!HEX:16\nkr|{kr_hash}\n",
                encoding="utf-8",
            )
            b9_hex = bytes(255 - i for i in range(16)).hex()
            extra_hex = bytes(16 + i for i in range(16)).hex()
            (game / "data" / "casc" / "config" / kr_hash[:2] / kr_hash[2:4] / kr_hash).write_text(
                f"key-0102030405060708 = {b9_hex}\nkey-1112131415161718 = {extra_hex}\n",
                encoding="utf-8",
            )
            out = d / "resource_keys_174.json"
            count = runtime_resource_keys.write_resource_keys(d, out, game_dir=game)
            self.assertEqual(count, 3)
            data = json.loads(out.read_text(encoding="utf-8"))
            self.assertEqual(data["16"]["name"], "402CD9D8D6BFED98")
            self.assertEqual(data["16"]["key"], bytes(range(16)).hex().upper())
            self.assertEqual(data["B9"]["name"], "0807060504030201")
            self.assertEqual(data["B9"]["key"], b9_hex.upper())
            self.assertEqual(data["BA"]["name"], "1817161514131211")
            self.assertEqual(data["BA"]["key"], extra_hex.upper())
            self.assertNotIn("1A3", data)

    def test_bnet_descriptors_contains_required_messages(self):
        raw = runtime_bnet_descriptors.build_bnet_descriptor_set()
        self.assertGreater(len(raw), 1000)
        for token in (
            b"bgs.protocol",
            b"Header",
            b"ConnectRequest",
            b"ConnectResponse",
            b"LogonRequest",
            b"LogonResult",
            b"ProcessTaskRequest",
            b"ProcessTaskResponse",
            b"use_bindless_rpc",
        ):
            self.assertIn(token, raw)

    def test_statescript_codecs_covers_graph_states_and_non_trivial_codecs(self):
        with tempfile.TemporaryDirectory() as td:
            gp = Path(td) / "game_graphs_174.json.gz"
            bundle = {
                "version": 1,
                "graphs": [
                    {
                        "index": 1,
                        "nodes": [
                            {"pos": 0, "class": "STUStatescriptStateWeaponVolley", "state": 0},
                            {"pos": 1, "class": "STUStatescriptStateStack", "state": 1},
                            {"pos": 2, "class": "STU_00F3426A", "state": 2},
                            {"pos": 3, "class": "STUStatescriptEntry", "state": None},
                        ],
                    }
                ],
            }
            gp.write_bytes(gzip.compress(json.dumps(bundle).encode("utf-8")))
            table = runtime_statescript_codecs.build_statescript_codecs(graph_bundle=gp)
            self.assertEqual(table["build"], 104319)
            self.assertEqual(table["classes"]["EED6D952"]["codec"], "volley")
            self.assertTrue(table["classes"]["EED6D952"]["stec"])
            self.assertEqual(table["classes"]["594C2D80"]["codec"], "stack")
            self.assertEqual(table["classes"]["00F3426A"]["codec"], "none")
            self.assertEqual(table["classes"]["00F3426A"]["layout"], [])
            names = [row["name"] for row in table["classes"].values()]
            self.assertEqual(len(names), len(set(names)))

    def test_pe_schema_reader_extracts_synthetic_jam_message_info(self):
        base = 0x140000000
        img = bytearray(0x4000)
        # Write 2 JamItem records (u32 field + terminator type 17) at RVA 0x2000
        items_rva = 0x2000
        struct.pack_into("<QIIIiQQQ", img, items_rva, 0, 6, 0x78, 4, 0, 0, 0, 0)
        struct.pack_into("<QIIIiQQQ", img, items_rva + 0x30, 0, 17, 0, 0, 0, 0, 0, 0)
        # Write JamMessageInfo at RVA 0x2200: [name*, proto*, items*, crc, msg_id]
        info_rva = 0x2200
        struct.pack_into("<QQQII", img, info_rva, 0, 0, base + items_rva, 0x11D82194, 1)
        reader = runtime_pe_schemas._PeSchemaReader(base, bytes(img), [(0x1000, 0x3000)])
        extracted = reader.extract({0x11D82194})
        self.assertEqual(
            extracted,
            {"11D82194": {"1": [{"type": 6, "off": 0x78, "size": 4, "count": 0, "array": False}]}},
        )

    def test_pe_schema_reader_extracts_lobby_signing_key_from_rdata(self):
        rva = runtime_pe_schemas.LOBBY_STATE_BLOB_KEY_RVA
        length = runtime_pe_schemas.LOBBY_STATE_BLOB_KEY_LEN
        img = bytearray(rva + length + 0x100)
        expected = bytes((i + 1) & 0xFF for i in range(length))
        img[rva : rva + length] = expected
        self.assertEqual(
            runtime_pe_schemas.extract_lobby_signing_key_from_image(bytes(img), [(rva - 0x100, rva + length + 0x100)]),
            expected,
        )
        with self.assertRaises(ValueError):
            runtime_pe_schemas.extract_lobby_signing_key_from_image(bytes(img), [(0, 0x1000)])

    def test_lobby_templates_synthesizes_required_messages(self):
        with tempfile.TemporaryDirectory() as td:
            d = Path(td)
            card_fields = [
                {"type": 8, "off": 0x0, "size": 8, "count": 0, "array": False},
                {"type": 8, "off": 0x88, "size": 8, "count": -1, "array": True},
            ]
            schemas = {
                "00A8654E": {
                    "39802": [
                        {
                            "type": 14,
                            "off": 0x78,
                            "size": 232,
                            "count": 0,
                            "array": False,
                            "fields": [
                                {"type": 14, "off": 0x0, "size": 184, "count": -1, "array": True, "fields": card_fields},
                                {"type": 14, "off": 0x18, "size": 184, "count": 0, "array": False, "fields": card_fields},
                                {"type": 14, "off": 0xD0, "size": 184, "count": -1, "array": True, "fields": card_fields},
                            ],
                        }
                    ]
                },
                "2372A2E8": {
                    "36300": [
                        {
                            "type": 14,
                            "off": 0x98,
                            "size": 288,
                            "count": -1,
                            "array": True,
                            "fields": [
                                {"type": 8, "off": 0x18, "size": 8, "count": 0, "array": False},
                                {"type": 8, "off": 0xD8, "size": 8, "count": -1, "array": True},
                                {"type": 8, "off": 0xF0, "size": 8, "count": 0, "array": False},
                                {"type": 7, "off": 0x118, "size": 4, "count": 0, "array": False},
                            ],
                        }
                    ]
                },
                "1A9879A4": {
                    "20814": [
                        {"type": 0, "off": 0x78, "size": 1, "count": 0, "array": False},
                        {"type": 0, "off": 0x79, "size": 1, "count": 0, "array": False},
                    ]
                },
            }
            schemas_path = d / "schemas_174.json"
            schemas_path.write_text(json.dumps(schemas), encoding="utf-8")
            (d / "arcade_cards_174.json").write_text(json.dumps({"1": {}}), encoding="utf-8")
            corpus = runtime_lobby_templates.synthesize_lobby_templates(schemas_path, d)
            self.assertEqual(corpus["format"], 1)
            by_id = {(c, m): f for c, m, f in corpus["server"]}
            self.assertIn(("F5FF548A", 20504), by_id)
            self.assertIn(("F5FF548A", 20505), by_id)
            self.assertIn(("779A8581", 24300), by_id)
            self.assertIn(("70E5A247", 24900), by_id)
            self.assertIn(("B9DCA497", 27202), by_id)
            self.assertIn(("1732EBF2", 36600), by_id)
            self.assertIn(("2372A2E8", 36300), by_id)
            self.assertIn(("F470E2AB", 27113), by_id)
            self.assertNotIn(("1A9879A4", 20820), by_id)
            self.assertNotIn(("F470E2AB", 27104), by_id)
            self.assertEqual(by_id[("1A9879A4", 20814)]["+0x79"], True)
            self.assertEqual(
                by_id[("00A8654E", 39802)]["+0x78"]["+0x18"]["+0x0"],
                runtime_lobby_templates.QUICK_PLAY,
            )
            comp_cards = by_id[("00A8654E", 39802)]["+0x78"]["+0xD0"]
            self.assertEqual(len(comp_cards), 2)
            self.assertEqual(comp_cards[0]["+0x0"], runtime_lobby_templates.ROLE_QUEUE)
            self.assertEqual(comp_cards[1]["+0x0"], runtime_lobby_templates.OPEN_QUEUE)
            self.assertEqual(
                by_id[("F5FF548A", 20505)]["+0xC0"],
                [runtime_lobby_templates.PRELOAD_SHARED_ASSET],
            )

    def test_lobby_templates_preloads_bots_and_populates_hero_catalog_and_progression(self):
        with tempfile.TemporaryDirectory() as td:
            d = Path(td)
            card_fields = [
                {"type": 8, "off": 0x0, "size": 8, "count": 0, "array": False},
                {"type": 8, "off": 0x88, "size": 8, "count": -1, "array": True},
            ]
            schemas = {
                "00A8654E": {
                    "39802": [
                        {
                            "type": 14,
                            "off": 0x78,
                            "size": 232,
                            "count": 0,
                            "array": False,
                            "fields": [
                                {"type": 14, "off": 0x0, "size": 184, "count": -1, "array": True, "fields": card_fields},
                                {"type": 14, "off": 0x18, "size": 184, "count": 0, "array": False, "fields": card_fields},
                                {"type": 14, "off": 0xD0, "size": 184, "count": -1, "array": True, "fields": card_fields},
                            ],
                        }
                    ]
                },
                "2372A2E8": {
                    "36300": [
                        {
                            "type": 14,
                            "off": 0x98,
                            "size": 288,
                            "count": -1,
                            "array": True,
                            "fields": [
                                {"type": 8, "off": 0x18, "size": 8, "count": 0, "array": False},
                                {"type": 8, "off": 0xD8, "size": 8, "count": -1, "array": True},
                                {"type": 8, "off": 0xF0, "size": 8, "count": 0, "array": False},
                                {"type": 7, "off": 0x118, "size": 4, "count": 0, "array": False},
                            ],
                        }
                    ]
                },
                "779A8581": {
                    "24300": [
                        {
                            "type": 14,
                            "off": 0x78,
                            "size": 128,
                            "count": 0,
                            "array": False,
                            "fields": [
                                {"type": 14, "off": 0x30, "size": 16, "count": -1, "array": True, "fields": []},
                            ],
                        },
                        {
                            "type": 14,
                            "off": 0xF8,
                            "size": 24,
                            "count": 0,
                            "array": False,
                            "fields": [
                                {"type": 14, "off": 0x0, "size": 24, "count": -1, "array": True, "fields": []},
                            ],
                        },
                        {"type": 7, "off": 0x110, "size": 4, "count": 0, "array": False},
                        {"type": 7, "off": 0x114, "size": 4, "count": 0, "array": False},
                    ]
                },
            }
            schemas_path = d / "schemas_174.json"
            schemas_path.write_text(json.dumps(schemas), encoding="utf-8")
            (d / "extracted_heroes.json").write_text(
                json.dumps(
                    {
                        "000000000002.075": {"GUID": "000000000002.075", "Name": "Reaper", "IsHero": True},
                        "00000000016B.075": {"GUID": "00000000016B.075", "Name": "Training Bot", "IsHero": False},
                    }
                ),
                encoding="utf-8",
            )
            (d / "extracted_items.json").write_text(
                json.dumps(
                    {
                        "Reaper": {
                            "LevelUnlocks": [
                                {
                                    "Level": 0,
                                    "Unlocks": [
                                        {"GUID": "0000000003F6.0A5", "Name": "Classic", "Type": "Skin", "SkinThemeGUID": "000000000010.0A6"},
                                        {"GUID": "00000000021B.0A5", "Name": "Heroic", "Type": "HighlightIntro"},
                                        {"GUID": "00000000022E.0A5", "Name": "Random", "Type": "HighlightIntro"},
                                        {"GUID": "000000000884.0A5", "Name": "Heroic", "Type": "VictoryPose"},
                                        {"GUID": "0000000003B4.0A5", "Name": "Classic", "Type": "WeaponSkin"},
                                        {"GUID": "0000000008D4.0A5", "Name": "Hi", "Type": "VoiceLine"},
                                        {"GUID": "000000000901.0A5", "Name": "Heroic", "Type": "Emote"},
                                    ],
                                }
                            ],
                            "LootBoxesUnlocks": [
                                {
                                    "Unlocks": [
                                        {"GUID": "000000000400.0A5", "Name": "Nevermore", "Type": "Skin", "Rarity": "Legendary", "SkinThemeGUID": "000000000020.0A6"}
                                    ]
                                }
                            ],
                        }
                    }
                ),
                encoding="utf-8",
            )
            (d / "extracted_general_unlocks.json").write_text(
                json.dumps(
                    {
                        "AdditionalUnlocks": [
                            {"Level": 0, "Unlocks": [{"GUID": "00000000008D.0A5", "Name": "Logo", "Type": "Spray"}]},
                            {"Level": 11, "Unlocks": [{"GUID": "000000000918.0A5", "Name": "Border 11", "Type": "PortraitFrame"}]},
                        ]
                    }
                ),
                encoding="utf-8",
            )
            xml_075 = d / "075"
            xml_075.mkdir()
            (xml_075 / "00000000016B.075.xml").write_text("<STUHero Skin='000000000099.0A6' />", encoding="utf-8")

            corpus = runtime_lobby_templates.synthesize_lobby_templates(schemas_path, d, xml_075=xml_075)
            by_id = {(c, m): f for c, m, f in corpus["server"]}
            preload = by_id[("F5FF548A", 20505)]
            self.assertEqual(preload["+0x78"], [0x02E0000000000002, 0x02E000000000016B])
            self.assertIn(0x0A50000000000099, preload["+0x90"])
            hero_rec = by_id[("70E5A247", 24900)]["+0x80"][0]
            self.assertEqual(hero_rec["+0x38"], 0x02500000000003F6)
            self.assertEqual(hero_rec["+0x40"], 0x025000000000021B)
            self.assertEqual(hero_rec["+0x58"], [runtime_lobby_templates.DEFAULT_SPRAY])
            store_by_guid = {e["+0x0"]: e for e in by_id[("70E5A247", 24900)]["+0x98"][0]["+0x0"]}
            self.assertTrue(store_by_guid[0x02500000000003F6]["+0x17"])
            self.assertEqual(store_by_guid[0x0250000000000400]["+0x14"], 1000)
            prog = by_id[("779A8581", 24300)]
            self.assertEqual(prog["+0x78"]["+0x30"], [{"+0x0": 0x025000000000008D, "+0x8": True}])
            acct_store = {e["+0x0"]: e for e in prog["+0xF8"]["+0x0"]}
            self.assertEqual(acct_store[0x0250000000000918]["+0x10"], 11)


if __name__ == "__main__":
    unittest.main()
