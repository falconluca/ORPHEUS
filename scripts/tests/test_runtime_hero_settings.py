import sys
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from runtime_hero_settings import import_hero_settings


class HeroSettingsTest(unittest.TestCase):
    def test_options_are_scoped_to_their_hero_and_shared_by_its_bodies(self):
        rows = """<STUGenericSettings_HeroSettings xmlns:d="https://yretenai.com/dragonml/v1">
        <array d:name="m_heroSpecificSettings"><STUHeroSpecificSettings>
          <ref d:name="m_hero" GUID="000000000079.075"/>
          <array d:name="m_settings">
            <STUHeroSettingBool m_default="1"><ref d:name="m_identifier" GUID="000000008058.01C"/></STUHeroSettingBool>
            <STUHeroSettingBool m_default="0"><ref d:name="m_identifier" GUID="000000002501.01C"/></STUHeroSettingBool>
            <STUHeroSettingFloat m_default="0,75"><ref d:name="m_identifier" GUID="000000002582.01C"/></STUHeroSettingFloat>
          </array></STUHeroSpecificSettings></array></STUGenericSettings_HeroSettings>"""
        bodies = {k: {"hero": f"0x{hero:016X}"} for k, hero in [
            ("owner", 0x02E0000000000079), ("alternate", 0x02E0000000000079),
            ("another", 0x02E0000000000007),
        ]}
        with TemporaryDirectory() as tmp:
            path = Path(tmp) / "settings.xml"
            path.write_text(rows, encoding="utf-8")
            import_hero_settings(bodies, path)
        for body in ("owner", "alternate"):
            self.assertEqual(bodies[body]["boolean_settings"], {"32856": True, "9473": False})
            self.assertEqual(bodies[body]["numeric_settings"], {"9602": 0.75})
        self.assertEqual(bodies["another"]["boolean_settings"], {})
        self.assertEqual(bodies["another"]["numeric_settings"], {})
