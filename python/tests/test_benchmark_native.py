"""Contract tests for the opt-in native performance report validator."""
from __future__ import annotations

import importlib.util
import math
from pathlib import Path
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[2]
TOOL = ROOT / "tools" / "benchmark_native.py"
SPEC = importlib.util.spec_from_file_location("ezee_native_perf_test_tool", TOOL)
assert SPEC is not None and SPEC.loader is not None
NATIVE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(NATIVE)


def report(repeats: int = 2, side: int = 4) -> dict:
    stages = list(NATIVE.STAGE_ORDER)
    frames = []
    summaries = {}
    for stage in stages:
        count = 1 if stage in stages[:2] else repeats
        samples = [float(index + 1) for index in range(count)]
        for index, value in enumerate(samples):
            frames.append({
                "stage": stage,
                "sample": 0 if stage in stages[:2] else index,
                "action_cpu_ms": value,
                "ui_update_cpu_ms": value + 1.0,
                "ui_update_viewport_complete_ms": value + 2.0,
                "viewport_resolution": [1280, 720],
            })

        def stats(values: list[float]) -> dict:
            ordered = sorted(values)
            return {
                "samples_ms": values,
                "median_ms": NATIVE.statistics.median(values),
                "p95_ms": ordered[-1],
                "min_ms": ordered[0],
                "max_ms": ordered[-1],
            }

        summaries[stage] = {
            "action_cpu": stats(samples),
            "ui_update_cpu": stats([value + 1.0 for value in samples]),
            "ui_update_viewport_complete": stats([value + 2.0 for value in samples]),
        }
    return {
        "benchmark": NATIVE.BENCHMARK,
        "benchmark_version": NATIVE.VERSION,
        "configuration": "release",
        "platform": "windows",
        "architecture": "x86_64",
        "gpu": "Test GPU",
        "backend": "Vulkan",
        "main_to_first_ui_update_viewport_complete_ms": 12.0,
        "dense_fixture_setup_ms": 34.0,
        "startup_scene": {
            "kind": "default_cube", "objects": 1, "vertices": 8,
            "faces": 6, "triangles": 12, "empty_scene": False,
            "default_cube_constructed": True,
        },
        "empty_scene_startup_budget_verified": False,
        "fixture": {
            "kind": "deformed_quad_terrain", "side": side,
            "objects": 1, "vertices": (side + 1) ** 2,
            "faces": side * side * 2, "triangles": side * side * 2,
            "source_digest": "a" * 64, "edit_kind": "object_transform",
        },
        "render_fixture": {
            "kind": "cube", "vertices": 8, "triangles": 12,
            "resolution": [64, 48], "samples": 1, "max_bounces": 1,
            "pixel_digest": "b" * 64,
        },
        "repeats": repeats,
        "frames": frames,
        "stages": summaries,
        "checks": {key: True for key in NATIVE.CHECKS},
        "measurement_boundary": {
            "excluded": [
                "OS pointer/keyboard delivery",
                "compositor/presentation latency",
                "application FPS/frame pacing",
            ],
            "public_alpha_gates_complete": False,
            "native_os_input_verified": False,
            "presentation_fps_verified": False,
            "interactive_startup_verified": False,
            "startup_cache_state_verified": False,
        },
        "artifacts": {
            "projects": [f"C:/run/dense-{index}.ezee" for index in range(repeats)],
            "renders": [f"C:/run/render-{index}.png" for index in range(repeats)],
        },
    }


class NativePerformanceReportTests(unittest.TestCase):
    def assert_rejected(self, value: dict, message: str) -> None:
        with self.assertRaises(ValueError, msg=message):
            NATIVE.validate_report(value, repeats=2, side=4)

    def test_valid_report_passes(self) -> None:
        NATIVE.validate_report(report(), repeats=2, side=4)

    def test_missing_stage_is_rejected(self) -> None:
        value = report()
        value["stages"].pop("dense_native_save")
        self.assert_rejected(value, "missing stage summary")

    def test_missing_frame_is_rejected(self) -> None:
        value = report()
        value["frames"].pop()
        self.assert_rejected(value, "missing stage frame")

    def test_repeat_and_configuration_mismatch_are_rejected(self) -> None:
        for key, replacement in (("repeats", 3), ("repeats", True),
                                 ("configuration", "profile"), ("configuration", "debug")):
            with self.subTest(key=key, replacement=replacement):
                value = report()
                value[key] = replacement
                self.assert_rejected(value, f"{key} mismatch")
        for key in ("repeats", "configuration"):
            with self.subTest(missing=key):
                value = report()
                del value[key]
                self.assert_rejected(value, f"missing {key}")

    def test_debug_requires_explicit_configuration(self) -> None:
        value = report()
        value["configuration"] = "debug"
        NATIVE.validate_report(value, repeats=2, side=4, configuration="debug")

    def test_negative_and_nonfinite_samples_are_rejected(self) -> None:
        invalid = (-0.1, math.nan, math.inf, -math.inf, True, None, "1", 10 ** 400)
        for replacement in invalid:
            with self.subTest(location="frame", replacement=replacement):
                value = report()
                value["frames"][0]["action_cpu_ms"] = replacement
                self.assert_rejected(value, "invalid frame timing")
            for metric in NATIVE.METRICS:
                with self.subTest(location=metric, replacement=replacement):
                    value = report()
                    value["stages"]["startup_first_update"][metric]["samples_ms"][0] = replacement
                    self.assert_rejected(value, "invalid raw summary timing")
        for key in ("median_ms", "p95_ms", "min_ms", "max_ms"):
            with self.subTest(aggregate=key):
                value = report()
                value["stages"]["startup_first_update"]["action_cpu"][key] = math.nan
                self.assert_rejected(value, "invalid aggregate timing")

    def test_missing_or_false_preservation_checks_are_rejected(self) -> None:
        for key in NATIVE.CHECKS:
            for replacement in (False, None, 1):
                with self.subTest(key=key, replacement=replacement):
                    value = report()
                    value["checks"][key] = replacement
                    self.assert_rejected(value, "preservation check must be boolean true")

    def test_false_checks_and_claimed_input_or_fps_are_rejected(self) -> None:
        for key in ("native_os_input_verified", "presentation_fps_verified", "public_alpha_gates_complete",
                    "interactive_startup_verified", "startup_cache_state_verified"):
            for replacement in (True, None, 0):
                with self.subTest(key=key, replacement=replacement):
                    value = report()
                    value["measurement_boundary"][key] = replacement
                    self.assert_rejected(value, "unproven gates must remain boolean false")

    def test_empty_scene_startup_requires_matching_launcher_selection(self) -> None:
        value = report()
        value["startup_scene"]["kind"] = "empty"
        self.assert_rejected(value, "startup uses the default cube")
        value = report()
        value["startup_scene"]["empty_scene"] = True
        self.assert_rejected(value, "startup is not an empty scene")
        value = report()
        value["empty_scene_startup_budget_verified"] = True
        self.assert_rejected(value, "empty-scene budget stays open")

    def test_empty_scene_report_passes_only_with_explicit_selection(self) -> None:
        value = report()
        value["startup_scene"] = {
            "kind": "empty", "objects": 0, "vertices": 0, "faces": 0,
            "triangles": 0, "empty_scene": True, "default_cube_constructed": False,
        }
        NATIVE.validate_report(value, repeats=2, side=4, startup_scene="empty")

    def test_empty_scene_counts_and_construction_flags_are_enforced(self) -> None:
        startup = {
            "kind": "empty", "objects": 0, "vertices": 0, "faces": 0,
            "triangles": 0, "empty_scene": True, "default_cube_constructed": False,
        }
        for key, replacement in (("objects", 1), ("vertices", 8), ("faces", 6),
                                 ("triangles", 12), ("empty_scene", False),
                                 ("default_cube_constructed", True)):
            with self.subTest(key=key):
                value = report()
                value["startup_scene"] = {**startup, key: replacement}
                with self.assertRaises(ValueError):
                    NATIVE.validate_report(value, repeats=2, side=4, startup_scene="empty")
        value = report()
        value["startup_scene"]["default_cube_constructed"] = False
        self.assert_rejected(value, "cube startup must report cube construction")
        with self.assertRaises(ValueError):
            NATIVE.validate_report(report(), repeats=2, side=4, startup_scene="unknown")

    def test_empty_scene_sample_cannot_promote_the_startup_budget(self) -> None:
        value = report()
        value["startup_scene"] = {
            "kind": "empty", "objects": 0, "vertices": 0, "faces": 0,
            "triangles": 0, "empty_scene": True, "default_cube_constructed": False,
        }
        value["empty_scene_startup_budget_verified"] = True
        with self.assertRaises(ValueError):
            NATIVE.validate_report(value, repeats=2, side=4, startup_scene="empty")

    def test_duplicate_samples_or_reordered_stages_are_rejected(self) -> None:
        value = report()
        value["frames"][3]["sample"] = 0
        self.assert_rejected(value, "duplicate sample")
        value = report()
        value["frames"][0], value["frames"][1] = value["frames"][1], value["frames"][0]
        self.assert_rejected(value, "reordered stages")

    def test_summary_samples_and_statistics_must_match_frames(self) -> None:
        value = report()
        value["stages"]["dense_native_save"]["ui_update_cpu"]["samples_ms"][0] += 1.0
        self.assert_rejected(value, "summary raw samples differ from frames")
        value = report()
        value["stages"]["dense_native_save"]["ui_update_cpu"]["median_ms"] += 1.0
        self.assert_rejected(value, "summary median differs from samples")

    def test_fixture_counts_must_be_exact(self) -> None:
        value = report()
        value["fixture"]["faces"] //= 2
        self.assert_rejected(value, "triangulated fixture faces must match")

    def test_artifacts_are_retained_with_hashes_and_confined_to_run(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            files = Path(folder).resolve() / "run-files"
            files.mkdir()
            value = report()
            for key, stem, suffix in (("projects", "dense", ".ezee"), ("renders", "render", ".png")):
                paths = []
                for index in range(2):
                    path = files / f"{stem}-{index}{suffix}"
                    path.write_bytes(b"retained artifact")
                    paths.append(str(path))
                value["artifacts"][key] = paths
            manifest = NATIVE.verify_artifacts(value, files, repeats=2)
            self.assertEqual(len(manifest), 4)
            self.assertTrue(all(item["size"] > 0 and len(item["sha256"]) == 64 for item in manifest))
            outside = files.parent / "outside.ezee"
            outside.write_bytes(b"unrelated artifact")
            value["artifacts"]["projects"][0] = str(outside)
            with self.assertRaises(ValueError):
                NATIVE.verify_artifacts(value, files, repeats=2)


if __name__ == "__main__":
    unittest.main()
