import plistlib
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import install


class AppRenameTest(unittest.TestCase):
    def test_fresh_install(self):
        with tempfile.TemporaryDirectory() as directory:
            apps = Path(directory)
            app = apps / install.APP_NAME

            def build_or_open(command, check):
                if command[0] == "open":
                    self.assertEqual(command[1], app)
                    self.assertTrue(app.is_dir())
                else:
                    command[1].mkdir()

            with patch.object(install, "APPLICATIONS", apps), patch.object(
                install, "wait_running"
            ) as wait, patch.object(install.subprocess, "run", side_effect=build_or_open):
                install.install()
            wait.assert_called_once_with(app, True)
            self.assertEqual(list(apps.iterdir()), [app])

    def test_failed_launch_restores_both_previous_bundles(self):
        with tempfile.TemporaryDirectory() as directory:
            apps = Path(directory)
            names = (install.APP_NAME, install.LEGACY_NAME)
            for name in names:
                plist = apps / name / install.PLIST
                plist.parent.mkdir(parents=True)
                plist.write_bytes(plistlib.dumps({"CFBundleIdentifier": install.BUNDLE_ID}))

            def launch(command, check):
                if command[0] == "open":
                    raise RuntimeError("launch failed")
                command[1].mkdir()

            with patch.object(install, "APPLICATIONS", apps), patch.object(
                install, "running", return_value=[]
            ), patch.object(install.subprocess, "run", side_effect=launch):
                with self.assertRaisesRegex(RuntimeError, "launch failed"):
                    install.install()

            for name in names:
                self.assertTrue((apps / name / install.PLIST).is_file())


if __name__ == "__main__":
    unittest.main()
