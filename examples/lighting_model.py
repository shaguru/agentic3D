"""Build a three-light PBR scene for comparing viewport and CPU lighting."""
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
    parser.add_argument("--output", type=Path, default=Path("artifacts/lighting-model.ezee"))
    parser.add_argument("--overwrite", action="store_true")
    args = parser.parse_args()
    project = args.output.resolve()
    render = project.with_suffix(".png")
    if not args.overwrite and (project.exists() or render.exists()):
        parser.error("output exists; choose a new --output or pass --overwrite")
    project.parent.mkdir(parents=True, exist_ok=True)
    with Client(args.binary, timeout=180) as app:
        for x, name, metallic, roughness in [
            (-1.4, "Rough ceramic", 0.0, 0.65),
            (1.4, "Brushed metal", 0.85, 0.25),
        ]:
            obj = app.create_cube(name)
            app.add_bevel(obj, 0.15, segments=5)
            app.command("scene.transform", object_id=obj, transform={
                "translation": [x, 0.0, 1.0], "rotation_degrees": [0.0, 0.0, 0.0],
                "scale": [1.0, 1.0, 1.0],
            })
            app.create_material({"name": name, "base_color": [0.35, 0.35, 0.35, 1.0],
                                 "metallic": metallic, "roughness": roughness})
            app.assign_material(obj, name)
        floor = app.create_cube("Floor")
        app.command("scene.transform", object_id=floor, transform={
            "translation": [0.0, 0.0, -0.15], "rotation_degrees": [0.0, 0.0, 0.0],
            "scale": [5.0, 4.0, 0.15],
        })
        app.create_material({"name": "Floor", "base_color": [0.16, 0.16, 0.16, 1.0],
                             "metallic": 0.0, "roughness": 0.8})
        app.assign_material(floor, "Floor")
        settings = app.inspect()["render_settings"]
        settings.update({"width": 640, "height": 360, "samples": 8,
                         "max_bounces": 1, "seed": 42, "environment": [0.015, 0.015, 0.02],
                         "lights": [
                             {"name": "Warm key", "position": [-4.0, -4.0, 6.0],
                              "color": [1.0, 0.35, 0.12], "intensity": 130.0},
                             {"name": "Blue fill", "position": [4.0, -2.0, 4.0],
                              "color": [0.1, 0.35, 1.0], "intensity": 100.0},
                             {"name": "Neutral rim", "position": [0.0, 4.0, 5.0],
                              "color": [0.7, 0.85, 1.0], "intensity": 160.0},
                         ]})
        settings["camera"].update({"position": [6.0, -10.0, 7.0],
                                    "target": [0.0, 0.0, 0.8], "fov_degrees": 45.0})
        app.set_render_settings(settings)
        saved_lights = app.inspect()["render_settings"]["lights"]
        app.command("scene.clear_selection")
        digest = app.inspect()["digest"]
        app.save(project)
    with Client(args.binary, project=project, timeout=180) as app:
        assert app.inspect()["digest"] == digest
        assert app.inspect()["render_settings"]["lights"] == saved_lights
        metadata = app.render(render, overwrite=args.overwrite)
        print(json.dumps({"project": str(project), "digest": digest,
                          "render": metadata, "lights": len(settings["lights"])}, indent=2))


if __name__ == "__main__":
    main()
