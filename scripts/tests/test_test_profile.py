"""The test profile is the measured one (GH #1693).

`.cargo/config.toml` sets the profile the gates build the tests with. It was
chosen by a measurement on a 12-vCPU lane: foreign crates at opt-level 2 and
the workspace at opt-level 1 cut the build after a one-line change plus the
full test station from 1864 s to 1018 s (-45 %, test seconds -38 %), at the
price of about nine more minutes for a cold build. Changing these lines is a
new measurement, not an edit: this lock names the lines, the comment above
them names the numbers and that the first run on each lane builds cold.
"""

import pathlib
import tomllib
import unittest

from scripts.tests import store_isolation

REPO = pathlib.Path(__file__).resolve().parent.parent.parent
CONFIG = REPO / ".cargo" / "config.toml"


def setUpModule():
    store_isolation.isolate()


def tearDownModule():
    store_isolation.restore()


class TestProfile(unittest.TestCase):

    def test_the_test_profile_is_the_measured_one(self):
        text = CONFIG.read_text(encoding="utf-8")
        profile = tomllib.loads(text)["profile"]
        for name in ("dev", "test"):
            with self.subTest(profile=name):
                self.assertEqual(profile[name].get("debug"), 0)
                self.assertEqual(profile[name].get("opt-level"), 1)
                self.assertEqual(
                    profile[name].get("package", {}).get("*", {}).get("opt-level"), 2)
        self.assertIn("#1693", text, "the comment names the measurement")
        self.assertIn("builds cold", text, "the comment says the first run per lane builds cold")


if __name__ == "__main__":
    unittest.main()
