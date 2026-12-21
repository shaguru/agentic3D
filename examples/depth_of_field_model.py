"""Render identical camera poses through a pinhole and a focused thin lens."""
from __future__ import annotations
import argparse
import json
import math
from pathlib import Path
from ezee import Client


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", default="target/debug/ezee.exe")
    parser.add_argument("--output", type=Path, default=Path("artifacts/depth-of-field-model.ezee"))
    parser.add_argument("--overwrite", action="store_true")
    args = parser.parse_args()
    focused = args.output.with_suffix(".png")
    pinhole = args.output.with_name(args.output.stem + "-pinhole.png")
    if not args.overwrite and any(path.exists() for path in [args.output, focused, pinhole]):
        parser.error("output exists; use --overwrite to replace this example")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with Client(args.binary) as app:
        for name, position, color in [
            ("Near gold", [-2.0, -2.5, 0.7], [0.8, 0.35, 0.03, 1]),
            ("Focus teal", [0.0, 0.0, 0.7], [0.02, 0.5, 0.45, 1]),
            ("Far coral", [2.0, 3.5, 0.7], [0.7, 0.08, 0.04, 1]),
        ]:
            cube = app.create_cube(name, size=1.4)
            app.command("scene.transform", object_id=int(cube), transform={
                "translation": position, "rotation_degrees": [0, 0, 0], "scale": [1, 1, 1]})
            app.create_material({"name": name, "base_color": color, "roughness": 0.35, "metallic": 0.1})
            app.assign_material(cube, name)
        settings = app.inspect()["render_settings"]
        settings.update(width=400, height=280, samples=48, max_bounces=2, seed=42)
        settings["camera"].update(position=[0, -10, 3], target=[0, 0, 0.7], up=[0, 0, 1],
                                  fov_degrees=45, aperture_radius=0.35,
                                  focus_distance=math.sqrt(100 + 2.3 ** 2))
        app.set_render_settings(settings)
        authored_camera = app.inspect()["render_settings"]["camera"]
        app.save(args.output)
        digest = app.inspect()["digest"]
        focused_report = app.render(focused, overwrite=args.overwrite)
        pinhole_settings = json.loads(json.dumps(settings))
        pinhole_settings["camera"]["aperture_radius"] = 0
        pinhole_report = app.render(pinhole, settings=pinhole_settings, overwrite=args.overwrite)
        assert focused_report["digest"] != pinhole_report["digest"]
        assert app.inspect()["digest"] == digest
        with Client(args.binary, project=args.output) as opened:
            assert opened.inspect()["digest"] == digest
            assert opened.inspect()["render_settings"]["camera"] == authored_camera
    print(json.dumps({"project": str(args.output), "digest": digest,
                      "focused": focused_report, "pinhole": pinhole_report}, indent=2))


if __name__ == "__main__":
    main()
