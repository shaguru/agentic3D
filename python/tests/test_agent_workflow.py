"""The documented agent workflow is executable and failure-aware."""
from __future__ import annotations

import json
import os
from pathlib import Path
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
import sys
sys.path.insert(0, str(ROOT))
sys.path.insert(0, str(ROOT / "python"))

from examples.agent_workflow import run_workflow  # noqa: E402


class AgentWorkflowTests(unittest.TestCase):
    def test_documented_workflow_saves_renders_replays_and_recovers(self):
        binary = os.environ.get(
            "EZEE_BINARY",
            str(ROOT / "target" / "debug" / ("ezee.exe" if os.name == "nt" else "ezee")),
        )
        with tempfile.TemporaryDirectory() as folder:
            output = Path(folder) / "workflow.ezee"
            summary = run_workflow(binary, output)
            self.assertEqual(summary["frame"], 6.0)
            self.assertRegex(summary["digest"], r"^[0-9a-f]{64}$")
            self.assertGreater(summary["mesh"]["triangles"], 0)
            self.assertEqual(summary["missing_assets"], 1)
            self.assertEqual(summary["failure_recovery"]["stale_revision"], "revision_conflict")
            self.assertIn(summary["failure_recovery"]["render_cancel"], {"cancelled", "completed"})
            self.assertTrue(Path(summary["project"]).is_file())
            self.assertTrue(Path(summary["render"]).is_file())
            self.assertTrue(Path(summary["command_log"]).is_file())
            self.assertTrue(Path(summary["replayed_project"]).is_file())
            # The printed shape is part of the documented, agent-friendly
            # contract: it stays JSON serializable and contains no handles.
            json.dumps(summary, sort_keys=True)


if __name__ == "__main__":
    unittest.main()
