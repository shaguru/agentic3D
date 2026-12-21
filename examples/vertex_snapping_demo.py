"""Create a saved two-cube scene for manually testing Move vertex snapping.

Run directly from the checkout; the Python SDK drives the real Rust CLI.
The example verifies the equivalent transform/history/replay contract. Native
pointer snapping itself is verified by --smoke-vertex-snapping, separately.
"""
from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "python"))
from ezee import Client  # noqa: E402


def pose(position: list[float]) -> dict:
    return {"translation": position, "rotation_degrees": [0, 0, 0],
            "scale": [1, 1, 1]}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default=str(ROOT / "target" / "debug" /
                        ("ezee.exe" if sys.platform == "win32" else "ezee")))
    parser.add_argument("--output", type=Path,
                        default=Path("artifacts/vertex-snapping-model.ezee"))
    parser.add_argument("--overwrite", action="store_true")
    parser.add_argument("--no-render", action="store_true",
                        help="Skip the optional 320 x 240 layout PNG")
    args = parser.parse_args()
    if args.output.suffix.lower() != ".ezee":
        parser.error("--output must end in .ezee")
    image = args.output.with_suffix(".png")
    report_path = args.output.with_suffix(".vertex-snapping.json")
    outputs = [args.output, report_path] + ([] if args.no_render else [image])
    if not args.overwrite and any(path.exists() for path in outputs):
        parser.error("output exists; use --overwrite to replace this example")
    args.output.parent.mkdir(parents=True, exist_ok=True)

    with Client(args.binary) as app:
        for name, color in [("Move source blue", [.035, .25, .55, 1]),
                            ("Snap target orange", [.75, .2, .025, 1])]:
            app.create_material({"name": name, "base_color": color,
                                 "metallic": .1, "roughness": .42})
        source = app.create_cube("MOVE THIS: blue cube pivot starts at (0, 0, 0)", 2)
        source.assign_material("Move source blue")
        source.transform(pose([0, 0, 0]))
        target = app.create_cube("SNAP TO THIS: orange cube corner at (3, 0, 0)", 2)
        target.assign_material("Snap target orange")
        target.transform(pose([4, 1, 1]))
        source.select()

        settings = app.inspect()["render_settings"]
        settings.update(width=320, height=240, samples=8, max_bounces=2, seed=42)
        settings["camera"].update(position=[7, -12, 8], target=[2, .5, .5],
                                  fov_degrees=38)
        app.set_render_settings(settings)
        initial = app.inspect()
        assert initial["object_count"] == 2
        assert initial["selection"]["active_object"] == int(source)
        target_data = target.inspect()
        corner = next(vertex for vertex in target_data["mesh"]["vertices"]
                      if vertex["position"] == [-1, -1, -1])
        target_world = [value + offset for value, offset in
                        zip(corner["position"], [4, 1, 1])]
        assert target_world == [3, 0, 0]

        # The blue cube's pivot follows its +X constraint to this exact source
        # corner. Return to the initial pose so opening the demo is useful.
        digest = initial["digest"]
        source.transform(pose(target_world))
        transformed = app.inspect()["digest"]
        assert transformed != digest
        assert source.inspect()["transform"]["translation"] == target_world
        app.undo()
        assert app.inspect()["digest"] == digest
        app.redo()
        assert app.inspect()["digest"] == transformed
        app.undo()
        assert app.inspect()["digest"] == digest
        assert source.inspect()["transform"]["translation"] == [0, 0, 0]
        assert target.inspect() == target_data

        # Replay in a temporary base session; the deliverable intentionally
        # adds no extra command-log/base files to the packaged journal set.
        log = app.command_log()
        with tempfile.TemporaryDirectory(prefix="ezee-vertex-demo-") as directory:
            base = Path(directory) / "base.ezee"
            base.write_text(json.dumps(log["base"]), encoding="utf-8")
            with Client(args.binary, project=base) as replay:
                replay.replay_command_log(log)
                assert replay.inspect()["digest"] == digest

        app.save(args.output)
        with Client(args.binary, project=args.output) as reopened:
            saved = reopened.inspect()
            assert saved["digest"] == digest
            assert saved["selection"]["active_object"] == int(source)
            assert reopened.object(source)["transform"]["translation"] == [0, 0, 0]
            assert reopened.object(target)["transform"]["translation"] == [4, 1, 1]
            rendered = None if args.no_render else reopened.render(
                image, overwrite=args.overwrite)

    report = {
        "project": str(args.output), "image": None if args.no_render else str(image),
        "report": str(report_path), "digest": digest,
        "source_object_id": int(source), "source_pivot_world": [0, 0, 0],
        "source_size_meters": 2, "target_object_id": int(target),
        "target_vertex_id": corner["id"], "target_vertex_world": target_world,
        "target_center_world": [4, 1, 1], "target_size_meters": 2,
        "expected_move_translation": [3, 0, 0],
        "anchor": "The moving gizmo pivot, not a moving mesh vertex",
        "saved_initial_state": True, "undo_redo_verified": True,
        "in_memory_journal_replay_verified": True, "save_reopen_verified": True,
        "native_pointer_snap_claim": False,
        "instructions": [
            "Open the project and select the blue MOVE THIS cube (already selected).",
            "Choose Move: W in 3ds Max/Maya/EZEE, G in Blender.",
            "Enable Vertex snap; its default radius is 12 logical UI pixels.",
            "Frame both cubes. Keep a view where the orange corner (3, 0, 0) is visible.",
            "Drag the blue cube's X shaft until its moving gizmo pivot approaches that corner.",
            "A yellow target ring and constrained witness appear during acquisition.",
            "Release: the blue object's translation should be (3, 0, 0). Undo restores the starter layout.",
            "The scene saves geometry/materials/selection; the Move tool and Vertex snap toggle are session settings.",
        ],
        "render": rendered,
    }
    report_path.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
