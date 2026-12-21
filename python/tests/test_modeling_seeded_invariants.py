"""Seeded topology invariants for the extrude/inset/bevel/loop modeling slice."""
from __future__ import annotations

import json
import os
from pathlib import Path
import sys
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))
from tools.modeling_seeded_invariants import DEFAULT_SEEDS, OPERATIONS, run_campaign  # noqa: E402


class SeededModelingInvariantTests(unittest.TestCase):
    def test_seeded_campaign_covers_each_edit_and_replay_boundary(self):
        binary = os.environ.get("EZEE_BINARY", str(ROOT / "target" / "debug" / "ezee.exe"))
        report = run_campaign(binary, DEFAULT_SEEDS)
        self.assertEqual(report["status"], "passed")
        self.assertEqual(report["operations"], list(OPERATIONS))
        self.assertEqual(report["seed_count"], len(DEFAULT_SEEDS))
        self.assertFalse(report["native_os_input_verified"])
        for record in report["records"]:
            self.assertEqual(record["journal_entries"], len(OPERATIONS) * 2)
            self.assertTrue(record["save_reopen_verified"])
            self.assertTrue(record["journal_replay_verified"])
            self.assertRegex(record["digest"], r"^[0-9a-f]{64}$")
            self.assertEqual([item["operation"] for item in record["operations"]], list(OPERATIONS))
            for item in record["operations"]:
                self.assertGreater(item["after"]["faces"], item["before"]["faces"])
                self.assertEqual(item["after"]["boundary_edges"], 0)
                self.assertTrue(item["invalid_draft_atomic"])
        json.dumps(report, sort_keys=True)


if __name__ == "__main__":
    unittest.main()
