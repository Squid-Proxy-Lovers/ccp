"""File checks shared by the workspace bridge and the Windows client job."""

import json
import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from ccp_mcp_server.workspace_config import _read_config, load_config


class WorkspaceConfigFileTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.path = Path(directory.name) / "workspace.json"
        self.write("office")

    def write(self, alias):
        self.path.write_text(json.dumps({"format": 1, "profiles": {alias: str(self.path.parent)}}))
        self.path.chmod(0o600)

    def test_valid_config_survives_in_place_edit(self):
        binary = Path(sys.executable)
        self.assertEqual(load_config(self.path, binary).profiles, {"office": self.path.parent})
        self.write("remote")
        self.assertEqual(load_config(self.path, binary).profiles, {"remote": self.path.parent})

    def test_windows_path_and_descriptor_can_have_different_change_times(self):
        # Windows can report creation time for the path and change time for
        # the handle. The handle must still be stable throughout the read.
        info = self.path.lstat()
        times = {"st_mtime_ns": info.st_mtime_ns, "st_ctime_ns": info.st_ctime_ns + 1}
        opened = os.stat_result(tuple(info), times)
        expected = self.path.read_bytes()
        with patch.object(os, "name", "nt"), patch.object(os, "fstat", return_value=opened):
            self.assertEqual(_read_config(self.path), expected)
        changed = os.stat_result(tuple(info), {**times, "st_ctime_ns": info.st_ctime_ns + 2})
        with (
            patch.object(os, "name", "nt"),
            patch.object(os, "fstat", side_effect=[opened, changed]),
            self.assertRaisesRegex(ValueError, "changed while reading"),
        ):
            _read_config(self.path)
