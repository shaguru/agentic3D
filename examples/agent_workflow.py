"""Run the canonical documented EZEE agent workflow.

The workflow intentionally uses only the public Python SDK. It creates a small
hard-surface asset, assigns a textured PBR material, adds a non-destructive
modifier, keys a deformation, renders a frame, saves a command log, and then
exercises the recovery paths an automation agent should handle explicitly.

Run from the checkout or from an extracted development package::

    python examples/agent_workflow.py --binary target/release/ezee.exe \
        --output artifacts/agent-workflow.ezee
"""
from __future__ import annotations

import argparse
import json
from pathlib import Path
import subprocess
import sys
from typing import Any

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "python"))
from ezee import Client, EzeeError  # noqa: E402


def _render_settings() -> dict[str, Any]:
    return {
        "camera": {
            "position": [4.0, -5.0, 3.0],
            "target": [0.0, 0.0, 0.4],
            "up": [0.0, 0.0, 1.0],
            "fov_degrees": 50.0,
        },
        "lights": [{
            "name": "Key",
            "position": [3.0, -4.0, 6.0],
            "color": [1.0, 0.92, 0.82],
            "intensity": 90.0,
        }],
        "environment": [0.02, 0.03, 0.05],
        "width": 96,
        "height": 64,
        "samples": 2,
        "max_bounces": 1,
        "seed": 17,
    }


def _error_code(operation: str, callback: Any) -> str:
    try:
        callback()
    except EzeeError as error:
        return error.code
    raise AssertionError(f"{operation} unexpectedly succeeded")


def run_workflow(binary: str | Path, output: str | Path) -> dict[str, Any]:
    """Run the workflow and return a stable, JSON-serializable summary."""
    binary = Path(binary).resolve()
    output = Path(output).resolve()
    output.parent.mkdir(parents=True, exist_ok=True)
    render_path = output.with_suffix(".png")
    log_path = output.with_suffix(".command-log.json")
    replay_path = output.with_name(output.stem + "-replayed.ezee")
    cancelled_path = output.with_name(output.stem + "-cancelled.png")

    with Client(binary) as app:
        compatibility = app.compatibility()
        assert compatibility["project"]["current_schema_version"] >= 1
        assert compatibility["command_registry"]["supported_command_version_min"] == 1
        cube = app.create_cube("Agent workflow prop", 2.0)
        inset_faces = app.inset(cube, [10], 0.2)
        app.extrude(cube, inset_faces, 0.65)
        # Keep the non-destructive modifier example on a separate primitive:
        # the intentionally bounded all-edge bevel evaluator rejects the
        # concave source produced by the cap extrusion above.
        bevel_cube = app.create_cube("Rounded base", 1.2)
        bevel_id = app.add_bevel(bevel_cube, 0.08, segments=3, profile=0.5)

        app.create_material({
            "name": "Workflow paint",
            "base_color": [0.03, 0.28, 0.38, 1.0],
            "metallic": 0.35,
            "roughness": 0.3,
            "base_color_texture": {
                "path": "textures/missing-agent-workflow.png",
                "color_space": "srgb",
            },
        })
        app.assign_material(cube, "Workflow paint")
        app.uv_box_project(cube, tiles_per_meter=1.0)

        # Deformation and transform animation remain editable in the saved
        # project and are evaluated at the rendered frame.
        vertex = max(app.object(cube)["mesh"]["vertices"], key=lambda item: item["id"])
        shape_key = app.add_shape_key(cube, "Lift corner")
        target = list(vertex["position"])
        target[2] += 0.35
        app.set_shape_key_vertices(cube, shape_key, [{
            "vertex_id": vertex["id"], "position": target,
        }])
        app.set_shape_key_keyframe(cube, shape_key, 0.0, 0.0)
        app.set_shape_key_keyframe(cube, shape_key, 12.0, 1.0)
        transform = {
            "translation": [1.0, 0.0, 0.4],
            "rotation_degrees": [0.0, 25.0, 0.0],
            "scale": [1.1, 1.1, 1.1],
        }
        app.set_transform_keyframe(cube, 0.0, {
            "translation": [0.0, 0.0, 0.0],
            "rotation_degrees": [0.0, 0.0, 0.0],
            "scale": [1.0, 1.0, 1.0],
        })
        app.set_transform_keyframe(cube, 12.0, transform)
        app.set_frame(6.0)

        before_dry_run = app.inspect()
        dry_run = app.batch([{
            "command": "modifier.add_bevel",
            "args": {"object_id": bevel_cube, "name": "Preview only", "width": 0.02,
                     "segments": 1, "profile": 0.5},
        }], dry_run=True)
        assert app.inspect()["digest"] == before_dry_run["digest"]

        # These are deliberate failures. Agents should inspect the returned
        # code and recover by rediscovering state, rather than blindly retrying.
        invalid_modifier = _error_code(
            "invalid modifier", lambda: app.add_bevel(bevel_cube, 100.0))
        stale_revision = max(0, app.revision - 1)
        stale_write = _error_code("stale revision", lambda: app.request(
            "command.execute", {
                "project_id": app.project_id,
                "expected_revision": stale_revision,
                "commands": [{
                    "command": "scene.create_cube",
                    "args": {"name": "Stale write", "size": 1.0},
                }],
            }))
        assert app.inspect()["digest"] == before_dry_run["digest"]

        app.set_render_settings(_render_settings())
        app.save(output)
        missing_assets = app.assets()
        render = app.render(render_path, frame=6.0, overwrite=True)
        app.save_command_log(log_path, overwrite=True)

        # Start a deliberately oversized render, cancel it immediately, and
        # verify no partial artifact is exposed to the agent.
        cancelled = app.render_start(
            cancelled_path,
            settings={"width": 2048, "height": 2048, "samples": 2,
                      "max_bounces": 0, "seed": 19},
        )
        app.cancel_render(cancelled["job_id"])
        cancelled_status = app.wait_render(cancelled["job_id"], timeout=20.0)
        if cancelled_status["state"] == "cancelled":
            assert not cancelled_path.exists()
        else:
            # A very fast machine may finish before the cancellation request
            # reaches the worker. Record the race without treating it as a
            # successful cancellation.
            assert cancelled_status["state"] == "completed"

        digest = app.inspect()["digest"]
        summary = {
            "project": str(output),
            "render": str(render_path),
            "command_log": str(log_path),
            "object_id": cube,
            "bevel_modifier_id": bevel_id,
            "frame": 6.0,
            "digest": digest,
            "mesh": app.evaluate(cube)["stats"],
            "dry_run_revision": dry_run["revision"],
            "compatibility": {
                "application_version": compatibility["application_version"],
                "project_schema_version": compatibility["project"]["current_schema_version"],
                "command_registry_version": compatibility["command_registry"]["version"],
                "command_log_version": compatibility["command_log"]["version"],
            },
            "missing_assets": sum(
                1 for asset in missing_assets.get("assets", [])
                if asset.get("status") == "missing"
            ),
            "failure_recovery": {
                "invalid_modifier": invalid_modifier,
                "stale_revision": stale_write,
                "render_cancel": cancelled_status["state"],
            },
        }

    # Replay is intentionally performed after the client closes, matching a
    # separate agent process and proving that the exported journal is enough
    # to reconstruct the final scene.
    subprocess.run(
        [str(binary), "replay", str(log_path), str(replay_path)],
        check=True, capture_output=True, text=True, timeout=30,
    )
    with Client(binary, project=replay_path) as replayed:
        assert replayed.inspect()["digest"] == summary["digest"]
    summary["replayed_project"] = str(replay_path)
    return summary


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default="target/debug/ezee.exe"
                        if sys.platform == "win32" else "target/debug/ezee")
    parser.add_argument("--output", type=Path,
                        default=Path("artifacts/agent-workflow.ezee"))
    args = parser.parse_args()
    print(json.dumps(run_workflow(args.binary, args.output), indent=2, sort_keys=True))


if __name__ == "__main__":
    main()
