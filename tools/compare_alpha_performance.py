"""Compare two compatible EZEE alpha benchmark runs and their output contracts.

Exit 0 means the records are comparable and their deterministic contracts match;
it is not a performance acceptance threshold. Exit 1 means output changed.
Exit 2 means the records are incompatible or malformed. Timing ratios are
descriptive wall-clock evidence, not statistical significance or native FPS.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import math
import re
import statistics
from pathlib import Path
from typing import Any


MEASUREMENT_SAMPLE_COUNTS = {
    "empty_service_lifecycle_two_inspects": "repeats",
    "dense_scene_build_batch": 1,
    "scene_summary_source": "repeats",
    "scene_summary_viewport": "repeats",
    "scene_snapshot_source_bounded": "repeats",
    "bevel_modifier_add": "repeats",
    "bevel_modifier_evaluate": "repeats",
    "dense_project_save": "repeats",
    "small_cube_render_startup_and_completion": "repeats",
}

REQUIRED_MEASUREMENT_SCOPE = set(MEASUREMENT_SAMPLE_COUNTS)
HEADLESS_ACCEPTANCE_BOUNDARY = {
    "headless_only": True,
    "component_edit_latency_verified": False,
    "native_ui_startup_verified": False,
    "native_os_input_verified": False,
    "native_screen_reader_verified": False,
    "native_viewport_fps_verified": False,
    "latency_gate_passed": False,
    "public_alpha_gates_complete": False,
}


def canonical_hash(value: Any) -> str:
    return hashlib.sha256(json.dumps(value, sort_keys=True, separators=(",", ":"),
                                     ensure_ascii=False, allow_nan=False).encode("utf-8")).hexdigest()


def first_differences(before: Any, after: Any, path: str = "contract") -> list[str]:
    if type(before) is not type(after):
        return [path + ": value types differ"]
    if isinstance(before, dict):
        differences = []
        for key in sorted(set(before) | set(after)):
            if key not in before or key not in after:
                differences.append(f"{path}.{key}: field missing in one record")
            else:
                differences.extend(first_differences(before[key], after[key], f"{path}.{key}"))
            if len(differences) >= 20:
                return differences[:20]
        return differences
    if isinstance(before, list):
        if len(before) != len(after):
            return [path + ": array lengths differ"]
        differences = []
        for index, (left, right) in enumerate(zip(before, after)):
            differences.extend(first_differences(left, right, f"{path}[{index}]"))
            if len(differences) >= 20:
                return differences[:20]
        return differences
    return [] if before == after else [f"{path}: {before!r} != {after!r}"]


def _positive_finite(value: Any, label: str) -> None:
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        raise ValueError(f"{label}: timing must be numeric")
    try:
        valid = math.isfinite(value) and value > 0
    except OverflowError:
        valid = False
    if not valid:
        raise ValueError(f"{label}: timing must be finite and positive")


def validate(record: dict[str, Any], label: str) -> None:
    if not isinstance(record, dict):
        raise ValueError(f"{label}: benchmark record must be an object")
    if (record.get("benchmark") != "ezee_alpha_performance" or
            type(record.get("benchmark_version")) is not int or record["benchmark_version"] != 2):
        raise ValueError(f"{label}: needs benchmark version 2; regenerate with the same current harness")
    for field in ["binary_sha256", "harness_sha256", "contract_sha256"]:
        if not isinstance(record.get(field), str) or not re.fullmatch("[a-f0-9]{64}", record[field]):
            raise ValueError(f"{label}: invalid {field}")
    contract = record.get("contract")
    if not isinstance(contract, dict) or type(contract.get("version")) is not int or contract["version"] != 1:
        raise ValueError(f"{label}: needs deterministic output contract version 1")
    if canonical_hash(contract) != record["contract_sha256"]:
        raise ValueError(f"{label}: contract hash does not match the recorded content")
    if contract.get("save_reopen_source_summary_equal") is not True:
        raise ValueError(f"{label}: save/reopen contract did not pass")
    for field in ["platform", "processor", "machine", "configuration", "fixture", "measurement_scope",
                  "limitations", "contract_scope"]:
        if not record.get(field):
            raise ValueError(f"{label}: missing {field}")
    configuration = record["configuration"]
    if (not isinstance(configuration, dict) or
            type(configuration.get("repeats")) is not int or not 1 <= configuration["repeats"] <= 10 or
            type(configuration.get("dense_grid")) is not int or not 1 <= configuration["dense_grid"] <= 64 or
            type(configuration.get("dense_planes")) is not int or not 1 <= configuration["dense_planes"] <= 32):
        raise ValueError(f"{label}: invalid benchmark configuration")
    resolution = configuration.get("render_resolution")
    if (not isinstance(resolution, list) or len(resolution) != 2 or
            any(type(value) is not int or value < 8 or value > 2048 for value in resolution)):
        raise ValueError(f"{label}: invalid render resolution")
    fixture = record["fixture"]
    if not isinstance(fixture, dict):
        raise ValueError(f"{label}: fixture must be an object")
    for key in ("objects", "vertices", "faces", "triangles"):
        if type(fixture.get(key)) is not int or fixture[key] < 0:
            raise ValueError(f"{label}: fixture {key} must be a non-negative integer")
    grid, planes = configuration["dense_grid"], configuration["dense_planes"]
    for key, expected in {"objects": planes, "vertices": planes * (grid + 1) ** 2,
                          "faces": planes * grid ** 2, "triangles": planes * grid ** 2 * 2}.items():
        if fixture[key] != expected:
            raise ValueError(f"{label}: fixture {key} disagrees with configured plane grids")
    for key in ("target_100k_vertices_met", "target_100k_triangles_met"):
        expected = fixture["vertices"] >= 100_000 if key.endswith("vertices_met") else fixture["triangles"] >= 100_000
        if fixture.get(key) is not expected:
            raise ValueError(f"{label}: fixture {key} disagrees with its count")
    if not isinstance(fixture.get("counts_phase"), str) or "before" not in fixture["counts_phase"]:
        raise ValueError(f"{label}: fixture count phase must identify the pre-modifier measurement")
    scope = record["measurement_scope"]
    if not isinstance(scope, dict) or set(scope) != REQUIRED_MEASUREMENT_SCOPE or any(not isinstance(value, str) or not value for value in scope.values()):
        raise ValueError(f"{label}: measurement scope must describe every measured operation")
    limitations = record["limitations"]
    if (not isinstance(limitations, list) or
            any(not isinstance(value, str) or not value for value in limitations)):
        raise ValueError(f"{label}: limitations must be a non-empty list of descriptions")
    # Historical v2 records predate explicit boundary metadata. Their measured
    # operation inventory is the same; comparison output always supplies the
    # conservative headless boundary rather than inferring acceptance from text.
    if "acceptance_boundary" in record:
        boundary = record["acceptance_boundary"]
        if not isinstance(boundary, dict) or any(
                boundary.get(key) is not expected for key, expected in HEADLESS_ACCEPTANCE_BOUNDARY.items()):
            raise ValueError(f"{label}: headless timings cannot verify native/component-edit/public-alpha gates")
    if not isinstance(record["contract_scope"], str) or "contract" not in record["contract_scope"].lower():
        raise ValueError(f"{label}: contract scope is missing")
    measurements = record.get("measurements")
    if not isinstance(measurements, dict) or set(measurements) != set(MEASUREMENT_SAMPLE_COUNTS):
        raise ValueError(f"{label}: measurement inventory is incomplete or has unknown entries")
    for name, measurement in measurements.items():
        if not isinstance(measurement, dict):
            raise ValueError(f"{label}: {name} measurement must be an object")
        samples = measurement.get("samples_ms")
        if not isinstance(samples, list) or not samples:
            raise ValueError(f"{label}: {name} has no raw samples")
        expected_count = MEASUREMENT_SAMPLE_COUNTS[name]
        expected_count = configuration["repeats"] if expected_count == "repeats" else expected_count
        if len(samples) != expected_count:
            raise ValueError(f"{label}: {name} requires {expected_count} raw samples")
        for value in samples + [measurement.get("median_ms"), measurement.get("p95_ms"),
                                measurement.get("min_ms"), measurement.get("max_ms")]:
            _positive_finite(value, f"{label}.{name}")
        ordered = sorted(samples)
        expected = {
            "median_ms": statistics.median(samples),
            "p95_ms": ordered[math.ceil(0.95 * len(ordered)) - 1],
            "min_ms": min(samples),
            "max_ms": max(samples),
        }
        if any(measurement.get(key) != value for key, value in expected.items()):
            raise ValueError(f"{label}: {name} summary disagrees with its raw samples")


def compare(before: dict[str, Any], after: dict[str, Any]) -> dict[str, Any]:
    validate(before, "before")
    validate(after, "after")
    for field in ["benchmark_version", "harness_sha256", "platform", "processor", "machine",
                  "configuration", "fixture", "measurement_scope"]:
        if before[field] != after[field]:
            raise ValueError(f"incompatible {field}; rerun both binaries with the same harness/configuration/machine")
    if set(before["measurements"]) != set(after["measurements"]):
        raise ValueError("incompatible measurement names")
    rows = {}
    for name, left in before["measurements"].items():
        right = after["measurements"][name]
        if len(left["samples_ms"]) != len(right["samples_ms"]):
            raise ValueError(f"incompatible sample counts for {name}")
        rows[name] = {
            "before_median_ms": left["median_ms"],
            "after_median_ms": right["median_ms"],
            "median_after_over_before": right["median_ms"] / left["median_ms"],
            "median_speedup": left["median_ms"] / right["median_ms"],
            "before_p95_ms": left["p95_ms"],
            "after_p95_ms": right["p95_ms"],
            "p95_after_over_before": right["p95_ms"] / left["p95_ms"],
            "sample_count": len(left["samples_ms"]),
        }
    differences = first_differences(before["contract"], after["contract"])
    equal = before["contract_sha256"] == after["contract_sha256"]
    if not equal and not differences:
        differences = ["contract: canonical representation differs (for example, signed zero)"]
    return {
        "comparison": "ezee_alpha_performance",
        "before_binary_sha256": before["binary_sha256"],
        "after_binary_sha256": after["binary_sha256"],
        "harness_sha256": before["harness_sha256"],
        "compatible_configuration": True,
        "contract_equal": equal,
        "before_contract_sha256": before["contract_sha256"],
        "after_contract_sha256": after["contract_sha256"],
        "contract_differences_first_20": differences,
        "measurements": rows,
        "acceptance_boundary": dict(HEADLESS_ACCEPTANCE_BOUNDARY),
        "limitations": [
            "Three samples yield nearest-rank p95 equal to the maximum; one construction sample is not a distribution.",
            "Wall-clock ratios are descriptive and do not establish statistical significance or a latency acceptance gate.",
            "Contracts cover this fixture and bounded snapshot output; matching hashes do not prove every product workflow.",
            "This comparison does not establish native UI startup, FPS, pointer latency, or responsiveness.",
        ],
    }


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    if args.output and args.output.exists():
        parser.error("--output already exists; choose a fresh path")
    try:
        result = compare(json.loads(args.before.read_text(encoding="utf-8-sig")),
                         json.loads(args.after.read_text(encoding="utf-8-sig")))
    except (ValueError, KeyError, TypeError, OSError) as error:
        parser.error(str(error))
    result["before_record"] = str(args.before.resolve())
    result["after_record"] = str(args.after.resolve())
    encoded = json.dumps(result, indent=2) + "\n"
    if args.output:
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_text(encoded, encoding="utf-8")
    print(encoded, end="")
    raise SystemExit(0 if result["contract_equal"] else 1)


if __name__ == "__main__":
    main()
