"""Compare ordinary scene evaluation/export/render with two existing EZEE CLIs.

The output directory must be new. Baseline and updated runs deliberately write
the same artifact paths in sequence. Their complete bytes remain in memory for
comparison before the updated run replaces the verifier's baseline outputs.
No source project is saved, no builds run, and no files are deleted.
"""
from __future__ import annotations

import argparse
import binascii
import copy
import hashlib
import json
from pathlib import Path
import struct
import sys
from typing import Any
import zlib

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "python"))
from ezee import Client  # noqa: E402


def sha256(payload: bytes) -> str:
    return hashlib.sha256(payload).hexdigest()


def file_sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        while chunk := stream.read(1024 * 1024):
            digest.update(chunk)
    return digest.hexdigest()


def canonical_sha256(value: Any) -> str:
    return sha256(json.dumps(value, sort_keys=True, separators=(",", ":"),
                             ensure_ascii=False, allow_nan=False).encode("utf-8"))


def png_metadata(payload: bytes) -> dict[str, Any]:
    if payload[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError("render output is not a PNG")
    offset = 8
    chunks = []
    text = []
    header = None
    while offset < len(payload):
        length, = struct.unpack_from(">I", payload, offset)
        kind = payload[offset + 4:offset + 8]
        data = payload[offset + 8:offset + 8 + length]
        crc, = struct.unpack_from(">I", payload, offset + 8 + length)
        if len(data) != length or binascii.crc32(kind + data) & 0xFFFFFFFF != crc:
            raise ValueError("PNG has a truncated chunk or invalid CRC")
        chunks.append({"type": kind.decode("ascii"), "bytes": length,
                       "sha256": sha256(data)})
        if kind == b"IHDR":
            values = struct.unpack(">IIBBBBB", data)
            header = dict(zip(("width", "height", "bit_depth", "color_type",
                               "compression", "filter", "interlace"), values))
        elif kind == b"tEXt":
            key, value = data.split(b"\0", 1)
            text.append({"type": "tEXt", "key": key.decode("latin-1"),
                         "value": value.decode("latin-1")})
        elif kind == b"zTXt":
            key, value = data.split(b"\0", 1)
            if value[0] != 0:
                raise ValueError("unsupported PNG text compression")
            text.append({"type": "zTXt", "key": key.decode("latin-1"),
                         "value": zlib.decompress(value[1:]).decode("latin-1")})
        elif kind == b"iTXt":
            key, value = data.split(b"\0", 1)
            compressed, method = value[:2]
            language, translated, value = value[2:].split(b"\0", 2)
            if compressed:
                if method != 0:
                    raise ValueError("unsupported PNG international text compression")
                value = zlib.decompress(value)
            text.append({"type": "iTXt", "key": key.decode("latin-1"),
                         "language": language.decode("ascii"),
                         "translated": translated.decode("utf-8"),
                         "value": value.decode("utf-8")})
        offset += length + 12
        if kind == b"IEND":
            break
    if offset != len(payload) or header is None or not chunks or chunks[-1]["type"] != "IEND":
        raise ValueError("PNG is incomplete or has trailing data")
    return {"header": header, "text": text, "chunks": chunks}


def difference_paths(left: Any, right: Any, prefix: str = "$") -> list[str]:
    if type(left) is not type(right):
        return [prefix + " (type)"]
    if isinstance(left, dict):
        result = [prefix + "." + str(key) + " (missing)"
                  for key in sorted(left.keys() ^ right.keys())]
        for key in sorted(left.keys() & right.keys()):
            result.extend(difference_paths(left[key], right[key], prefix + "." + str(key)))
            if len(result) >= 20:
                break
        return result[:20]
    if isinstance(left, list):
        if len(left) != len(right):
            return [prefix + " (length)"]
        result = []
        for index, (a, b) in enumerate(zip(left, right)):
            result.extend(difference_paths(a, b, f"{prefix}[{index}]"))
            if len(result) >= 20:
                break
        return result[:20]
    return [] if left == right else [prefix]


def run_binary(binary: Path, project: Path, output: Path, label: str,
               source_bytes: bytes) -> tuple[dict[str, Any], dict[str, bytes]]:
    print(f"{label}: inspecting, evaluating, exporting and rendering", flush=True)
    contents = {}
    checkpoints = []
    with Client(binary=binary, project=project, timeout=180) as app:
        before = app.inspect()
        history = app.command_log()
        if any(modifier.get("type") == "boolean"
               for obj in before["objects"] for modifier in obj["modifiers"]):
            raise ValueError("legacy parity fixture must contain no live Boolean modifiers")

        def unchanged(stage: str) -> None:
            inspected = app.inspect()
            journal = app.command_log()
            if inspected != before:
                raise AssertionError(f"{label} {stage} mutated source inspect: "
                                     f"{difference_paths(before, inspected)}")
            if journal != history:
                raise AssertionError(f"{label} {stage} mutated source command history")
            if project.read_bytes() != source_bytes:
                raise AssertionError(f"{label} {stage} rewrote the source project")
            checkpoints.append({"stage": stage, "inspect_unchanged": True,
                                "digest_unchanged": inspected["digest"] == before["digest"],
                                "revision_unchanged": inspected["revision"] == before["revision"],
                                "history_unchanged": True, "source_file_unchanged": True})

        evaluations = []
        for obj in before["objects"]:
            for frame in (0.0, 12.0, 24.0):
                for target in ("viewport", "render"):
                    evaluations.append({"object_id": obj["id"], "frame": frame,
                                        "target": target,
                                        "result": app.evaluate(obj["id"], target, frame)})
        unchanged("six frame/target evaluations per object")
        exports = {}
        for extension in ("gltf", "glb"):
            path = output / f"legacy-scene.{extension}"
            # Export is intentionally read-only and permits replacing this
            # verifier-owned artifact. Both runs use the identical destination.
            exports[extension] = app.export_gltf(path)
            contents[extension] = path.read_bytes()
            unchanged(f"{extension} export")

        settings = copy.deepcopy(before["render_settings"])
        settings.update(width=96, height=72, samples=4, max_bounces=2, seed=1729)
        png_path = output / "legacy-scene.png"
        render = app.render(png_path, settings=settings, frame=12.0, overwrite=True)
        contents["png"] = png_path.read_bytes()
        png = png_metadata(contents["png"])
        if [png["header"]["width"], png["header"]["height"]] != [96, 72]:
            raise AssertionError("PNG dimensions differ from the requested render")
        unchanged("PNG render with immutable settings and frame overrides")
        record = {
            "binary": str(binary), "binary_sha256": file_sha256(binary),
            "source_inspect": before, "source_inspect_sha256": canonical_sha256(before),
            "source_digest": before["digest"], "source_history": history,
            "source_history_sha256": canonical_sha256(history),
            "evaluations": evaluations, "evaluations_sha256": canonical_sha256(evaluations),
            "exports": exports, "render_settings_override": settings,
            "render_metadata": render, "png_metadata": png,
            "artifacts": {kind: {"bytes": len(payload), "sha256": sha256(payload)}
                          for kind, payload in contents.items()},
            "read_only_checkpoints": checkpoints,
        }
    return record, contents


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--baseline", required=True, type=Path)
    parser.add_argument("--cli", required=True, type=Path)
    parser.add_argument("--project", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()
    baseline = args.baseline.resolve(strict=True)
    updated = args.cli.resolve(strict=True)
    project = args.project.resolve(strict=True)
    output = args.output.resolve()
    if output == project.parent or output in (project, baseline, updated):
        raise ValueError("choose a new dedicated verifier output directory")
    output.mkdir(parents=True, exist_ok=False)
    source_bytes = project.read_bytes()
    report_path = output / "legacy-parity.json"
    report: dict[str, Any] = {
        "status": "running", "project": str(project),
        "source_project_sha256": sha256(source_bytes),
        "output": str(output), "comparison": "exact bytes and complete JSON values",
        "overwrites": "updated run replaces only verifier-owned baseline exports and PNG at identical paths",
        "ignored_metadata_fields": [], "checks": [],
    }
    try:
        base_record, base_contents = run_binary(baseline, project, output, "baseline", source_bytes)
        report["baseline"] = base_record
        report_path.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
        # Keep the complete baseline bytes alive while the updated binary
        # overwrites our new artifacts. Compare both in-memory copies below.
        new_record, new_contents = run_binary(updated, project, output, "updated", source_bytes)
        report["updated"] = new_record

        def check(name: str, left: Any, right: Any) -> None:
            record = {"name": name, "passed": left == right}
            if left != right:
                record["differences"] = (["raw bytes"] if isinstance(left, bytes)
                                         else difference_paths(left, right))
            report["checks"].append(record)

        for kind in ("gltf", "glb", "png"):
            check(f"{kind} complete file bytes", base_contents[kind], new_contents[kind])
        for field in ("source_inspect", "source_digest", "source_history", "evaluations",
                      "exports", "render_settings_override", "render_metadata", "png_metadata"):
            check(f"complete {field}", base_record[field], new_record[field])
        check("source project file unchanged", source_bytes, project.read_bytes())
        report["status"] = "passed" if all(row["passed"] for row in report["checks"]) else "failed"
    except Exception as error:
        report["status"] = "failed"
        report["error"] = {"type": type(error).__name__, "message": str(error)}
        raise
    finally:
        report_path.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
        hashes = [f"{sha256(source_bytes)}  source project"]
        for label in ("baseline", "updated"):
            if label in report:
                hashes.append(f"{report[label]['binary_sha256']}  {label} executable")
                hashes.extend(f"{row['sha256']}  {label} legacy-scene.{kind}"
                              for kind, row in report[label]["artifacts"].items())
        (output / "SHA256SUMS.txt").write_text("\n".join(hashes) + "\n", encoding="utf-8")
    failed = [row["name"] for row in report["checks"] if not row["passed"]]
    if failed:
        raise SystemExit(f"Legacy parity failed: {', '.join(failed)}; report: {report_path}")
    print(f"Legacy parity passed: {len(report['checks'])} exact comparisons; {report_path}", flush=True)


if __name__ == "__main__":
    main()
