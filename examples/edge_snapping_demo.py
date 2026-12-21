"""Create a starter scene for manually snapping a Move pivot to an edge interior.

The real Rust CLI creates the scene through the Python SDK. This verifies the
equivalent transform, history, save/reopen and journal replay. Actual pointer
acquisition is tested separately by the native --smoke-edge-snapping workflow.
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


def run_example(binary: str, output: Path, *, overwrite: bool = False,
                no_render: bool = False) -> dict:
    output = Path(output)
    if output.suffix.lower() != ".ezee":
        raise ValueError("--output must end in .ezee")
    image = output.with_suffix(".png")
    report_path = output.with_suffix(".edge-snapping.json")
    outputs = [output, report_path] + ([] if no_render else [image])
    if not overwrite and any(path.exists() for path in outputs):
        raise FileExistsError("an output exists; choose another path or use --overwrite")
    output.parent.mkdir(parents=True, exist_ok=True)

    target_center = [3.5, 0, 0]
    expected_translation = [3, 0, 0]
    with Client(binary) as app:
        for name, color in [("Move source blue", [.035, .25, .55, 1]),
                            ("Edge target orange", [.8, .2, .025, 1])]:
            app.create_material({"name": name, "base_color": color,
                                 "metallic": .1, "roughness": .42})
        source = app.create_cube("MOVE THIS: blue cube pivot at (0, 0, 0)", 2)
        source.assign_material("Move source blue")
        # The long left boundary is canonical edge 1–3, from (3,-2,0)
        # to (3,2,0). Its interior midpoint is directly on the moving X axis.
        target = app.create_plane(
            "SNAP HERE: orange left edge midpoint at (3, 0, 0)",
            width=1, length=4, segments_x=1, segments_y=1)
        target.assign_material("Edge target orange")
        target.transform(pose(target_center))
        source.select()
        settings = app.inspect()["render_settings"]
        settings.update(width=320, height=240, samples=8, max_bounces=2, seed=42)
        settings["camera"].update(position=[8, -11, 7], target=[1.8, 0, 0],
                                  fov_degrees=38)
        app.set_render_settings(settings)

        initial = app.inspect()
        target_data = target.inspect()
        vertices = {vertex["id"]: vertex["position"]
                    for vertex in target_data["mesh"]["vertices"]}
        ends = [vertex_id for vertex_id, point in vertices.items() if point[0] == -.5]
        assert len(ends) == 2
        edge = {"from": min(ends), "to": max(ends)}
        assert edge == {"from": 1, "to": 3}
        world = [[coordinate + offset for coordinate, offset in zip(vertices[id_], target_center)]
                 for id_ in [edge["from"], edge["to"]]]
        midpoint = [(a + b) * .5 for a, b in zip(*world)]
        assert world == [[3, -2, 0], [3, 2, 0]]
        assert midpoint == expected_translation
        assert initial["object_count"] == 2
        assert initial["selection"]["active_object"] == int(source)

        # Verify the command equivalent, then save the useful unsnapped starter
        # layout. No command here claims to drive the native pointer snapper.
        digest = initial["digest"]
        source.transform(pose(expected_translation))
        moved = app.inspect()["digest"]
        assert source.inspect()["transform"]["translation"] == expected_translation
        assert moved != digest
        app.undo()
        assert app.inspect()["digest"] == digest
        app.redo()
        assert app.inspect()["digest"] == moved
        app.undo()
        assert app.inspect()["digest"] == digest
        assert target.inspect() == target_data

        log = app.command_log()
        with tempfile.TemporaryDirectory(prefix="ezee-edge-demo-") as directory:
            base = Path(directory) / "base.ezee"
            base.write_text(json.dumps(log["base"]), encoding="utf-8")
            with Client(binary, project=base) as replay:
                replay.replay_command_log(log)
                assert replay.inspect()["digest"] == digest

        app.save(output)
        with Client(binary, project=output) as reopened:
            assert reopened.inspect()["digest"] == digest
            assert reopened.inspect()["selection"]["active_object"] == int(source)
            assert reopened.object(source)["transform"]["translation"] == [0, 0, 0]
            assert reopened.object(target)["transform"]["translation"] == target_center
            rendered = None if no_render else reopened.render(image, overwrite=overwrite)

    report = {
        "project": str(output), "image": None if no_render else str(image),
        "report": str(report_path), "digest": digest,
        "source_object_id": int(source), "source_pivot_world": [0, 0, 0],
        "source_size_meters": 2, "target_object_id": int(target),
        "target_edge": edge, "target_edge_world": world,
        "target_edge_parameter": .5, "target_edge_midpoint_world": midpoint,
        "expected_move_translation": expected_translation,
        "anchor": "The moving gizmo pivot",
        "saved_initial_state": True, "undo_redo_verified": True,
        "in_memory_journal_replay_verified": True, "save_reopen_verified": True,
        "native_pointer_snap_claim": False,
        "instructions": [
            "Open the project; the blue MOVE THIS cube is already selected.",
            "Choose Move: W in 3ds Max/Maya/EZEE, G in Blender.",
            "Enable Edge snap, and turn Vertex snap off for this exercise.",
            "Use Snap settings to choose a 12-pixel edge radius. Home frames both objects.",
            "Keep the orange plane's long left boundary visible; its midpoint is (3, 0, 0).",
            "Drag the blue cube's X shaft until the moving pivot approaches that edge interior.",
            "An orange ring/tangent marks the acquired source point; the square/link shows the constrained destination.",
            "Release to reach translation (3, 0, 0). Try Escape during a drag, then Undo/Redo after release.",
            "Snap toggles and radii persist on this device; the project saves geometry/materials/selection.",
            "Native priority is vertex, edge, world grid, then increment/free movement.",
        ],
        "render": rendered,
    }
    report_path.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    return report


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default=str(ROOT / "target" / "debug" /
                        ("ezee.exe" if sys.platform == "win32" else "ezee")))
    parser.add_argument("--output", type=Path,
                        default=Path("artifacts/edge-snapping-model.ezee"))
    parser.add_argument("--overwrite", action="store_true")
    parser.add_argument("--no-render", action="store_true")
    args = parser.parse_args()
    print(json.dumps(run_example(args.binary, args.output,
                                overwrite=args.overwrite, no_render=args.no_render), indent=2))


if __name__ == "__main__":
    main()
