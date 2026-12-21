"""Contract and boundary tests for the headless alpha comparison tool."""
from __future__ import annotations

import copy
import hashlib
import importlib.util
import json
import math
from pathlib import Path
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[2]
TOOL = ROOT / "tools" / "compare_alpha_performance.py"
SPEC = importlib.util.spec_from_file_location("ezee_alpha_compare_test_tool", TOOL)
assert SPEC is not None and SPEC.loader is not None
COMPARE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(COMPARE)
HARNESS_SPEC = importlib.util.spec_from_file_location("ezee_alpha_harness_test_tool", ROOT / "tools" / "benchmark_alpha.py")
assert HARNESS_SPEC is not None and HARNESS_SPEC.loader is not None
HARNESS = importlib.util.module_from_spec(HARNESS_SPEC)
HARNESS_SPEC.loader.exec_module(HARNESS)


def digest(value: object) -> str:
    return hashlib.sha256(json.dumps(value, sort_keys=True, separators=(",", ":")).encode()).hexdigest()


def record(repeats: int = 3) -> dict:
    measurements = {}
    for name, count in COMPARE.MEASUREMENT_SAMPLE_COUNTS.items():
        count = repeats if count == "repeats" else count
        values = [float(index + 1) for index in range(count)]
        ordered = sorted(values)
        measurements[name] = {
            "samples_ms": values,
            "median_ms": values[count // 2] if count % 2 else (values[count // 2 - 1] + values[count // 2]) / 2,
            "p95_ms": ordered[-1],
            "min_ms": ordered[0],
            "max_ms": ordered[-1],
        }
    contract = {"version": 1, "save_reopen_source_summary_equal": True}
    return {
        "benchmark": "ezee_alpha_performance",
        "benchmark_version": 2,
        "binary_sha256": "a" * 64,
        "harness_sha256": "b" * 64,
        "contract_sha256": digest(contract),
        "contract": contract,
        "platform": "test-platform",
        "processor": "test-processor",
        "machine": {"architecture": "x86_64"},
        "configuration": {
            "repeats": repeats, "dense_grid": 64, "dense_planes": 24,
            "render_resolution": [64, 48],
        },
        "fixture": {
            "counts_phase": "before the separate modifier benchmark cube is added",
            "objects": 24, "vertices": 101400, "faces": 98304, "triangles": 196608,
            "target_100k_vertices_met": True, "target_100k_triangles_met": True,
        },
        "measurement_scope": {name: "bounded headless measurement" for name in COMPARE.REQUIRED_MEASUREMENT_SCOPE},
        "measurements": measurements,
        "contract_scope": "Exact normalized contract output; extraction is outside timers.",
        "limitations": [
            "These timings do not establish native viewport FPS.",
            "Component-edit latency on one 100k-vertex mesh remains unmeasured.",
            "100k targets are scale coverage only; no pass/fail latency threshold is asserted here.",
        ],
    }


class AlphaComparisonContractTests(unittest.TestCase):
    def test_valid_headless_record_passes_and_compare_keeps_acceptance_open(self) -> None:
        before = record()
        after = copy.deepcopy(before)
        after["binary_sha256"] = "c" * 64
        after["measurements"]["scene_summary_source"]["samples_ms"] = [2.0, 3.0, 4.0]
        after["measurements"]["scene_summary_source"]["median_ms"] = 3.0
        after["measurements"]["scene_summary_source"]["p95_ms"] = 4.0
        after["measurements"]["scene_summary_source"]["min_ms"] = 2.0
        after["measurements"]["scene_summary_source"]["max_ms"] = 4.0
        COMPARE.validate(before, "before")
        result = COMPARE.compare(before, after)
        self.assertTrue(result["contract_equal"])
        self.assertFalse(result["acceptance_boundary"]["component_edit_latency_verified"])
        self.assertFalse(result["acceptance_boundary"]["native_viewport_fps_verified"])

    def test_raw_minimum_and_maximum_are_checked(self) -> None:
        value = record()
        value["measurements"]["dense_project_save"]["max_ms"] += 1.0
        with self.assertRaises(ValueError):
            COMPARE.validate(value, "changed-max")

    def test_sample_counts_are_bound_to_configuration_repeats(self) -> None:
        value = record()
        value["measurements"]["scene_summary_source"]["samples_ms"].pop()
        with self.assertRaises(ValueError):
            COMPARE.validate(value, "short-samples")

    def test_fixture_targets_cannot_be_claimed_without_matching_counts(self) -> None:
        value = record()
        value["fixture"]["target_100k_vertices_met"] = False
        with self.assertRaises(ValueError):
            COMPARE.validate(value, "false-target")

    def test_scope_inventory_and_component_boundary_are_required(self) -> None:
        value = record()
        del value["measurement_scope"]["bevel_modifier_add"]
        with self.assertRaises(ValueError):
            COMPARE.validate(value, "missing-scope")
        value = record()
        value["acceptance_boundary"] = {**COMPARE.HEADLESS_ACCEPTANCE_BOUNDARY,
                                        "public_alpha_gates_complete": True}
        with self.assertRaises(ValueError):
            COMPARE.validate(value, "overclaim")

    def test_missing_or_unknown_measurements_are_rejected(self) -> None:
        for key in ("dense_native_save", "component_edit"):
            value = record()
            value["measurements"][key] = value["measurements"]["dense_project_save"]
            with self.assertRaises(ValueError):
                COMPARE.validate(value, "unknown-measurement")
        value = record()
        del value["measurements"]["bevel_modifier_add"]
        with self.assertRaises(ValueError):
            COMPARE.validate(value, "missing-measurement")

    def test_invalid_timings_and_oversized_numeric_values_are_rejected(self) -> None:
        for invalid in (True, None, 0.0, -1.0, math.inf, math.nan, 10 ** 400):
            with self.subTest(invalid=invalid):
                value = record()
                value["measurements"]["dense_project_save"]["max_ms"] = invalid
                with self.assertRaises(ValueError):
                    COMPARE.validate(value, "invalid-timing")

    def test_configuration_types_and_geometry_cannot_disagree(self) -> None:
        value = record()
        value["configuration"]["repeats"] = True
        with self.assertRaises(ValueError):
            COMPARE.validate(value, "invalid-repeats")
        value = record()
        value["fixture"]["faces"] += 1
        with self.assertRaises(ValueError):
            COMPARE.validate(value, "wrong-grid-geometry")

    def test_new_acceptance_boundary_flags_must_stay_boolean_false(self) -> None:
        for key, expected in COMPARE.HEADLESS_ACCEPTANCE_BOUNDARY.items():
            if expected is True:
                continue
            for invalid in (True, 0, None):
                with self.subTest(key=key, invalid=invalid):
                    value = record()
                    value["acceptance_boundary"] = {**COMPARE.HEADLESS_ACCEPTANCE_BOUNDARY,
                                                    key: invalid}
                    with self.assertRaises(ValueError):
                        COMPARE.validate(value, "promoted-gate")

    def test_contract_change_is_reported_without_claiming_behavior_preservation(self) -> None:
        before, after = record(), record()
        after["contract"]["regression"] = "changed output"
        after["contract_sha256"] = digest(after["contract"])
        result = COMPARE.compare(before, after)
        self.assertFalse(result["contract_equal"])
        self.assertTrue(any("regression" in difference for difference in result["contract_differences_first_20"]))
        after["contract_sha256"] = before["contract_sha256"]
        with self.assertRaises(ValueError):
            COMPARE.compare(before, after)

    def test_different_harness_or_machine_cannot_produce_a_comparison(self) -> None:
        for field, replacement in (("harness_sha256", "d" * 64), ("machine", {"architecture": "other"})):
            with self.subTest(field=field):
                before, after = record(), record()
                after[field] = replacement
                with self.assertRaises(ValueError):
                    COMPARE.compare(before, after)

    def test_binary_or_harness_replacement_invalidates_run_identity(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            binary = Path(directory) / "ezee.exe"
            binary.write_bytes(b"first-build")
            binary_hash = HARNESS.sha256(binary)
            harness_hash = HARNESS.sha256(Path(HARNESS.__file__))
            HARNESS.verify_run_identity(binary, binary_hash, harness_hash)
            binary.write_bytes(b"second-build")
            with self.assertRaisesRegex(RuntimeError, "binary changed"):
                HARNESS.verify_run_identity(binary, binary_hash, harness_hash)
            binary.write_bytes(b"first-build")
            with self.assertRaisesRegex(RuntimeError, "harness changed"):
                HARNESS.verify_run_identity(binary, binary_hash, "0" * 64)


if __name__ == "__main__":
    unittest.main()
