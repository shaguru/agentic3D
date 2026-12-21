"""Run the opt-in native EZEE performance probe.

This launcher owns process timing and binary identity. The native app owns
frame/action timings and writes the raw report. It intentionally never sends
pointer or keyboard input and never reports FPS. Use a fresh output path for
each run, for example:

    python tools/benchmark_native.py --binary target/release/ezee-app.exe \
        --output artifacts/native-performance-20261029.json
"""
from __future__ import annotations

import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import platform
import re
import statistics
import subprocess
import sys
import tempfile
import time
from typing import Any

BENCHMARK = "ezee_native_performance"
VERSION = 2
STAGE_ORDER = (
    "startup_first_update",
    "dense_cold_update",
    "dense_warm_update",
    "dense_scripted_orbit",
    "dense_numeric_object_preview",
    "dense_object_apply",
    "dense_native_save",
    "small_native_render",
)
STAGES = set(STAGE_ORDER)
METRICS = ("action_cpu", "ui_update_cpu", "ui_update_viewport_complete")
CHECKS = (
    "isolated_settings_no_recovery", "preview_preserves_committed_content",
    "apply_undo_preserves_content", "save_reopen_digest_equal", "render_digest_equal",
)


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def read_json(path: Path) -> dict[str, Any]:
    value = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(value, dict):
        raise ValueError("native performance report must be a JSON object")
    return value


def bounded_integer(minimum: int, maximum: int):
    def parse(value: str) -> int:
        try:
            number = int(value)
        except ValueError as error:
            raise argparse.ArgumentTypeError("expected an integer") from error
        if not minimum <= number <= maximum:
            raise argparse.ArgumentTypeError(f"must be in {minimum}..{maximum}")
        return number
    return parse


def _finite_nonnegative(value: Any, label: str) -> None:
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        raise ValueError(f"{label} must be numeric")
    try:
        numeric = float(value)
    except OverflowError as error:
        raise ValueError(f"{label} must be finite and non-negative") from error
    if not math.isfinite(numeric) or numeric < 0:
        raise ValueError(f"{label} must be finite and non-negative")


def validate_report(report: dict[str, Any], repeats: int, side: int,
                    configuration: str = "release",
                    startup_scene: str = "default_cube") -> None:
    """Validate the native contract before adding launcher metadata.

    This deliberately rejects a plausible-looking partial report. A native
    timing record is useful for release evidence only when every stage,
    preservation check, and evidence boundary is present.
    """
    if not isinstance(report, dict):
        raise ValueError("native performance report must be a JSON object")
    if type(repeats) is not int or not 1 <= repeats <= 9 or type(side) is not int or not 2 <= side <= 320:
        raise ValueError("native validation requires repeats 1..9 and side 2..320")
    if report.get("benchmark") != BENCHMARK or type(report.get("benchmark_version")) is not int or report["benchmark_version"] != VERSION:
        raise ValueError("native report benchmark identity/version mismatch")
    if configuration not in {"debug", "release"} or report.get("configuration") != configuration:
        raise ValueError(f"native report configuration must be {configuration}")
    if startup_scene not in {"default_cube", "empty"}:
        raise ValueError("native validation startup scene must be default_cube or empty")
    for key in ("platform", "architecture", "gpu", "backend"):
        if not isinstance(report.get(key), str) or not report[key]:
            raise ValueError(f"native report {key} is missing")
    for key in ("main_to_first_ui_update_viewport_complete_ms", "dense_fixture_setup_ms"):
        _finite_nonnegative(report.get(key), key)
    if report.get("repeats") != repeats or type(report.get("repeats")) is not int:
        raise ValueError("native report repeat count does not match launcher input")
    fixture = report.get("fixture")
    if not isinstance(fixture, dict) or fixture.get("side") != side or type(fixture.get("side")) is not int:
        raise ValueError("native report fixture side does not match launcher input")
    expected_fixture = {"objects": 1, "vertices": (side + 1) ** 2,
                        "faces": side * side * 2, "triangles": side * side * 2}
    for key, expected in expected_fixture.items():
        value = fixture.get(key)
        if type(value) is not int or value != expected:
            raise ValueError(f"native report fixture {key} must equal {expected}")
    if fixture.get("kind") != "deformed_quad_terrain" or fixture.get("edit_kind") != "object_transform":
        raise ValueError("native report must label the terrain object-transform fixture")
    # Newer probes identify the actual mesh contract explicitly. Keep older
    # retained V15 reports readable while rejecting a mislabeled replacement.
    if "triangulated" in fixture and fixture["triangulated"] is not True:
        raise ValueError("native report terrain fixture must be explicitly triangulated")
    if "face_arity" in fixture and fixture["face_arity"] != 3:
        raise ValueError("native report terrain fixture must contain triangles")
    if "surface" in fixture and fixture["surface"] != "quad_grid":
        raise ValueError("native report terrain surface must identify the quad grid")
    if not isinstance(fixture.get("source_digest"), str) or not re.fullmatch(r"[0-9a-f]{64}", fixture["source_digest"]):
        raise ValueError("native report fixture source digest is missing")
    startup = report.get("startup_scene")
    if not isinstance(startup, dict) or startup.get("kind") != startup_scene:
        raise ValueError(f"native startup scene must be identified as {startup_scene}")
    expected_startup = ({"objects": 0, "vertices": 0, "faces": 0, "triangles": 0}
                        if startup_scene == "empty" else
                        {"objects": 1, "vertices": 8, "faces": 6, "triangles": 12})
    if startup.get("empty_scene") is not (startup_scene == "empty"):
        raise ValueError("native startup empty-scene flag does not match the selected probe")
    if startup.get("default_cube_constructed") is not (startup_scene == "default_cube"):
        raise ValueError("native startup construction flag does not match the selected probe")
    for key, expected in expected_startup.items():
        if type(startup.get(key)) is not int or startup[key] != expected:
            raise ValueError(f"native startup {startup_scene} {key} must equal {expected}")
    if report.get("empty_scene_startup_budget_verified") is not False:
        raise ValueError("native report must leave the empty-scene startup budget open")
    render_fixture = report.get("render_fixture")
    if not isinstance(render_fixture, dict) or render_fixture.get("kind") != "cube":
        raise ValueError("native render fixture must be a cube")
    for key, expected in {"vertices": 8, "triangles": 12, "samples": 1, "max_bounces": 1}.items():
        if type(render_fixture.get(key)) is not int or render_fixture[key] != expected:
            raise ValueError(f"native render fixture {key} must equal {expected}")
    if render_fixture.get("resolution") != [64, 48]:
        raise ValueError("native render fixture resolution must be 64x48")
    if not isinstance(render_fixture.get("pixel_digest"), str) or not re.fullmatch(r"[0-9a-f]{64}", render_fixture["pixel_digest"]):
        raise ValueError("native report render pixel digest is missing")
    frames = report.get("frames")
    if not isinstance(frames, list) or len(frames) != 2 + repeats * 6:
        raise ValueError("native report does not contain the expected bounded stage frames")
    counts = {stage: 0 for stage in STAGES}
    expected_sequence = [(stage, i) for stage in STAGE_ORDER
                         for i in range(1 if stage in STAGE_ORDER[:2] else repeats)]
    for index, frame in enumerate(frames):
        if (not isinstance(frame, dict) or not isinstance(frame.get("stage"), str)
                or frame["stage"] not in STAGES):
            raise ValueError(f"native frame {index} has an unknown stage")
        stage = frame["stage"]
        counts[stage] += 1
        expected_count = 1 if stage in {"startup_first_update", "dense_cold_update"} else repeats
        if counts[stage] > expected_count:
            raise ValueError(f"native stage {stage} has too many frames")
        sample = frame.get("sample")
        if not isinstance(sample, int) or isinstance(sample, bool) or sample < 0:
            raise ValueError(f"native frame {index} has an invalid sample index")
        if stage in {"startup_first_update", "dense_cold_update"} and sample != 0:
            raise ValueError(f"native stage {stage} must use sample 0")
        if stage not in {"startup_first_update", "dense_cold_update"} and sample >= repeats:
            raise ValueError(f"native stage {stage} has an out-of-range sample index")
        if (stage, sample) != expected_sequence[index]:
            raise ValueError(f"native frame {index} has an unexpected stage/sample order")
        for key in ("action_cpu_ms", "ui_update_cpu_ms", "ui_update_viewport_complete_ms"):
            _finite_nonnegative(frame.get(key), f"frame {index}.{key}")
        if not frame["action_cpu_ms"] <= frame["ui_update_cpu_ms"] <= frame["ui_update_viewport_complete_ms"]:
            raise ValueError(f"native frame {index} timers must be cumulative")
        resolution = frame.get("viewport_resolution")
        if (not isinstance(resolution, list) or len(resolution) != 2
                or any(not isinstance(value, int) or isinstance(value, bool) or value <= 0
                       for value in resolution)):
            raise ValueError(f"native frame {index} has an invalid viewport resolution")
    expected_counts = {stage: 1 if stage in {"startup_first_update", "dense_cold_update"} else repeats
                       for stage in STAGES}
    if counts != expected_counts:
        raise ValueError(f"native stage counts mismatch: {counts}")
    stages = report.get("stages")
    if not isinstance(stages, dict) or set(stages) != STAGES:
        raise ValueError("native report is missing one or more stage summaries")
    for stage, summary in stages.items():
        if not isinstance(summary, dict):
            raise ValueError(f"native summary {stage} is not an object")
        expected_count = expected_counts[stage]
        for metric in METRICS:
            metric_value = summary.get(metric)
            if not isinstance(metric_value, dict):
                raise ValueError(f"native summary {stage}.{metric} is missing")
            samples = metric_value.get("samples_ms")
            if not isinstance(samples, list) or len(samples) != expected_count:
                raise ValueError(f"native summary {stage}.{metric} has an invalid raw sample count")
            for sample_index, value in enumerate(samples):
                _finite_nonnegative(value, f"summary {stage}.{metric}.samples_ms[{sample_index}]")
            frame_values = [frame[f"{metric}_ms"] for frame in frames if frame["stage"] == stage]
            if samples != frame_values:
                raise ValueError(f"native summary {stage}.{metric} samples do not match frames")
            ordered = sorted(samples)
            expected_stats = {"median_ms": statistics.median(samples),
                              "p95_ms": ordered[math.ceil(len(samples) * 0.95) - 1],
                              "min_ms": ordered[0], "max_ms": ordered[-1]}
            for key in ("median_ms", "p95_ms", "min_ms", "max_ms"):
                _finite_nonnegative(metric_value.get(key), f"summary {stage}.{metric}.{key}")
                if not math.isclose(metric_value[key], expected_stats[key], rel_tol=1e-9, abs_tol=1e-9):
                    raise ValueError(f"native summary {stage}.{metric}.{key} differs from its samples")
    checks = report.get("checks")
    if not isinstance(checks, dict) or any(checks.get(key) is not True for key in CHECKS):
        raise ValueError("native preservation checks must all be true")
    boundary = report.get("measurement_boundary")
    if not isinstance(boundary, dict):
        raise ValueError("native measurement boundary is missing")
    required_exclusions = {
        "OS pointer/keyboard delivery", "compositor/presentation latency",
        "application FPS/frame pacing",
    }
    excluded = boundary.get("excluded")
    if not isinstance(excluded, list) or any(not isinstance(value, str) for value in excluded) or not required_exclusions.issubset(set(excluded)):
        raise ValueError("native report must explicitly exclude OS input, presentation, and FPS")
    for key in ("public_alpha_gates_complete", "native_os_input_verified", "presentation_fps_verified",
                "interactive_startup_verified", "startup_cache_state_verified"):
        if boundary.get(key) is not False:
            raise ValueError(f"native evidence boundary {key} must remain false")
    artifacts = report.get("artifacts")
    if not isinstance(artifacts, dict):
        raise ValueError("native report artifacts are missing")
    for key in ("projects", "renders"):
        paths = artifacts.get(key)
        if (not isinstance(paths, list) or len(paths) != repeats
                or any(not isinstance(path, str) or not path for path in paths)
                or len(set(paths)) != repeats):
            raise ValueError(f"native report {key} requires one unique path per repeat")


def verify_artifacts(report: dict[str, Any], files: Path, repeats: int) -> list[dict[str, Any]]:
    """Bind the successful native report to its retained in-directory artifacts."""
    manifest = []
    for key, stem, suffix in (("projects", "dense", ".ezee"), ("renders", "render", ".png")):
        if len(report["artifacts"][key]) != repeats:
            raise ValueError(f"native {key} artifact count differs from repetitions")
        for index, value in enumerate(report["artifacts"][key]):
            path = Path(value).resolve(strict=True)
            expected = files / f"{stem}-{index}{suffix}"
            if path != expected or not path.is_relative_to(files) or not path.is_file():
                raise ValueError(f"native {key} artifact path differs from its bounded fixture")
            size = path.stat().st_size
            if size <= 0:
                raise ValueError(f"native {key} artifact is empty")
            manifest.append({"path": str(path), "size": size, "sha256": sha256(path)})
    return manifest


def write_json_atomically(path: Path, value: dict[str, Any]) -> None:
    temporary = None
    try:
        with tempfile.NamedTemporaryFile(mode="w", encoding="utf-8", dir=path.parent,
                                         delete=False) as stream:
            temporary = Path(stream.name)
            json.dump(value, stream, indent=2, allow_nan=False)
            stream.write("\n")
            stream.flush()
            os.fsync(stream.fileno())
        temporary.replace(path)
    finally:
        if temporary is not None:
            temporary.unlink(missing_ok=True)


def run(args: argparse.Namespace) -> dict[str, Any]:
    binary = args.binary.resolve(strict=True)
    output = args.output.resolve()
    files = output.with_name(f"{output.stem}-files")
    if output.exists() or files.exists():
        raise ValueError("choose a fresh --output; stale report/artifacts would invalidate the run")
    output.parent.mkdir(parents=True, exist_ok=True)
    settings_dir = output.with_name(f"{output.stem}-settings")
    settings = settings_dir / "settings.json"
    if settings_dir.exists():
        raise ValueError("native benchmark settings path already exists; choose a fresh output stem")
    settings_dir.mkdir(parents=True)
    settings.write_text(json.dumps({
        "schema_version": 1,
        "keymap_preset": "ezee",
        "autosave_enabled": False,
        "autosave_interval_seconds": 120,
    }), encoding="utf-8")
    env = dict(os.environ)
    env["EZEE_NATIVE_BENCH_OUTPUT"] = str(output)
    env["EZEE_NATIVE_BENCH_REPEATS"] = str(args.repeats)
    env["EZEE_NATIVE_BENCH_SIDE"] = str(args.side)
    env["EZEE_NATIVE_BENCH_STARTUP_SCENE"] = args.startup_scene
    env.setdefault("RUST_BACKTRACE", "1")
    binary_hash = sha256(binary)
    settings_hash = sha256(settings)
    hidden = subprocess.CREATE_NO_WINDOW if os.name == "nt" else 0
    stdout_log = output.parent / f"{output.stem}.stdout.log"
    stderr_log = output.parent / f"{output.stem}.stderr.log"
    started = time.perf_counter()
    try:
        completed = subprocess.run(
            [str(binary), "--settings", str(settings)],
            cwd=binary.parent,
            env=env,
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            timeout=args.timeout,
            creationflags=hidden,
        )
    except subprocess.TimeoutExpired as error:
        def text_log(value: str | bytes | None) -> str:
            return value.decode("utf-8", errors="replace") if isinstance(value, bytes) else value or ""
        stdout_log.write_text(text_log(error.stdout), encoding="utf-8")
        stderr_log.write_text(text_log(error.stderr), encoding="utf-8")
        raise
    process_ms = (time.perf_counter() - started) * 1000.0
    stdout_log.write_text(completed.stdout, encoding="utf-8")
    stderr_log.write_text(completed.stderr, encoding="utf-8")
    if completed.returncode:
        raise RuntimeError(f"native benchmark exited {completed.returncode}; inspect the saved logs")
    if not output.is_file():
        raise RuntimeError("native app exited successfully without a performance report")
    report = read_json(output)
    validate_report(report, args.repeats, args.side, args.configuration, args.startup_scene)
    artifacts = verify_artifacts(report, files, args.repeats)
    if sha256(binary) != binary_hash:
        raise ValueError("native binary changed during the run; its timings cannot be bound to one build")
    if sha256(settings) != settings_hash or set(settings_dir.iterdir()) != {settings}:
        raise ValueError("native settings or recovery isolation changed during the run")
    report["launcher"] = {
        "binary": str(binary),
        "binary_sha256": binary_hash,
        "harness_sha256": sha256(Path(__file__)),
        "host_platform": platform.platform(),
        "processor": platform.processor(),
        "machine": platform.machine(),
        "process_to_exit_ms": process_ms,
        "stdout_log": str(stdout_log),
        "stderr_log": str(stderr_log),
        "input_method": "none; scripted native calls only",
        "startup_scene": args.startup_scene,
        "settings": str(settings),
        "settings_sha256": settings_hash,
        "artifact_manifest": artifacts,
    }
    write_json_atomically(output, report)
    return report


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--repeats", type=bounded_integer(1, 9), default=3, metavar="1..9")
    parser.add_argument("--side", type=bounded_integer(2, 320), default=320, metavar="2..320")
    parser.add_argument("--startup-scene", choices=("default_cube", "empty"), default="default_cube",
                        help="initial native scene to measure before dense fixture setup")
    parser.add_argument("--timeout", type=bounded_integer(1, 3600), default=300)
    parser.add_argument("--configuration", choices=("release", "debug"), default="release")
    args = parser.parse_args()
    try:
        report = run(args)
    except (OSError, ValueError, RuntimeError, subprocess.TimeoutExpired) as error:
        print(f"native benchmark failed: {error}", file=sys.stderr)
        return 1
    print(json.dumps({
        "benchmark": report["benchmark"],
        "output": str(args.output.resolve()),
        "process_to_exit_ms": report["launcher"]["process_to_exit_ms"],
        "fixture": report["fixture"],
        "startup_scene": report["startup_scene"],
        "main_to_first_ui_update_viewport_complete_ms": report["main_to_first_ui_update_viewport_complete_ms"],
        "stages": report["stages"],
        "native_os_input_verified": report["measurement_boundary"]["native_os_input_verified"],
        "presentation_fps_verified": report["measurement_boundary"]["presentation_fps_verified"],
    }, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
