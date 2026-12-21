"""Build masked edge/vertex modifiers, save/reopen them, and CPU-render."""
from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "python"))
from ezee import Client  # noqa: E402


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default="target/debug/ezee.exe" if sys.platform == "win32" else "target/debug/ezee")
    parser.add_argument("--output", type=Path, default=Path("artifacts/modifier-masks-model.ezee"))
    parser.add_argument("--overwrite", action="store_true")
    args = parser.parse_args()
    project = args.output.resolve()
    render = project.with_suffix(".png")
    if not args.overwrite and (project.exists() or render.exists()):
        parser.error("output exists; choose a new --output or pass --overwrite")
    project.parent.mkdir(parents=True, exist_ok=True)

    with Client(args.binary) as app:
        edges = app.create_cube("Rounded edge mask")
        app.uv_box_project(edges)
        app.add_bevel(edges, .35, segments=8, edge_mask=[
            {"from": 2, "to": 6}, {"from": 5, "to": 6}, {"from": 6, "to": 7}])
        corners = app.create_cube("Adjacent corner mask")
        app.uv_box_project(corners)
        app.add_bevel(corners, .45, vertex_mask=[2, 6])
        for obj, x, name, color in [
            (edges, -1.5, "Teal", [.035, .3, .38, 1.0]),
            (corners, 1.5, "Copper", [.48, .19, .06, 1.0]),
        ]:
            app.command("scene.transform", object_id=obj, transform={
                "translation": [x, 0.0, 0.0], "rotation_degrees": [0.0, 0.0, 0.0],
                "scale": [1.0, 1.0, 1.0]})
            app.create_material({"name": name, "base_color": color, "metallic": .15, "roughness": .5})
            app.assign_material(obj, name)
            assert len(app.object(obj)["mesh"]["vertices"]) == 8
            assert app.evaluate(obj)["stats"]["boundary_edges"] == 0
        evaluations = {obj: app.evaluate(obj) for obj in (edges, corners)}
        settings = app.inspect()["render_settings"]
        settings.update({"width": 640, "height": 360, "samples": 8, "seed": 42})
        settings["camera"].update({"position": [5.0, -12.0, 8.0], "target": [0.0, 0.0, 0.0], "fov_degrees": 25.0})
        app.set_render_settings(settings)
        app.save(project)
        digest = app.inspect()["digest"]
    with Client(args.binary, project=project, timeout=180) as app:
        assert app.inspect()["digest"] == digest
        for obj, evaluation in evaluations.items():
            assert app.evaluate(obj) == evaluation
        metadata = app.render(render, overwrite=args.overwrite)
        print(json.dumps({"project": str(project), "digest": digest, "render": metadata}, indent=2))


if __name__ == "__main__":
    main()
