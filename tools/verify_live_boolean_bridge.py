"""Verify editable Booleans in a native editor's actual shared-document bridge.

This is a scripted native/agent integration check, not OS-input or human
acceptance evidence. Use freshly built matching CLI/app executables. The
isolated smoke exits after the final project Save; never Save earlier.
"""
from __future__ import annotations

import argparse
import copy
from datetime import datetime, timezone
import hashlib
import json
import math
import os
from pathlib import Path
import subprocess
import sys
import time
import traceback
import uuid

ROOT = Path(__file__).resolve().parents[1]
sys.path[:0] = [str(ROOT / "python"), str(ROOT)]

from ezee import Client, EzeeError
from examples.boolean_modifier_demo import mesh_volume, write_boolean_fixture


def write_json(path, value):
    path.write_text(json.dumps(value, indent=2), encoding="utf-8")


def file_hash(path):
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def require(condition, message):
    if not condition:
        raise AssertionError(message)


def expected_volume(operation, offset=.25):
    overlap = max(0.0, 2.0 - 3.0 * offset) ** 3 / 6.0
    return {"intersection": overlap, "difference": 8.0 / 6.0 - overlap,
            "union": 16.0 / 6.0 - overlap}[operation]


def check_mesh(mesh, operation, offset=.25):
    """Use independent analytic volume and directed edge-incidence oracles."""
    require(mesh["vertices"] and mesh["faces"], "Boolean result is empty")
    expected = expected_volume(operation, offset)
    actual = mesh_volume(mesh)
    require(math.isclose(actual, expected, rel_tol=1e-5, abs_tol=1e-6),
            f"{operation} volume {actual} does not match analytic {expected}")
    edges = {}
    for face in mesh["faces"]:
        loop = face["vertices"]
        require(len(loop) >= 3, "Boolean output contains an invalid face loop")
        for a, b in zip(loop, loop[1:] + loop[:1]):
            edges.setdefault(tuple(sorted((a, b))), []).append((a, b))
    require(all(len(uses) == 2 and uses[0] == uses[1][::-1]
                for uses in edges.values()),
            "Boolean output is not closed with opposing directed edge uses")
    require(len(mesh.get("uv0", {})) == len(mesh["faces"]),
            "Boolean output lost per-face corner UVs")
    require(not mesh.get("corner_normals", {}),
            "Boolean output retained stale source corner normals")
    return {"volume": actual, "expected_volume": expected,
            "vertices": len(mesh["vertices"]), "faces": len(mesh["faces"]),
            "closed_opposing_edge_incidence": True, "corner_uvs_preserved": True}


def check_single_command(app, before, before_log, name):
    after, journal = app.inspect(), app.command_log()
    require(after["revision"] == before["revision"] + 1,
            f"{name} did not commit exactly one revision")
    require(len(journal["entries"]) == len(before_log["entries"]) + 1,
            f"{name} did not append exactly one journal entry")
    entry = journal["entries"][-1]
    require(entry["origin"]["client"] == "python", f"{name} lost Python attribution")
    require(entry["revision_before"] == before["revision"]
            and entry["revision_after"] == after["revision"],
            f"{name} journal revisions differ from shared native scene")
    operation = entry["operation"]
    require(operation["type"] == "execute" and len(operation["commands"]) == 1
            and operation["commands"][0]["command"] == name,
            f"{name} did not use the expected single shared command")
    return after


def check_unchanged(app, state, journal, message):
    # A render response may precede its worker's final active-count decrement.
    # Wait only for that transient editor count; compare every field afterward.
    deadline = time.monotonic() + 3
    while True:
        after = app.inspect()
        if after.get("editor", {}).get("active_render_jobs", 0) == 0:
            break
        require(time.monotonic() < deadline, "native render snapshot did not become idle")
        time.sleep(.02)
    require(after == state, f"{message} changed scene or editor state")
    require(app.command_log() == journal, f"{message} changed history or journal")


def verify(app_path, cli_path, kind, output):
    capture = output / f"boolean-live-{kind}.png"
    project = output / "boolean-live-saved.ezee"
    replayed = output / "boolean-live-replayed.ezee"
    descriptor = output / "agent-connection.json"
    source = output / "independent-tetrahedra.glb"
    retained_source = output / "independent-tetrahedra-retained.glb"
    settings = output / "isolated-settings.json"
    journal_path = output / "boolean-live.command-log.json"
    render_path = output / "boolean-live-render.png"
    log_path = output / "native.log"
    report = {
        "kind": kind, "output": str(output), "app": str(app_path), "cli": str(cli_path),
        "app_sha256": file_hash(app_path), "cli_sha256": file_hash(cli_path),
        "native_os_input": False, "human_acceptance": False,
        "checks": {}, "operations": {}, "passed": False,
    }
    process = None
    arguments = [str(app_path), "--smoke", str(capture), "--smoke-agent-bridge",
                 "--agent-bridge", str(descriptor), "--settings", str(settings)]
    launch = {}
    if os.name == "nt":
        startup = subprocess.STARTUPINFO()
        startup.dwFlags |= subprocess.STARTF_USESHOWWINDOW
        startup.wShowWindow = subprocess.SW_HIDE
        launch.update(startupinfo=startup, creationflags=subprocess.CREATE_NO_WINDOW)
    started = time.monotonic()
    try:
        write_boolean_fixture(source)
        with log_path.open("w", encoding="utf-8") as log:
            process = subprocess.Popen(arguments, cwd=ROOT, stdout=log, stderr=log, **launch)
            deadline = time.monotonic() + 35
            while not descriptor.is_file():
                require(process.poll() is None, "native app exited before publishing its bridge")
                require(time.monotonic() < deadline, "native bridge startup timed out")
                time.sleep(.03)
            with Client(bridge=descriptor, timeout=20) as app:
                initial = app.inspect()
                write_json(output / "initial-state.json", initial)
                require(initial["editor"]["shared_document"], "bridge is not sharing the native document")
                require(not initial["editor"]["pending_drafts"], "native fixture retained a UI draft")
                report["capability"] = app.compatibility()["boolean_modifier"]
                require(report["capability"]["available"], "live bridge does not advertise Boolean modifiers")
                require(not report["capability"]["formal_error_certificate"],
                        "runtime capability incorrectly claims a formal geometry certificate")
                # The ordinary bridge smoke starts with a familiar cube. Hide
                # it in this disposable scene so it cannot obscure the fixture.
                for item in initial["objects"]:
                    app.object_handle(item["id"]).hide()
                imported = app.import_gltf(source)
                ids = imported["report"]["object_ids"]
                require(len(ids) == 2, "independent GLB did not import two source solids")
                target, tool = map(app.object_handle, ids)
                source_mesh = copy.deepcopy(target.inspect()["mesh"])
                tool_mesh = copy.deepcopy(tool.inspect()["mesh"])
                app.add_material_slot(target, tool.inspect()["material_slots"][0])
                tool.hide()
                target.select()
                report["object_ids"] = ids

                before, journal = app.inspect(), app.command_log()
                actions = app.action_registry("ui.add_boolean")["actions"]
                require(len(actions) == 1 and actions[0]["name"] == "ui.add_boolean"
                        and actions[0]["execution_method"] == "native.action",
                        "native Add Boolean configuration is not discoverable")
                opened = app.actions.ui_add_boolean()
                require(opened["action"] == "ui.add_boolean" and not opened["revision_changed"],
                        "opening Boolean configuration unexpectedly committed an edit")
                check_unchanged(app, before, journal, "opening Boolean configuration")
                require(target.inspect()["mesh"] == source_mesh and tool.inspect()["mesh"] == tool_mesh,
                        "opening Boolean configuration changed source geometry")
                report["native_add_configuration"] = {"descriptor": actions[0], "result": opened}
                report["checks"]["discoverable_configuration_without_scene_history_mutation"] = True

                before, journal = app.inspect(), app.command_log()
                modifier = target.add_boolean(tool, name="Live bridge cut",
                                              operation="difference", operand_material_slot=1)
                added = check_single_command(app, before, journal, "modifier.add_boolean")
                require(modifier.data()["type"] == "boolean"
                        and modifier.data()["data"]["operand_object_id"] == int(tool),
                        "typed modifier lost its live operand reference")
                app.undo()
                require(app.inspect()["digest"] == before["digest"] and not target.inspect()["modifiers"],
                        "one Undo did not remove the live Boolean modifier")
                app.redo()
                require(app.inspect()["digest"] == added["digest"],
                        "one Redo did not restore the live Boolean modifier")
                report["modifier_id"] = int(modifier)
                report["checks"]["typed_add_single_transaction_undo_redo"] = True

                for operation in ("difference", "union", "intersection"):
                    if modifier.data()["data"]["operation"] != operation:
                        entry = modifier.data()
                        entry["data"]["operation"] = operation
                        before, journal = app.inspect(), app.command_log()
                        modifier.set(entry)
                        check_single_command(app, before, journal, "modifier.set")
                    before, journal = app.inspect(), app.command_log()
                    evaluated = target.evaluate()
                    evidence = check_mesh(evaluated["mesh"], operation)
                    require(target.evaluate("render")["mesh"] == evaluated["mesh"],
                            f"{operation} native/render evaluations differ")
                    app.summary(object_ids=[int(target)], include_hidden=True)
                    app.snapshot(object_ids=[int(target)], include_hidden=True)
                    require(target.inspect()["mesh"] == source_mesh and tool.inspect()["mesh"] == tool_mesh,
                            f"{operation} changed authored source meshes")
                    check_unchanged(app, before, journal, f"{operation} evaluated reads")
                    evidence["dependency_key"] = evaluated["dependency_key"]
                    report["operations"][operation] = evidence
                    write_json(output / f"evaluated-{operation}.json", evaluated)
                report["checks"]["three_operations_analytic_volumes_uvs_closed_incidence"] = True
                report["checks"]["viewport_render_read_source_history_immutability"] = True

                entry = modifier.data()
                entry["data"]["operation"] = "difference"
                modifier.set(entry)
                original = target.evaluate()
                before, journal = app.inspect(), app.command_log()
                moved_transform = copy.deepcopy(tool.inspect()["transform"])
                moved_transform["translation"] = [.125, -.125, .125]
                tool.transform(moved_transform)
                moved_state = check_single_command(app, before, journal, "scene.transform")
                moved = target.evaluate()
                report["moved_operand"] = check_mesh(moved["mesh"], "difference", .375)
                require(moved["dependency_key"] != original["dependency_key"]
                        and moved["mesh"] != original["mesh"],
                        "hidden cutter motion did not invalidate the target dependency/geometry")
                require(tool.inspect()["hidden"], "cutter movement accidentally made it visible")
                app.undo()
                require(app.inspect()["digest"] == before["digest"]
                        and target.evaluate()["mesh"] == original["mesh"],
                        "one Undo did not restore the previous cutter/result")
                app.redo()
                require(app.inspect()["digest"] == moved_state["digest"]
                        and target.evaluate()["mesh"] == moved["mesh"],
                        "one Redo did not restore the moved cutter/result")
                report["checks"]["hidden_cutter_dependency_invalidation_one_step_history"] = True

                # A native UI setting draft is covered by the executable's
                # Boolean workflow. Here reject a malformed agent reference on
                # the real shared scene and establish its atomic failure.
                before, journal = app.inspect(), app.command_log()
                invalid = copy.deepcopy(modifier.data())
                invalid["data"]["operand_object_id"] = int(target)
                try:
                    modifier.set(invalid)
                except EzeeError as error:
                    report["invalid_operand_error"] = {"code": error.code, "message": str(error)}
                else:
                    raise AssertionError("live modifier accepted a self-referencing operand")
                check_unchanged(app, before, journal, "rejected self-reference")
                report["checks"]["rejected_reference_is_atomic_in_shared_scene"] = True

                before, journal = app.inspect(), app.command_log()
                render_settings = copy.deepcopy(before["render_settings"])
                render_settings.update(width=128, height=96, samples=1)
                render_settings["camera"].update(position=[4, -5, 3.5], target=[.6, -.5, .6])
                report["render_result"] = app.render(render_path, settings=render_settings)
                require(render_path.read_bytes()[:8] == b"\x89PNG\r\n\x1a\n", "snapshot render is not a PNG")
                check_unchanged(app, before, journal, "CPU snapshot rendering")
                require(target.inspect()["mesh"] == source_mesh and tool.inspect()["mesh"] == tool_mesh,
                        "live cutter/render workflow mutated an authored source mesh")
                report["checks"]["render_preserves_full_scene_sources_and_history"] = True
                final_evaluated = target.evaluate()
                final_state = app.inspect()
                digest = final_state["digest"]
                write_json(output / "final-state.json", final_state)
                write_json(output / "final-evaluated.json", final_evaluated)
                report["final_digest"] = digest
                report["final_revision"] = final_state["revision"]
                report["final_dependency_key"] = final_evaluated["dependency_key"]
                app.native_action("ui.frame_selected")
                app.save_command_log(journal_path)
                app.save(project)  # Only now release the native smoke for capture/exit.
            process.wait(timeout=25)
            require(process.returncode == 0, f"native app exited with {process.returncode}")
        require(not descriptor.exists(), "native app retained its authenticated bridge descriptor")
        require(capture.is_file() and capture.read_bytes()[:8] == b"\x89PNG\r\n\x1a\n",
                "native smoke did not produce a PNG capture")
        # Retain the independent source as evidence under a different name;
        # reopening and replaying must succeed with its import path absent.
        source.rename(retained_source)
        for saved in (project, capture.with_suffix(".ezee")):
            with Client(cli_path, project=saved) as reopened:
                require(reopened.inspect()["digest"] == digest, f"saved project digest differs: {saved.name}")
                require(reopened.evaluate(ids[0]) == final_evaluated,
                        f"saved target geometry/dependency differs: {saved.name}")
                require(reopened.object(ids[0])["mesh"] == source_mesh
                        and reopened.object(ids[1])["mesh"] == tool_mesh,
                        f"saved project lost authored sources: {saved.name}")
        replay = subprocess.run([str(cli_path), "replay", str(journal_path), str(replayed)],
                                cwd=ROOT, capture_output=True, text=True, timeout=25)
        (output / "replay.stdout.log").write_text(replay.stdout, encoding="utf-8")
        (output / "replay.stderr.log").write_text(replay.stderr, encoding="utf-8")
        require(replay.returncode == 0, "CLI journal replay failed")
        with Client(cli_path, project=replayed) as opened:
            require(opened.inspect()["digest"] == digest, "CLI replay digest differs")
            require(opened.evaluate(ids[0]) == final_evaluated, "CLI replay geometry/dependency differs")
            check_mesh(opened.evaluate(ids[0])["mesh"], "difference", .375)
        report["checks"]["source_independent_save_capture_reopen_cli_replay"] = True
        report["files"] = {
            path.name: {"path": str(path), "bytes": path.stat().st_size, "sha256": file_hash(path)}
            for path in (capture, capture.with_suffix(".ezee"), project, replayed,
                         journal_path, render_path, retained_source, log_path)
        }
        report["passed"] = True
    except Exception as error:
        report["error"] = f"{type(error).__name__}: {error}"
        (output / "failure.log").write_text(traceback.format_exc(), encoding="utf-8")
    finally:
        if process is not None and process.poll() is None:
            process.terminate()
            try:
                process.wait(timeout=10)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait(timeout=10)
        report["elapsed_seconds"] = round(time.monotonic() - started, 3)
        write_json(output / "report.json", report)
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--app", type=Path, required=True)
    parser.add_argument("--cli", type=Path, required=True)
    parser.add_argument("--kind", choices=("debug", "release"), required=True)
    parser.add_argument("--output", type=Path, help="New evidence directory; must not already exist")
    args = parser.parse_args()
    for binary in (args.app, args.cli):
        if not binary.is_file():
            parser.error(f"binary does not exist: {binary}")
    identity = datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%SZ") + "-" + uuid.uuid4().hex[:8]
    output = (args.output or ROOT / "artifacts" / f"boolean-live-{args.kind}-{identity}").resolve()
    output.mkdir(parents=True, exist_ok=False)
    report = verify(args.app.resolve(), args.cli.resolve(), args.kind, output)
    print(json.dumps(report, indent=2))
    return 0 if report["passed"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
