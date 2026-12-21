"""Contract tests for the shared cube/handle/chair acceptance fixtures."""
from __future__ import annotations

import json
import hashlib
import os
from pathlib import Path
import struct
import sys
import tempfile
import unittest
import zlib

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))
from examples.modeling_workflows import load_fixtures, load_regression
from tools.verify_modeling_workflows import (
    compare_png, read_png, verify, verify_native_report, verify_reverse_native_report,
)

FIXTURES = ROOT / "examples" / "modeling-fixtures"
BINARY = os.environ.get("EZEE_BINARY", str(ROOT / "target/debug" /
                       ("ezee.exe" if os.name == "nt" else "ezee")))


class ModelingWorkflowContractTests(unittest.TestCase):
    def test_real_cli_python_mcp_journal_reopen_and_cpu_pixels_match(self):
        with tempfile.TemporaryDirectory() as folder:
            report = verify(BINARY, Path(folder), fixtures=FIXTURES)
            self.assertEqual(report["status"], "passed", report["errors"])
            self.assertEqual(report["fixture_count"], 3)
            self.assertEqual(report["pixel_comparisons"], 16)
            self.assertGreater(report["compared_pixels"], 0)
            self.assertEqual(report["differing_pixels"], 0)
            self.assertEqual(report["native_os_input_gate"], "open")
            self.assertEqual(len(report["regressions"]), 1)
            self.assertEqual(report["regressions"][0]["status"], "passed")
            regression = report["regressions"][0]
            if regression["status"] == "expected-failure":
                self.assertEqual(regression["failure"]["code"], "invalid_mesh")
                self.assertIn("face 118 must be convex without collinear corners",
                              regression["failure"]["message"])
                self.assertEqual(regression["cli"]["failure"]["code"], "invalid_mesh")
                self.assertEqual(regression["mcp"]["failure"]["code"], "invalid_mesh")
                self.assertTrue(regression["expected_failure_gate"])
            else:
                self.assertFalse(regression["expected_failure_gate"])
                self.assertEqual(regression["replay"]["matches"], True)
                self.assertEqual(regression["reopen"]["matches"], True)
            for fixture in report["fixtures"]:
                self.assertEqual(fixture["python"]["final"]["digest"], fixture["cli"]["final"]["digest"])
                self.assertEqual(fixture["python"]["final"]["digest"], fixture["mcp"]["final"]["digest"])
                self.assertEqual(len(fixture["python"]["checkpoints"]), len(fixture["cli"]["checkpoints"]))
                self.assertTrue(fixture["python"]["journal_replay_verified"])
                self.assertTrue(fixture["python"]["save_reopen_verified"])
                self.assertEqual(fixture["python"]["journal_entries"], fixture["python"]["command_count"])

    def test_reverse_order_fixture_remains_exact_five_commands_and_has_a_frozen_pass(self):
        fixture = load_regression()
        self.assertEqual(fixture["expected_status"], "passed")
        self.assertEqual([command["command"] for command in fixture["command_array"]], [
            "scene.create_cube", "mesh.transform_components", "mesh.inset", "mesh.extrude",
            "mesh.bevel_edges"])
        command_bytes = Path(fixture["commands_path"]).read_bytes().replace(b"\r\n", b"\n")
        self.assertEqual(hashlib.sha256(command_bytes).hexdigest(),
                         "0fa357fd633a046fddfe9749cd2a9ecca0c4dedd56b37ca9e5806791f712747c")
        self.assertEqual(fixture["checkpoints"][-1]["after_command"], 5)
        self.assertEqual(fixture["expected_digest"], fixture["checkpoints"][-1]["expected"]["digest"])
        self.assertEqual(fixture["expected_final"]["source_stats"],
                         {"vertices": 72, "edges": 124, "faces": 54, "triangles": 140, "boundary_edges": 0})

    def test_native_reverse_order_report_checks_independent_digests_and_invalid_drafts(self):
        fixture = load_regression()
        digest = fixture["expected_final"]["digest"]
        source = fixture["checkpoints"][3]["expected"]["digest"]
        regression = {"status": "passed", "python": {"final": {"digest": digest},
                       "checkpoints": [{"after_command": 4, "digest": source}]}}
        case = {"fixture_id": fixture["id"], "source_digest": source,
                "direct_digest": digest, "preview_digest": digest, "digest": digest,
                "selected_outer_edges": 12, "cancel_verified": True,
                "failed_save_preserves_preview": True, "invalid_drafts_verified": True,
                "apply_verified": True, "undo_redo_verified": True, "save_reopen_verified": True,
                "invalid_drafts": [{"case": name, "content_and_history_preserved": True,
                                    "file_written": False} for name in
                                   ("zero_width", "zero_segments", "out_of_range_profile")]}
        cases = [{**case, "profile": profile} for profile in ("EZEE", "3ds Max", "Blender", "Maya")]
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "capture.bevel-after-recess.json"
            content = {"schema_version": 1, "fixture_id": fixture["id"], "canonical_digest": digest,
                       "input_coverage": {"egui_key_events": True, "native_os_input": False},
                       "cases": cases}
            path.write_text(json.dumps(content), encoding="utf-8")
            result = verify_reverse_native_report(path, regression)
            self.assertEqual(result["status"], "passed")
            self.assertEqual(result["case_count"], 4)
            self.assertFalse(result["native_os_input_verified"])
            content["cases"][0]["preview_digest"] = "incorrect"
            path.write_text(json.dumps(content), encoding="utf-8")
            result = verify_reverse_native_report(path, regression)
            self.assertEqual(result["status"], "failed")
            self.assertTrue(any("preview_digest" in error for error in result["errors"]))

    def test_metadata_has_the_three_named_exercises_and_frozen_checkpoints(self):
        fixtures = load_fixtures(FIXTURES)
        self.assertEqual([fixture["id"] for fixture in fixtures],
                         ["beveled-prop", "handle", "chair"])
        for fixture in fixtures:
            self.assertIn(fixture["starting_primitive"],
                          {"scene.create_cube", "scene.create_cylinder", "scene.create_plane"})
            self.assertTrue(fixture["description"])
            self.assertTrue(fixture["known_limitations"] is not None)
            self.assertTrue(fixture["human_steps"])
            commands = fixture["command_array"]
            self.assertGreaterEqual(len(commands), 2)
            checkpoints = fixture["checkpoints"]
            self.assertTrue(checkpoints)
            self.assertEqual(checkpoints, sorted(checkpoints, key=lambda point: point["after_command"]))
            self.assertEqual(fixture["expected_digest"], checkpoints[-1]["expected"]["digest"])
            self.assertEqual(fixture["digest"], fixture["expected_digest"])
            for point in checkpoints:
                self.assertIn("expected", point)
                expected = point["expected"]
                self.assertIn("digest", expected)
                self.assertEqual(set(expected["source_stats"]),
                                 {"vertices", "edges", "faces", "triangles", "boundary_edges"})
                self.assertEqual(set(expected["evaluated_stats"]),
                                 {"vertices", "edges", "faces", "triangles", "boundary_edges"})

    def test_command_arrays_are_plain_json_and_checkpoint_indices_are_prefixes(self):
        for fixture in load_fixtures(FIXTURES):
            self.assertEqual(Path(fixture["commands_path"]).suffix, ".json")
            for command in fixture["command_array"]:
                self.assertEqual(set(command), {"command", "args"} if "args" in command else {"command"})
                self.assertRegex(command["command"], r"^[a-z][a-z0-9_.-]+$")
            previous = 0
            for point in fixture["checkpoints"]:
                self.assertGreater(point["after_command"], previous)
                self.assertLessEqual(point["after_command"], len(fixture["command_array"]))
                self.assertEqual(point.get("object_id", 1), 1)
                previous = point["after_command"]

    def test_native_report_parser_requires_all_profiles_and_preserves_input_claims(self):
        expected = {fixture["id"]: fixture["checkpoints"][-1]["expected"]["digest"]
                    for fixture in load_fixtures(FIXTURES)}
        cases = []
        for fixture_id, digest in expected.items():
            for profile in ("3ds Max", "Blender", "Maya"):
                cases.append({"fixture_id": fixture_id, "profile": profile,
                              "digest": digest, "expected_digest": digest,
                              "cancel_verified": True, "apply_verified": True,
                              "undo_redo_verified": True, "save_reopen_verified": True})
        with tempfile.TemporaryDirectory() as folder:
            report_path = Path(folder) / "capture.workflows.json"
            report_path.write_text(json.dumps({
                "schema_version": 1,
                "input_coverage": {"egui_key_events": True, "native_os_input": False},
                "cases": cases,
            }), encoding="utf-8")
            report = verify_native_report(report_path, expected)
            cases[0]["digest"] = "incorrect"
            cases.pop()
            report_path.write_text(json.dumps({"schema_version": 1,
                "input_coverage": {"native_os_input": False}, "cases": cases}), encoding="utf-8")
            failed = verify_native_report(report_path, expected)
        self.assertEqual(report["status"], "passed")
        self.assertFalse(report["native_os_input_verified"])
        self.assertEqual(report["case_count"], 9)
        self.assertEqual(failed["status"], "failed")
        self.assertFalse(failed["required_profiles_complete"])
        self.assertTrue(any("digest mismatch" in message for message in failed["errors"]))

    def test_pixel_comparison_checks_alpha_and_all_png_filter_modes(self):
        def png(path, pixels, filter_type):
            width, height, channels = 2, 2, 4
            stride = width * channels
            rows = bytearray()
            for y in range(height):
                rows.append(filter_type)
                for x in range(stride):
                    value = pixels[y * stride + x]
                    left = pixels[y * stride + x - channels] if x >= channels else 0
                    up = pixels[(y - 1) * stride + x] if y else 0
                    corner = pixels[(y - 1) * stride + x - channels] if y and x >= channels else 0
                    if filter_type == 0: prediction = 0
                    elif filter_type == 1: prediction = left
                    elif filter_type == 2: prediction = up
                    elif filter_type == 3: prediction = (left + up) // 2
                    else:
                        p = left + up - corner
                        prediction = min((left, up, corner), key=lambda candidate: abs(p - candidate))
                    rows.append((value - prediction) & 255)
            def chunk(kind, data):
                return (struct.pack(">I", len(data)) + kind + data +
                        struct.pack(">I", zlib.crc32(kind + data) & 0xffffffff))
            path.write_bytes(b"\x89PNG\r\n\x1a\n" +
                             chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)) +
                             chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b""))
        pixels = bytes([255, 3, 72, 255, 37, 200, 31, 255, 0, 20, 73, 128, 254, 126, 91, 0])
        with tempfile.TemporaryDirectory() as folder:
            reference = Path(folder) / "reference.png"
            png(reference, pixels, 0)
            for mode in range(5):
                candidate = Path(folder) / f"filter-{mode}.png"
                png(candidate, pixels, mode)
                self.assertEqual(read_png(candidate), (2, 2, pixels))
                self.assertEqual(compare_png(reference, candidate)["differing_pixels"], 0)
            alpha = bytearray(pixels)
            alpha[-1] = 1
            png(candidate, alpha, 4)
            self.assertEqual(compare_png(reference, candidate)["differing_pixels"], 1)
            corrupt = bytearray(candidate.read_bytes())
            corrupt[-1] ^= 1
            candidate.write_bytes(corrupt)
            with self.assertRaisesRegex(ValueError, "CRC"):
                read_png(candidate)


if __name__ == "__main__":
    unittest.main()
