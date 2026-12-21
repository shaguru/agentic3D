"""Compare flatter, circular, and fuller profiles; save/reopen and CPU-render."""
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
    parser.add_argument("--output", type=Path, default=Path("artifacts/rounded-bevel-model.ezee"))
    parser.add_argument("--overwrite", action="store_true")
    args = parser.parse_args()
    project = args.output.resolve()
    render = project.with_suffix(".png")
    if not args.overwrite and (project.exists() or render.exists()):
        parser.error("output exists; choose a new --output or pass --overwrite")
    project.parent.mkdir(parents=True, exist_ok=True)
    objects = []
    with Client(args.binary) as app:
        for x, profile, name, color in [
            (-2.7, .2, "Flatter", [.48, .19, .06, 1.0]),
            (0.0, .5, "Circular", [.035, .3, .38, 1.0]),
            (2.7, .8, "Fuller", [.25, .1, .38, 1.0]),
        ]:
            obj = app.create_cube(name)
            objects.append(obj)
            app.uv_box_project(obj)
            app.add_bevel(obj, .35, name=f"Profile {profile}", segments=8, profile=profile)
            assert len(app.object(obj)["mesh"]["vertices"]) == 8
            assert app.evaluate(obj)["stats"]["boundary_edges"] == 0
            app.command("scene.transform", object_id=obj, transform={
                "translation": [x, 0.0, 0.0], "rotation_degrees": [0.0, 0.0, 0.0],
                "scale": [1.0, 1.0, 1.0],
            })
            app.create_material({"name": name, "base_color": color, "metallic": .15, "roughness": .5})
            app.assign_material(obj, name)
        settings = app.inspect()["render_settings"]
        settings.update({"width": 640, "height": 360, "samples": 8, "seed": 42})
        settings["camera"].update({"position": [5.0, -12.0, 8.0], "target": [0.0, 0.0, 0.0], "fov_degrees": 25.0})
        app.set_render_settings(settings)
        digest = app.inspect()["digest"]
        app.save(project)
    with Client(args.binary, project=project, timeout=180) as app:
        assert app.inspect()["digest"] == digest
        for obj in objects:
            assert app.evaluate(obj)["stats"]["boundary_edges"] == 0
        metadata = app.render(render, overwrite=args.overwrite)
        print(json.dumps({"project": str(project), "digest": digest, "render": metadata}, indent=2))


if __name__ == "__main__":
    main()
