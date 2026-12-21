"""Measure headless alpha workloads through public SDK paths.

This is deliberately a wall-clock harness, not a substitute for GPU timestamp
profiling or a user-visible FPS claim. It measures the release headless service
and records enough fixture metadata to make runs comparable. The dense fixture
uses the largest supported plane grid (64 x 64 quads) repeated across objects,
so it can reach the roadmap's 100k-vertex and 100k-triangle scale without
requiring a special benchmark-only command.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import math
import os
import platform
import statistics
import sys
import time
from pathlib import Path
from typing import Any, Callable

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "python"))
from ezee import Client  # noqa: E402

BENCHMARK_VERSION = 2
CONTRACT_VERSION = 1


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def stable_contract(value: Any) -> Any:
    """Remove document identity/editor context, never geometry or revision data."""
    if isinstance(value, dict):
        return {key: stable_contract(item) for key, item in value.items()
                if key not in {"project_id", "editor"}}
    if isinstance(value, list):
        return [stable_contract(item) for item in value]
    return value


def contract_hash(value: Any) -> str:
    return hashlib.sha256(json.dumps(value, sort_keys=True, separators=(",", ":"),
                                     ensure_ascii=False, allow_nan=False).encode("utf-8")).hexdigest()


def verify_run_identity(binary: Path, binary_hash: str, harness_hash: str) -> None:
    """Reject a mixed-build run instead of hashing only its final executable."""
    if sha256(binary) != binary_hash:
        raise RuntimeError("headless binary changed during the run; timings cannot be bound to one build")
    if sha256(Path(__file__)) != harness_hash:
        raise RuntimeError("headless harness changed during the run; timings cannot be bound to one procedure")


def measured_samples(operation: Callable[[], Any], repeats: int) -> tuple[list[float], Any]:
    """Retain the last response without hashing or contract work inside timers."""
    samples: list[float] = []
    result = None
    for _ in range(repeats):
        started = time.perf_counter()
        result = operation()
        samples.append((time.perf_counter() - started) * 1000.0)
    return samples, result


def milliseconds(operation: Callable[[], Any]) -> float:
    started = time.perf_counter()
    operation()
    return (time.perf_counter() - started) * 1000.0


def percentile(values: list[float], fraction: float) -> float:
    ordered = sorted(values)
    return ordered[max(0, min(len(ordered) - 1, math.ceil(fraction * len(ordered)) - 1))]


def stats(values: list[float]) -> dict[str, Any]:
    return {
        "samples_ms": values,
        "median_ms": statistics.median(values),
        "p95_ms": percentile(values, 0.95),
        "min_ms": min(values),
        "max_ms": max(values),
    }


def dense_commands(grid: int, planes: int) -> list[dict[str, Any]]:
    commands: list[dict[str, Any]] = []
    for index in range(planes):
        object_id = index + 1
        commands.append({
            "command": "scene.create_plane",
            "args": {
                "name": f"Dense plane {index + 1:02d}",
                "width": 2.0,
                "length": 2.0,
                "segments_x": grid,
                "segments_y": grid,
            },
        })
        # Keep the objects spatially distinct without changing topology. The
        # explicit transform command is part of the public command contract.
        commands.append({
            "command": "scene.transform",
            "args": {
                "object_id": object_id,
                "transform": {
                    "translation": [float(index % 6) * 2.5,
                                     float(index // 6) * 2.5, 0.0],
                    "rotation_degrees": [0.0, 0.0, 0.0],
                    "scale": [1.0, 1.0, 1.0],
                },
            },
        })
    return commands


def run(args: argparse.Namespace) -> dict[str, Any]:
    binary = args.binary.resolve(strict=True)
    binary_hash = sha256(binary)
    harness_hash = sha256(Path(__file__))
    output = args.output.resolve()
    output.parent.mkdir(parents=True, exist_ok=True)
    artifact_dir = output.parent / (output.stem + "-files")
    if output.exists() or artifact_dir.exists():
        raise FileExistsError("choose a fresh --output and artifact directory for this run")
    artifact_dir.mkdir(parents=True)

    # This timer deliberately includes process launch, Client's initial
    # inspect, one explicit inspect, and Client close/process teardown.
    # It must not be reported as native startup-to-interactive latency.
    startup_samples: list[float] = []
    for _ in range(args.repeats):
        started = time.perf_counter()
        with Client(binary=binary, timeout=300.0) as app:
            app.inspect()
        startup_samples.append((time.perf_counter() - started) * 1000.0)

    with Client(binary=binary, timeout=300.0) as app:
        build_ms = milliseconds(lambda: app.batch(dense_commands(args.grid, args.planes)))
        source_summary = app.summary(target="source", max_objects=args.planes)
        vertices = source_summary["mesh"]["vertices"]
        triangles = source_summary["mesh"]["triangles"]
        faces = source_summary["mesh"]["faces"]

        summary_source_samples, measured_source_summary = measured_samples(
            lambda: app.summary(target="source", max_objects=args.planes), args.repeats)
        summary_viewport_samples, measured_viewport_summary = measured_samples(
            lambda: app.summary(target="viewport", max_objects=args.planes), args.repeats)

        # A separate small object gives a stable modifier measurement instead
        # of making the result depend on a giant evaluated response payload.
        cube = app.create_cube("Modifier benchmark", 2.0)
        modifier_add_samples: list[float] = []
        modifier_eval_samples: list[float] = []
        evaluated_cube = None
        for _ in range(args.repeats):
            modifier_add_samples.append(milliseconds(
                lambda: app.add_bevel(cube, 0.05, segments=2)))
            cube_samples, evaluated_cube = measured_samples(
                lambda: app.evaluate(cube, target="viewport"), 1)
            modifier_eval_samples.extend(cube_samples)
            # Remove the modifier so every sample starts with the same cube.
            modifier_ids = app.object(cube)["modifiers"]
            app.modifier_remove(cube, modifier_ids[-1]["data"]["id"])

        save_samples: list[float] = []
        for index in range(args.repeats):
            path = artifact_dir / f"dense-{index}.ezee"
            save_samples.append(milliseconds(lambda path=path: app.save(path)))

        dense_snapshot_samples, dense_snapshot = measured_samples(
            lambda: app.snapshot(target="source", max_objects=min(args.planes, 64),
                                 max_vertices=4096, max_edges=8192), args.repeats)

    # Contract extraction and reopen checks occur after the dense timers and
    # native process close. They must not warm the measured read/edit paths.
    stable_source = stable_contract(measured_source_summary)
    if stable_source != stable_contract(source_summary):
        raise RuntimeError("read-only source summaries changed during measurement")
    stable_viewport = stable_contract(measured_viewport_summary)
    stable_snapshot = stable_contract(dense_snapshot)
    saved_projects = [artifact_dir / f"dense-{i}.ezee" for i in range(args.repeats)]
    saved_project_hashes = [contract_hash(stable_contract(
        json.loads(path.read_text(encoding="utf-8")))) for path in saved_projects]
    if len(set(saved_project_hashes)) != 1:
        raise RuntimeError("save repetitions changed persisted project content")
    with Client(binary=binary, project=saved_projects[-1], timeout=300.0) as reopened:
        reopened_source = reopened.summary(target="source", max_objects=min(args.planes, 64))
    if stable_contract(reopened_source) != stable_snapshot["summary"]:
        raise RuntimeError("save/reopen changed the source summary or content digest")

    render_samples: list[float] = []
    render_dir = artifact_dir / "renders"
    render_dir.mkdir(parents=True, exist_ok=True)
    render_contracts: list[dict[str, Any]] = []
    for index in range(args.repeats):
        with Client(binary=binary, timeout=300.0) as app:
            app.create_cube("Render benchmark", 2.0)
            settings = dict(app.inspect()["render_settings"])
            settings.update(width=args.render_width, height=args.render_height,
                            samples=1, max_bounces=0)
            path = render_dir / f"render-{index}.png"
            samples, rendered = measured_samples(
                lambda path=path: app.render(path, settings=settings, overwrite=True), 1)
            render_samples.extend(samples)
        render_contracts.append({
            "metadata": {key: value for key, value in rendered.items() if key != "path"},
            "png_sha256": sha256(path),
        })
    if any(value != render_contracts[0] for value in render_contracts[1:]):
        raise RuntimeError("deterministic render repetitions produced different output")
    verify_run_identity(binary, binary_hash, harness_hash)

    contract = {
        "version": CONTRACT_VERSION,
        "excluded_fields": ["project_id", "editor"],
        "dense_source_summary": stable_source,
        "dense_viewport_summary": stable_viewport,
        "dense_source_snapshot": {
            "summary": stable_snapshot["summary"],
            "snapshot_sha256": contract_hash(stable_snapshot),
            "wireframes_sha256": contract_hash(stable_snapshot["wireframes"]),
            "limits_and_counts": {key: value for key, value in stable_snapshot.items()
                                  if key not in {"summary", "wireframes"}},
        },
        "evaluated_bevel_cube_sha256": contract_hash(stable_contract(evaluated_cube)),
        "saved_project_sha256_without_uuid": saved_project_hashes[0],
        "save_reopen_source_summary_equal": True,
        "save_reopen_content_digest": reopened_source["digest"],
        "small_cube_render": render_contracts[0],
    }

    measurements = {
        "empty_service_lifecycle_two_inspects": stats(startup_samples),
        "dense_scene_build_batch": {"samples_ms": [build_ms], "median_ms": build_ms,
                                     "p95_ms": build_ms, "min_ms": build_ms, "max_ms": build_ms},
        "scene_summary_source": stats(summary_source_samples),
        "scene_summary_viewport": stats(summary_viewport_samples),
        "scene_snapshot_source_bounded": stats(dense_snapshot_samples),
        "bevel_modifier_add": stats(modifier_add_samples),
        "bevel_modifier_evaluate": stats(modifier_eval_samples),
        "dense_project_save": stats(save_samples),
        "small_cube_render_startup_and_completion": stats(render_samples),
    }
    result = {
        "benchmark": "ezee_alpha_performance",
        "benchmark_version": BENCHMARK_VERSION,
        "timestamp_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "binary": str(binary),
        "binary_sha256": binary_hash,
        "harness_sha256": harness_hash,
        "platform": platform.platform(),
        "processor": platform.processor() or os.environ.get("PROCESSOR_IDENTIFIER", ""),
        "machine": {
            "host": platform.node(),
            "architecture": platform.machine(),
            "logical_cpu_count": os.cpu_count(),
            "python": platform.python_version(),
        },
        "configuration": {
            "repeats": args.repeats,
            "dense_grid": args.grid,
            "dense_planes": args.planes,
            "render_resolution": [args.render_width, args.render_height],
        },
        "fixture": {
            "counts_phase": "before the separate modifier benchmark cube is added",
            "objects": source_summary["object_count"],
            "vertices": vertices,
            "faces": faces,
            "triangles": triangles,
            "target_100k_vertices_met": vertices >= 100_000,
            "target_100k_triangles_met": triangles >= 100_000,
        },
        "measurements": measurements,
        "contract": contract,
        "contract_sha256": contract_hash(contract),
        "contract_scope": "Exact normalized summaries, bounded wireframe, evaluated cube, persisted content, reopen, and render output; contract extraction is outside measurement timers.",
        "measurement_scope": {
            "empty_service_lifecycle_two_inspects": "launch + Client initial inspect + explicit inspect + close/process teardown; not UI startup",
            "dense_scene_build_batch": "one construction sample only; median/p95 are the same observation",
            "scene_summary_source": "24 dense planes by default; source read without modifier cube",
            "scene_summary_viewport": "24 dense planes by default; evaluated read without modifier cube",
            "bevel_modifier_add": "tiny cube command inside the dense scene, including validation/history; not isolated bevel-kernel cost",
            "bevel_modifier_evaluate": "tiny bevel cube evaluated response only, after add",
            "dense_project_save": "dense planes plus the separate cube; includes serialization, disk write, and response",
            "scene_snapshot_source_bounded": "dense planes plus the separate cube; output is capped, exact scene evaluation is not",
            "small_cube_render_startup_and_completion": "separate one-cube scene; entire synchronous render and PNG write, not first-row latency",
        },
        "acceptance_boundary": {
            "headless_only": True,
            "component_edit_latency_verified": False,
            "native_ui_startup_verified": False,
            "native_os_input_verified": False,
            "native_screen_reader_verified": False,
            "native_viewport_fps_verified": False,
            "latency_gate_passed": False,
            "public_alpha_gates_complete": False,
        },
        "artifacts": {
            "dense_projects": [str(artifact_dir / f"dense-{i}.ezee")
                                for i in range(args.repeats)],
            "renders": [str(render_dir / f"render-{i}.png") for i in range(args.repeats)],
        },
        "limitations": [
            "Headless timings include SDK JSON transport and serialization where applicable.",
            "Service lifecycle includes process teardown; render time includes complete image output.",
            "They do not establish native viewport FPS, GPU timestamp cost, UI latency, or device-loss recovery.",
            "The dense fixture is repeated grid planes, not a single 100k-vertex mesh or representative production asset.",
            "This harness does not measure component-edit latency on a single 100k-vertex mesh; separate component benchmarks provide that evidence.",
            "100k-vertex and 100k-triangle targets are scale coverage only; no pass/fail latency threshold is asserted here.",
        ],
    }
    with output.open("x", encoding="utf-8") as stream:
        stream.write(json.dumps(result, indent=2, allow_nan=False) + "\n")
    print(json.dumps(result, indent=2))
    return result


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    parser.add_argument("--output", type=Path,
                        default=Path("artifacts/alpha-performance.json"))
    parser.add_argument("--repeats", type=int, default=3)
    parser.add_argument("--grid", type=int, default=64,
                        help="plane subdivisions per axis (1..64; default 64)")
    parser.add_argument("--planes", type=int, default=24,
                        help="number of dense planes (1..32; default 24)")
    parser.add_argument("--render-width", type=int, default=64)
    parser.add_argument("--render-height", type=int, default=48)
    args = parser.parse_args()
    if not 1 <= args.repeats <= 10:
        parser.error("repeats must be 1..10")
    if not 1 <= args.grid <= 64:
        parser.error("grid must be 1..64")
    if not 1 <= args.planes <= 32:
        parser.error("planes must be 1..32")
    if not 8 <= args.render_width <= 2048 or not 8 <= args.render_height <= 2048:
        parser.error("render dimensions must be 8..2048")
    run(args)


if __name__ == "__main__":
    main()
