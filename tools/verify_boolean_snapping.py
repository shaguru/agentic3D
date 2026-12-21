"""Run integrated native modifier and snapping workflows using one existing build.

This records production-controller/synthetic-input evidence, not OS input or
screen-reader acceptance. It creates no builds, ZIPs, or package extractions.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import subprocess


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--app", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--label", default="debug")
    args = parser.parse_args()
    binary = args.app.resolve(strict=True)
    output = args.output.resolve()
    output.mkdir(parents=True, exist_ok=True)
    records = []
    report_path = output / f"{args.label}-runtime.json"
    preferences = output / f"{args.label}-snap-preferences.json"
    workflows = [
        ("surface", "--smoke-surface-snapping"),
        ("bounded-deform", "--smoke-simple-deform"),
        ("modifier-catalog", "--smoke-modifier-catalog"),
        ("edge", "--smoke-edge-snapping"),
        ("preferences-first", "--smoke-snap-preferences"),
        ("preferences-restart", "--smoke-snap-preferences"),
        ("boolean", "--smoke-boolean-modifier"),
        ("grid", "--smoke-grid-snapping"),
        ("vertex", "--smoke-vertex-snapping"),
        ("transform-channels", "--smoke-transform-channels"),
        ("render-preview", "--smoke-render-preview"),
    ]
    for name, flag in workflows:
        capture = output / f"{name}-{args.label}.png"
        settings = preferences if name.startswith("preferences-") else output / f"{name}-{args.label}-settings.json"
        command = [str(binary), "--smoke", str(capture), flag, "--settings", str(settings)]
        completed = subprocess.run(
            command, capture_output=True, encoding="utf-8", timeout=240,
            creationflags=subprocess.CREATE_NO_WINDOW if os.name == "nt" else 0,
        )
        for stream in ["stdout", "stderr"]:
            capture.with_suffix(f".{stream}.log").write_text(getattr(completed, stream), encoding="utf-8")
        record = {"workflow": name, "exit_code": completed.returncode,
                  "capture": str(capture), "capture_bytes": capture.stat().st_size if capture.exists() else 0,
                  "input_evidence": "synthetic egui production controller"}
        records.append(record)
        report_path.write_text(json.dumps(records, indent=2), encoding="utf-8")
        if completed.returncode or record["capture_bytes"] < 1000:
            raise RuntimeError(f"{name} failed; inspect {capture.with_suffix('.stderr.log')}")
        print(f"{name}: passed", flush=True)
    first = json.loads((output / f"preferences-first-{args.label}.snap-preferences.json").read_text())
    restart = json.loads((output / f"preferences-restart-{args.label}.snap-preferences.json").read_text())
    assert restart["existing_preferences_loaded"]
    assert restart["loaded"] == first["saved"] == restart["saved"]
    assert first["scene_and_history_unchanged"] and restart["scene_and_history_unchanged"]
    boolean = json.loads((output / f"boolean-{args.label}.boolean.json").read_text())
    assert len(boolean["cases"]) == boolean["profiles"] * 3
    for field in ["native_panel_buttons", "add_validate_cancel_apply", "visibility_material_settings",
                  "failed_save_preserved_draft", "live_cutter_preview_cancel_commit", "gpu_preview_geometry",
                  "stack_apply_undo_replay", "glb_aggregate_closed_incidence", "render_export_source_history_unchanged"]:
        assert boolean[field], field
    assert boolean["glb_material_parts"] == 2
    assert math.isclose(boolean["glb_roundtrip_volume"], boolean["cases"][-1]["volume"], abs_tol=2e-6)
    surface = json.loads((output / f"surface-{args.label}.surface-snap.json").read_text())
    assert surface["case_count"] == surface["profiles"] * 4
    assert surface["scene_digest"] == surface["replay_digest"]
    for field in ["perspective_and_orthographic", "axis_and_plane", "face_interior_witnesses",
                  "preview_source_unchanged", "escape_restores_draft", "one_step_history_undo_redo"]:
        assert surface[field], field
    deform = json.loads((output / f"bounded-deform-{args.label}.simple-deform.json").read_text())
    assert deform["case_count"] == deform["profiles"] * 3 * 3 * 2
    assert len(deform["cases"]) == deform["case_count"]
    assert {case["bounded"] for case in deform["cases"]} == {False, True}
    assert {case["commit_path"] for case in deform["cases"]} == {"document_save", "update_then_save"}
    for case in deform["cases"]:
        for field in ["preview_apply_replay_match", "reset_and_failed_save_preserve_source",
                      "save_reopen_undo_redo", "exactly_one_commit_history_step",
                      "live_agent_draft_guard", "invalid_save_preserves_existing_file",
                      "invalid_draft_retained_until_undo"]:
            assert case[field], (case["mode"], case["axis"], field)
    catalog = json.loads((output / f"modifier-catalog-{args.label}.modifier-catalog.json").read_text())
    assert catalog["choices"] == ["bevel", "mirror", "array", "solidify", "subdivision",
                                   "simple_deform", "transform", "weighted_normal", "boolean"]
    assert catalog["immediate_case_count"] == catalog["profiles"] * 8
    assert catalog["modifier_case_count"] == catalog["profiles"] * 9
    assert catalog["case_count"] == catalog["modifier_case_count"]
    assert catalog["record_count"] == len(catalog["records"])
    assert catalog["boolean_case_count"] == catalog["profiles"]
    assert catalog["pending_draft_blocked"] and catalog["bevel_options_verified"]
    for record in catalog["records"]:
        if record["phase"] == "pending_draft_blocked":
            assert record["scene_unchanged"] and record["draft_preserved"]
        else:
            for field in ["one_step_history", "undo_redo", "save_reopen", "journal_replay"]:
                assert record[field], (record["choice"], field)
            if record["phase"] == "committed":
                assert record["native_defaults"] and record["renderable_validation"]
                assert record["source_cage_unchanged_and_editable"]
            else:
                assert record["phase"] == "boolean_commit" and record["open_unchanged"]
                assert math.isclose(record["result_volume"], record["expected_volume"], abs_tol=2e-6)
    summary = {"status": "passed", "app": str(binary),
               "app_sha256": hashlib.sha256(binary.read_bytes()).hexdigest(),
               "workflow_count": len(records), "surface_cases": surface["case_count"],
               "deform_cases": deform["case_count"], "modifier_cases": catalog["modifier_case_count"],
               "boolean_cases": len(boolean["cases"]), "preference_restart_verified": True,
               "input_evidence": "synthetic egui production controller",
               "os_input_acceptance": False, "screen_reader_acceptance": False}
    (output / f"{args.label}-runtime-summary.json").write_text(json.dumps(summary, indent=2), encoding="utf-8")
    print(f"Restart restoration and {len(boolean['cases'])} Boolean profile/operation cases verified.")


if __name__ == "__main__":
    main()
