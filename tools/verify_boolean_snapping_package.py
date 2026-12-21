"""Verify an already extracted modifier/snapping Windows package.

Use the shipped SDK, CLI, examples and tests without building, extracting or
opening the editor. Evidence is written to a fresh, separate --output folder.
With --archive, compare every archived file with the extraction before running
any packaged code. Generic ZIP extraction remains verify_windows_package.py's
responsibility.
"""
from __future__ import annotations

import argparse
from contextlib import contextmanager
import hashlib
import json
import math
import os
from pathlib import Path, PurePosixPath
import re
import shutil
import stat
import struct
import subprocess
import sys
import traceback
import zipfile


SCHEMA_VERSION = 22
REGISTRY_COUNTS = {"commands": 112, "actions": 59, "entries": 171}
EXPECTED_JOURNALS = {
    "bevel-after-recess", "boolean-boxes", "connect", "interior-connect", "knife",
    "modeling-beveled-prop", "modeling-chair", "modeling-handle", "quadrangulate",
    "uv-island-pack", "conformal-uv", "knife-intersections", "obj-conversion",
    "glb-import", "transform-channels", "glb-exr-export", "morph-import",
    "boolean-modifier",
    "bounded-deform",
}
NEW_SAMPLES = {
    "samples/edge-snapping.ezee", "samples/edge-snapping.png",
    "samples/edge-snapping.report.json", "samples/boolean-modifier.ezee",
    "samples/boolean-modifier-source.glb", "samples/boolean-modifier-base.ezee",
    "samples/boolean-modifier.command-log.json", "samples/boolean-modifier.png",
    "samples/boolean-modifier.report.json",
    "samples/bounded-deform.ezee", "samples/bounded-deform-base.ezee",
    "samples/bounded-deform.command-log.json", "samples/bounded-deform.png",
    "samples/bounded-deform.report.json", "samples/surface-snapping.ezee",
    "samples/surface-snapping.png", "samples/surface-snapping.report.json",
    "samples/modifier-catalog.ezee", "samples/modifier-catalog.png",
    "samples/modifier-catalog.report.json",
}
REQUIRED_FILES = NEW_SAMPLES | {
    "BUILD_INFO.json", "ezee.exe", "ezee-app.exe", "TEST_THIS_BUILD.md",
    "START_EDGE_SNAPPING_DEMO.cmd", "START_BOOLEAN_MODIFIER_DEMO.cmd",
    "examples/edge_snapping_demo.py", "examples/boolean_modifier_demo.py",
    "python/ezee/__init__.py", "python/tests/test_boolean_modifier.py",
    "docs/EDGE_SNAPPING.md", "docs/MODELING_BOOLEAN.md",
    "samples/agent-snapshot-review.ezee",
    "samples/agent-snapshot-review.snapshot.json",
    "samples/agent-snapshot-review.svg", "samples/agent-snapshot-review.png",
    "START_BOUNDED_DEFORM_DEMO.cmd", "START_SURFACE_SNAPPING_DEMO.cmd",
    "START_MODIFIER_CATALOG_DEMO.cmd", "examples/bounded_deform_model.py",
    "python/tests/test_simple_deform_bounds.py", "docs/SURFACE_SNAPPING.md",
    "docs/MODIFIER_CATEGORIES.md", "docs/SIMPLE_DEFORM.md",
}
REPORT_NAME = "boolean-snapping-package-verification.json"


def require(condition: bool, message: str) -> None:
    if not condition:
        raise ValueError(message)


def stream_sha256(stream) -> str:
    digest = hashlib.sha256()
    for block in iter(lambda: stream.read(1024 * 1024), b""):
        digest.update(block)
    return digest.hexdigest()


def sha256(path: Path) -> str:
    with path.open("rb") as stream:
        return stream_sha256(stream)


def read_json(path: Path):
    return json.loads(path.read_text(encoding="utf-8-sig"))


def package_files(package: Path) -> dict:
    """Record every source byte, including files outside the hash manifest."""
    result = {}
    for path in sorted(package.rglob("*")):
        require(not path.is_symlink(), f"package contains a symlink: {path}")
        require(path.resolve().is_relative_to(package), f"package path escapes its root: {path}")
        if path.is_file():
            result[path.relative_to(package).as_posix()] = {
                "size": path.stat().st_size, "sha256": sha256(path),
            }
    require(bool(result), "package is empty")
    require(len({name.casefold() for name in result}) == len(result),
            "package contains case-insensitive duplicate filenames")
    return result


def safe_relative(text: str) -> str:
    require(isinstance(text, str) and bool(text), "file path must be a nonempty string")
    normalized = text.replace("\\", "/")
    parts = normalized.rstrip("/").split("/")
    require(not normalized.startswith("/") and all(
        part not in {"", ".", ".."} and ":" not in part and "\0" not in part
        for part in parts), f"unsafe relative path: {text}")
    return PurePosixPath(*parts).as_posix()


def verify_archive(archive: Path, package: Path, before: dict) -> dict:
    """Read ZIP streams only; never extract or write into the package."""
    archive_hash = sha256(archive)
    checksum_path = Path(str(archive) + ".sha256")
    checksum_verified = False
    if checksum_path.is_file():
        match = re.fullmatch(r"([0-9a-fA-F]{64})[ \t]+\*?([^\r\n]+)",
                            checksum_path.read_text(encoding="utf-8-sig").strip())
        require(match is not None and match[2] == archive.name,
                "adjacent archive checksum must identify this ZIP filename")
        require(match[1].lower() == archive_hash, "archive checksum mismatch")
        checksum_verified = True
    archived = {}
    seen = set()
    with zipfile.ZipFile(archive) as bundle:
        for member in bundle.infolist():
            normalized = safe_relative(member.filename)
            key = normalized.casefold()
            require(key not in seen, f"duplicate ZIP entry: {member.filename}")
            seen.add(key)
            parts = PurePosixPath(normalized).parts
            require(parts[0] == package.name,
                    f"ZIP entry does not belong to package root: {member.filename}")
            mode = member.external_attr >> 16
            require(not stat.S_ISLNK(mode), f"ZIP contains a symlink: {member.filename}")
            if member.is_dir() or member.filename.endswith(("/", "\\")):
                continue
            require(len(parts) > 1, f"ZIP root must be a directory: {member.filename}")
            relative = PurePosixPath(*parts[1:]).as_posix()
            with bundle.open(member) as stream:
                archived[relative] = {"size": member.file_size, "sha256": stream_sha256(stream)}
    require(set(archived) == set(before),
            f"ZIP/extraction file set differs: missing={sorted(set(archived) - set(before))}, "
            f"extra={sorted(set(before) - set(archived))}")
    differences = [name for name in archived if archived[name] != before[name]]
    require(not differences, f"ZIP/extraction byte mismatch: {differences}")
    return {"path": str(archive), "sha256": archive_hash,
            "adjacent_checksum_verified": checksum_verified,
            "all_file_bytes_equal_before_runtime": True, "file_count": len(archived)}


def verify_manifest(package: Path, before: dict) -> dict:
    manifest = read_json(package / "BUILD_INFO.json")
    require(manifest.get("package") == package.name, "manifest package name differs from root")
    require(manifest.get("platform") == "windows-x64", "expected a Windows x64 package")
    require(manifest.get("native_schema") == SCHEMA_VERSION, "manifest schema must be 22")
    for key, manifest_key in (("commands", "command_count"),
                              ("actions", "native_action_count"),
                              ("entries", "public_registry_entry_count")):
        require(manifest.get(manifest_key) == REGISTRY_COUNTS[key],
                f"unexpected manifest registry count: {key}")
    binaries = manifest.get("binaries")
    require(isinstance(binaries, list) and len(binaries) == 2
            and all(isinstance(row, dict) for row in binaries)
            and {row.get("name") for row in binaries} == {"ezee.exe", "ezee-app.exe"},
            "binary manifest must identify both shipped executables exactly once")
    samples = manifest.get("sample_artifacts")
    require(isinstance(samples, list) and bool(samples), "sample hash manifest is missing")
    seen_samples = set()
    for rows, path_key in ((binaries, "name"), (samples, "path")):
        seen = set()
        for row in rows:
            require(isinstance(row, dict), "manifest hash row must be an object")
            name = safe_relative(row.get(path_key))
            require(name.casefold() not in seen, f"duplicate manifest row: {name}")
            seen.add(name.casefold())
            if path_key == "path":
                require(name.startswith("samples/"), f"sample hash is outside samples/: {name}")
                seen_samples.add(name)
            require(name in before, f"missing manifest file: {name}")
            require(before[name] == {"size": row.get("size"), "sha256": row.get("sha256")},
                    f"manifest hash/size mismatch: {name}")
    require(NEW_SAMPLES <= seen_samples, "manifest does not cover all milestone samples")
    return manifest


def png_info(path: Path) -> dict:
    with path.open("rb") as stream:
        header = stream.read(24)
    require(len(header) == 24 and header[:16] == b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR",
            f"invalid PNG header: {path}")
    width, height = struct.unpack(">II", header[16:24])
    require(width > 0 and height > 0, f"empty PNG: {path}")
    return {"width": width, "height": height, "sha256": sha256(path)}


@contextmanager
def working_directory(path: Path):
    previous = Path.cwd()
    os.chdir(path)
    try:
        yield
    finally:
        os.chdir(previous)


def verify(package: Path, output: Path, archive: Path | None, report: dict) -> None:
    before = package_files(package)
    report["package_files_before"] = before
    try:
        missing = REQUIRED_FILES - before.keys()
        require(not missing, f"required package files missing: {sorted(missing)}")
        if archive is not None:
            report["archive"] = verify_archive(archive, package, before)
        manifest = verify_manifest(package, before)
        report["manifest"] = {"binary_count": len(manifest["binaries"]),
                              "sample_artifact_count": len(manifest["sample_artifacts"]),
                              "all_hash_rows_verified": True,
                              "new_sample_count": len(NEW_SAMPLES)}
        sys.dont_write_bytecode = True
        require("ezee" not in sys.modules, "an SDK was loaded before package isolation")
        sys.path[:0] = [str(package / "python"), str(package)]
        import ezee
        from ezee import Client
        from examples.boolean_modifier_demo import mesh_volume

        require(Path(ezee.__file__).resolve().is_relative_to(package / "python"),
                "must import the shipped SDK")
        require(Path(sys.modules["examples.boolean_modifier_demo"].__file__).resolve()
                .is_relative_to(package / "examples"), "must import the shipped Boolean example")
        cli = package / "ezee.exe"
        temporary = output / "temp"
        temporary.mkdir()
        env = dict(os.environ, PYTHONPATH=os.pathsep.join([str(package / "python"), str(package)]),
                   EZEE_BINARY=str(cli), PYTHONDONTWRITEBYTECODE="1",
                   TEMP=str(temporary), TMP=str(temporary), TMPDIR=str(temporary))
        flags = subprocess.CREATE_NO_WINDOW if os.name == "nt" else 0
        report["commands"] = []

        def run(command, label, *, timeout=300, cwd=output):
            arguments = [str(arg) for arg in command]
            record = {"label": label, "arguments": arguments, "cwd": str(cwd)}
            report["commands"].append(record)
            try:
                completed = subprocess.run(arguments, cwd=cwd, env=env, capture_output=True,
                                           encoding="utf-8", errors="replace", timeout=timeout,
                                           creationflags=flags)
            except subprocess.TimeoutExpired as error:
                for name, content in (("stdout", error.stdout), ("stderr", error.stderr)):
                    if isinstance(content, bytes):
                        content = content.decode("utf-8", errors="replace")
                    (output / f"{label}.{name}.log").write_text(content or "", encoding="utf-8")
                record["timed_out"] = True
                raise
            (output / f"{label}.stdout.log").write_text(completed.stdout, encoding="utf-8")
            (output / f"{label}.stderr.log").write_text(completed.stderr, encoding="utf-8")
            record["returncode"] = completed.returncode
            require(completed.returncode == 0,
                    f"{label} failed ({completed.returncode}); inspect {output / (label + '.stderr.log')}")
            return completed

        compatibility = json.loads(run([cli, "compatibility", "--json"], "compatibility").stdout)
        require(compatibility["project"]["writable_schema_version"] == SCHEMA_VERSION,
                "CLI project schema differs from 22")
        registry = json.loads(run([cli, "registry", "--json"], "registry").stdout)
        require(registry["counts"] == REGISTRY_COUNTS, "CLI registry counts differ from 112/59/171")
        report["registry"] = registry["counts"]
        report["project_schema_version"] = SCHEMA_VERSION

        def inspect_project(path):
            with Client(cli, project=path) as app:
                state = app.inspect()
                require(state["schema_version"] == SCHEMA_VERSION, f"wrong project schema: {path}")
                assets = app.assets()["assets"]
                require(all(asset["status"] == "ready" for asset in assets),
                        f"project has missing assets: {path}: {assets}")
                objects = {row["id"]: app.object(row["id"]) for row in state["objects"]}
                return state, assets, objects

        # SDK-owned CLI children inherit this fresh directory. Only companion
        # managed textures are staged; no OBJ/glTF/GLB source files are copied.
        with working_directory(output):
            journals = sorted((package / "samples").glob("*.command-log.json"))
            names = {path.name.removesuffix(".command-log.json") for path in journals}
            require(names == EXPECTED_JOURNALS and len(journals) == len(EXPECTED_JOURNALS),
                    f"expected exactly {len(EXPECTED_JOURNALS)} sample journals; got {sorted(names)}")
            textures = package / "samples/textures"
            if textures.is_dir():
                shutil.copytree(textures, output / "textures")
            report["journals"] = {}
            base = output / "journal-replay-base.ezee"
            for journal in journals:
                data = read_json(journal)
                require(data["project_schema_version"] == data["base"]["schema_version"]
                        == SCHEMA_VERSION, f"journal schema mismatch: {journal.name}")
                require(bool(data["entries"]), f"empty sample journal: {journal.name}")
                commands = [command for entry in data["entries"]
                            for command in entry["operation"].get("commands", [])]
                require(not any(command["command"] in {"scene.import_obj", "scene.import_gltf",
                                                        "project.open", "project.import"}
                                for command in commands),
                        f"journal contains a file-based import: {journal.name}")
                embedded_imports = sum(command["command"] == "scene.import_data" for command in commands)
                if journal.name.removesuffix(".command-log.json") in {
                    "obj-conversion", "glb-import", "morph-import", "boolean-modifier",
                }:
                    require(embedded_imports > 0, f"missing embedded import: {journal.name}")
                base.write_text(json.dumps(data["base"]), encoding="utf-8")
                with Client(cli, project=base) as app:
                    app.replay_command_log(data)
                    state = app.inspect()
                    assets = app.assets()["assets"]
                    objects = {row["id"]: app.object(row["id"]) for row in state["objects"]}
                    require(state["digest"] == data["final_digest"] == data["entries"][-1]["digest_after"],
                            f"replayed digest differs: {journal.name}")
                    require(all(asset["status"] == "ready" for asset in assets),
                            f"replay assets are not ready: {journal.name}")
                sample = journal.with_name(journal.name.removesuffix(".command-log.json") + ".ezee")
                sample_state, sample_assets, sample_objects = inspect_project(sample)
                require(sample_state["digest"] == state["digest"] and sample_objects == objects,
                        f"sample/replay objects or digest differ: {journal.name}")
                require(sample_assets == assets, f"sample/replay assets differ: {journal.name}")
                report["journals"][journal.name] = {
                    "entries": len(data["entries"]), "digest": state["digest"],
                    "objects": state["object_count"], "assets": len(assets),
                    "embedded_import_commands": embedded_imports,
                    "replayed_from_embedded_base": True,
                    "source_mesh_files_staged": False,
                }
            report["journal_count"] = len(journals)
            report["journal_entries"] = sum(row["entries"] for row in report["journals"].values())

            shipped_edge = read_json(package / "samples/edge-snapping.report.json")
            edge_state, edge_assets, _ = inspect_project(package / "samples/edge-snapping.ezee")
            require(edge_state["object_count"] == 2 and edge_state["digest"] == shipped_edge["digest"],
                    "shipped edge fixture state differs from its report")
            require(shipped_edge["saved_initial_state"] and shipped_edge["undo_redo_verified"]
                    and shipped_edge["in_memory_journal_replay_verified"]
                    and shipped_edge["save_reopen_verified"]
                    and shipped_edge["native_pointer_snap_claim"] is False,
                    "edge report has an unexpected verification contract")
            require(shipped_edge["target_edge"] == {"from": 1, "to": 3}
                    and shipped_edge["target_edge_parameter"] == .5
                    and shipped_edge["expected_move_translation"] == [3, 0, 0],
                    "edge demo is not the expected source-edge midpoint fixture")
            shipped_boolean = read_json(package / "samples/boolean-modifier.report.json")
            boolean_state, boolean_assets, _ = inspect_project(package / "samples/boolean-modifier.ezee")
            require(boolean_state["object_count"] == 2
                    and boolean_state["digest"] == shipped_boolean["digest"],
                    "shipped Boolean state differs from its report")
            require(shipped_boolean["scene_and_history_unchanged"] and shipped_boolean["journal_replay"],
                    "Boolean report did not preserve scene/history or verify replay")
            require(shipped_boolean["source_sha256"]
                    == sha256(package / "samples/boolean-modifier-source.glb"),
                    "Boolean source GLB differs from its report")
            expected_volume = (8 - 1.25 ** 3) / 6
            with Client(cli, project=package / "samples/boolean-modifier.ezee") as app:
                target = shipped_boolean["object_ids"][0]
                volume = mesh_volume(app.evaluate(target)["mesh"])
                require(math.isclose(volume, expected_volume, rel_tol=0, abs_tol=1e-5),
                        "shipped Boolean result differs from analytic tetrahedron difference")
                require(math.isclose(shipped_boolean["volume"], volume, rel_tol=0, abs_tol=1e-5),
                        "shipped Boolean report volume differs from evaluated geometry")
            report["shipped_samples"] = {
                "edge": {"digest": edge_state["digest"], "assets": edge_assets,
                         "png": png_info(package / "samples/edge-snapping.png")},
                "boolean": {"digest": boolean_state["digest"], "assets": boolean_assets,
                            "volume": volume, "expected_volume": expected_volume,
                            "png": png_info(package / "samples/boolean-modifier.png")},
            }

            bounded = read_json(package / "samples/bounded-deform.report.json")
            bounded_state, _, bounded_objects = inspect_project(package / "samples/bounded-deform.ezee")
            require(bounded_state["digest"] == bounded["digest"] and bounded["save_reopen_replay_match"],
                    "bounded-deform sample differs from its replay report")
            require(bounded["render_sha256"] == sha256(package / "samples/bounded-deform.png"),
                    "bounded-deform render differs from its report")
            require({row["mode"] for row in bounded["modifiers"]} == {"bend", "twist", "taper"},
                    "bounded-deform sample must expose all three modes")
            for row in bounded["modifiers"]:
                authored = bounded_objects[row["object_id"]]["modifiers"][0]["data"]
                require(authored["limits"] == row["limits"] and authored["falloff"] == row["falloff"],
                        "bounded-deform authored limits differ from its report")
                require(row["unchanged_lower_region"] and row["source_cage_unchanged"]
                        and row["animation_changes_geometry"], "bounded sample report is incomplete")
            report["shipped_samples"]["bounded_deform"] = {
                "digest": bounded_state["digest"], "modes": 3,
                "png": png_info(package / "samples/bounded-deform.png")}
            surface = read_json(package / "samples/surface-snapping.report.json")
            surface_state, _, _ = inspect_project(package / "samples/surface-snapping.ezee")
            require(surface_state["digest"] == surface["scene_digest"] == surface["replay_digest"],
                    "surface sample/replay digest differs from its report")
            require(surface["case_count"] == surface["profiles"] * 4
                    and surface["face_interior_witnesses"] and surface["escape_restores_draft"],
                    "surface sample report lacks gesture evidence")
            catalog = read_json(package / "samples/modifier-catalog.report.json")
            require(catalog["immediate_case_count"] == catalog["profiles"] * 8
                    and catalog["modifier_case_count"] == catalog["profiles"] * 9
                    and catalog["case_count"] == catalog["modifier_case_count"]
                    and catalog["record_count"] == len(catalog["records"])
                    and catalog["boolean_case_count"] == catalog["profiles"]
                    and catalog["pending_draft_blocked"] and catalog["bevel_options_verified"],
                    "modifier catalog sample report lacks dispatch/history evidence")

            report["launchers"] = {}
            for launcher, sample in (("START_EDGE_SNAPPING_DEMO.cmd", "edge-snapping.ezee"),
                                     ("START_BOOLEAN_MODIFIER_DEMO.cmd", "boolean-modifier.ezee"),
                                     ("START_BOUNDED_DEFORM_DEMO.cmd", "bounded-deform.ezee"),
                                     ("START_SURFACE_SNAPPING_DEMO.cmd", "surface-snapping.ezee"),
                                     ("START_MODIFIER_CATALOG_DEMO.cmd", "modifier-catalog.ezee")):
                content = (package / launcher).read_text(encoding="utf-8-sig")
                require(f'%~dp0samples\\{sample}" %*' in content,
                        f"launcher must reference its sample and forward arguments: {launcher}")
                result = run(["cmd.exe", "/d", "/c", ".\\" + launcher, "--help"],
                             launcher.removesuffix(".cmd").lower(), cwd=package)
                require("EZEE 3D native editor" in result.stdout,
                        f"launcher did not forward --help: {launcher}")
                report["launchers"][launcher] = {"sample": sample, "help_forwarded": True}

            report["examples"] = {}
            for name, report_suffix, shipped_state in (
                ("edge_snapping", ".edge-snapping.json", edge_state),
                ("boolean_modifier", ".boolean.json", boolean_state),
            ):
                project = output / ("packaged-" + name.replace("_", "-") + ".ezee")
                demo = json.loads(run([sys.executable, package / "examples" / (name + "_demo.py"),
                                      "--binary", cli, "--output", project], "example-" + name).stdout)
                saved_report = read_json(project.with_suffix(report_suffix))
                require(demo == saved_report, f"example stdout/report differ: {name}")
                state, assets, _ = inspect_project(project)
                require(state["digest"] == demo["digest"] == shipped_state["digest"],
                        f"regenerated example digest differs from shipped sample: {name}")
                if name == "edge_snapping":
                    require(demo["undo_redo_verified"] and demo["save_reopen_verified"]
                            and demo["in_memory_journal_replay_verified"]
                            and demo["native_pointer_snap_claim"] is False,
                            "regenerated edge example did not meet its verification contract")
                else:
                    require(demo["scene_and_history_unchanged"] and demo["journal_replay"]
                            and math.isclose(demo["volume"], expected_volume, rel_tol=0, abs_tol=1e-5),
                            "regenerated Boolean example failed its analytic/replay contract")
                report["examples"][name] = {"report": demo, "assets": assets,
                                           "png": png_info(project.with_suffix(".png"))}

            tests = run([sys.executable, "-m", "unittest", "discover", "-s",
                         package / "python/tests", "-p", "test_boolean_modifier.py", "-v"],
                        "shipped-boolean-sdk-tests", timeout=600)
            test_output = tests.stdout + "\n" + tests.stderr
            require(re.search(r"\bRan 8 tests\b", test_output) is not None
                    and re.search(r"^OK\s*$", test_output, re.MULTILINE) is not None,
                    "expected all eight shipped Boolean SDK tests to pass")
            report["shipped_boolean_sdk_tests"] = {"count": 8, "passed": True}

            bounded_project = output / "packaged-bounded-deform.ezee"
            bounded_demo = json.loads(run([sys.executable, package / "examples/bounded_deform_model.py",
                                          "--binary", cli, "--output", bounded_project],
                                         "example-bounded-deform").stdout)
            require(bounded_demo["digest"] == bounded["digest"]
                    and bounded_demo["render_sha256"] == bounded["render_sha256"],
                    "packaged bounded example differs from shipped geometry/render")
            bounded_tests = run([sys.executable, "-m", "unittest", "discover", "-s",
                                 package / "python/tests", "-p", "test_simple_deform_bounds.py", "-v"],
                                "shipped-bounded-sdk-tests", timeout=600)
            require(re.search(r"\bRan 6 tests\b", bounded_tests.stdout + bounded_tests.stderr)
                    and re.search(r"^OK\s*$", bounded_tests.stdout + bounded_tests.stderr, re.MULTILINE),
                    "all six shipped bounded-deform SDK tests must pass")
            report["shipped_bounded_sdk_tests"] = {"count": 6, "passed": True}

            review_sample = package / "samples/agent-snapshot-review.ezee"
            review = read_json(review_sample.with_suffix(".snapshot.json"))
            summary = json.loads(run([cli, "summary", review_sample, "--max-objects", 8, "--json"],
                                     "snapshot-summary").stdout)
            snapshot = json.loads(run([cli, "snapshot", review_sample, "--max-objects", 8,
                                      "--max-vertices", 512, "--max-edges", 1024, "--json"],
                                     "snapshot-wireframe").stdout)
            require(summary == review["summary"] and snapshot == review["snapshot"],
                    "shipped compact snapshot differs from CLI")
            require(not snapshot["truncated"] and len(snapshot["wireframes"]) == 2,
                    "snapshot fixture is incomplete or truncated")
            with Client(cli, project=review_sample) as app:
                state, journal = app.inspect(), app.command_log()
                require(app.summary(max_objects=8) == summary
                        and app.snapshot(max_objects=8, max_vertices=512, max_edges=1024) == snapshot,
                        "shipped SDK/CLI snapshot parity failed")
                require(app.inspect() == state and app.command_log() == journal,
                        "snapshot reads changed the document or history")
            require("all edges" in review_sample.with_suffix(".svg").read_text(encoding="utf-8"),
                    "wireframe SVG must disclose its transparent view")
            report["snapshot_parity"] = {"shipped_cli_sdk_equal": True, "wireframes": 2,
                                         "reads_preserved_state_and_history": True,
                                         "png": png_info(review_sample.with_suffix(".png"))}
    finally:
        # Run this even after a failing runtime check. Detect additions, removals
        # and modifications across the entire package, not just required files.
        after = package_files(package)
        differences = {
            "added": sorted(after.keys() - before.keys()),
            "removed": sorted(before.keys() - after.keys()),
            "changed": sorted(name for name in before.keys() & after.keys()
                              if before[name] != after[name]),
        }
        report["package_changes"] = differences
        unchanged = not any(differences.values())
        report["all_package_files_unchanged"] = unchanged
        require(unchanged, f"verification changed package files: {differences}")
    report["status"] = "passed"


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("package", type=Path, help="already extracted package root")
    parser.add_argument("--output", required=True, type=Path, help="fresh separate evidence directory")
    parser.add_argument("--archive", type=Path, help="compare all ZIP bytes before running packaged code")
    args = parser.parse_args()
    package = args.package.resolve(strict=True)
    output = args.output.resolve()
    archive = args.archive.resolve(strict=True) if args.archive else None
    if not package.is_dir():
        parser.error("package must be an already extracted directory")
    if output.exists() or output.is_relative_to(package) or package.is_relative_to(output):
        parser.error("--output must be a fresh directory separate from the package")
    if archive is not None and (not archive.is_file() or archive.is_relative_to(output)):
        parser.error("--archive must be an existing ZIP outside --output")
    output.mkdir(parents=True)
    report = {"status": "running", "package": str(package), "output": str(output),
              "build_or_extraction_performed": False, "native_gui_workflows_run": False,
              "native_os_input_verified": False, "screen_reader_verified": False}
    try:
        verify(package, output, archive, report)
    except Exception as error:
        report.update(status="failed", error=str(error), traceback=traceback.format_exc())
        raise
    finally:
        (output / REPORT_NAME).write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
