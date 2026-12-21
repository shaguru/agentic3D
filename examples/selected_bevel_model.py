"""Build, save/reopen, and render connected-edge and adjacent-vertex chamfers."""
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
    parser.add_argument("--output", type=Path, default=Path("artifacts/selected-bevel-model.ezee"))
    parser.add_argument("--overwrite", action="store_true")
    args = parser.parse_args()
    project = args.output.resolve()
    render = project.with_suffix(".png")
    if not args.overwrite and (project.exists() or render.exists()):
        parser.error("output exists; choose a new --output or pass --overwrite")
    project.parent.mkdir(parents=True, exist_ok=True)

    with Client(args.binary) as app:
        connected = app.create_cube("Connected edge miter")
        corners = app.create_cube("Adjacent vertex cuts")
        for obj in [connected, corners]:
            app.uv_box_project(obj)
        app.bevel_edges(connected, [{"from": 2, "to": 6}, {"from": 5, "to": 6}, {"from": 6, "to": 7}], width=0.3)
        app.bevel_vertices(corners, [2, 6], width=0.35)
        for obj, position, name, color in [
            (connected, [-1.6, 0.0, 0.0], "Ocean", [0.04, 0.3, 0.42, 1.0]),
            (corners, [1.6, 0.0, 0.0], "Copper", [0.55, 0.22, 0.07, 1.0]),
        ]:
            app.command("scene.transform", object_id=obj, transform={
                "translation": position, "rotation_degrees": [0.0, 0.0, 0.0], "scale": [1.0, 1.0, 1.0],
            })
            app.create_material({"name": name, "base_color": color, "metallic": 0.3, "roughness": 0.35})
            app.assign_material(obj, name)
        settings = app.inspect()["render_settings"]
        settings.update({"width": 800, "height": 480, "samples": 16, "seed": 42})
        settings["camera"].update({"position": [6.0, -10.0, 7.0], "target": [0.0, 0.0, 0.0]})
        app.set_render_settings(settings)
        for obj, faces in [(connected, 10), (corners, 8)]:
            stats = app.evaluate(obj)["stats"]
            assert stats["faces"] == faces and stats["boundary_edges"] == 0
        digest = app.inspect()["digest"]
        app.save(project)

    with Client(args.binary, project=project) as app:
        assert app.inspect()["digest"] == digest
        metadata = app.render(render, overwrite=args.overwrite)
        print(json.dumps({"project": str(project), "digest": digest, "render": metadata}, indent=2))


if __name__ == "__main__":
    main()
