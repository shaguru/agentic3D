"""Create the basic primitive set and save a portable modeling starter file."""
from __future__ import annotations

import argparse
import json
from pathlib import Path

from ezee import Client


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", default="target/debug/ezee.exe")
    parser.add_argument("--output", type=Path, default=Path("artifacts/primitives-model.ezee"))
    parser.add_argument("--overwrite", action="store_true")
    args = parser.parse_args()
    image = args.output.with_suffix(".png")
    journal = args.output.with_suffix(".command-log.json")
    base = args.output.with_name(args.output.stem + "-base.ezee")
    if any(path.exists() for path in (args.output, image, journal, base)) and not args.overwrite:
        parser.error("output exists; use --overwrite to replace this example")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with Client(args.binary) as app:
        floor = app.create_plane("Floor", width=8.0, length=5.0,
                                segments_x=4, segments_y=3)
        cylinder = app.create_cylinder("Cylinder", radius=.65, depth=2.5,
                                      segments=24, height_segments=3)
        sphere = app.create_uv_sphere("Sphere", radius=.9, segments=24, rings=12)
        for obj, position, color, metallic in (
            (floor, [0, 0, -1.25], [.045, .055, .075, 1], .05),
            (cylinder, [-1.35, 0, 0], [.035, .24, .38, 1], .35),
            (sphere, [1.35, 0, -.35], [.6, .12, .035, 1], .2),
        ):
            obj.transform({"translation": position, "rotation_degrees": [0, 0, 0],
                           "scale": [1, 1, 1]})
            material = obj.inspect()["name"] + " paint"
            app.create_material({"name": material, "base_color": color,
                                 "metallic": metallic, "roughness": .4})
            app.assign_material(obj, material)
        settings = app.inspect()["render_settings"]
        settings.update(width=640, height=480, samples=8, seed=42)
        app.set_render_settings(settings)
        app.save(args.output)
        digest = app.inspect()["digest"]
        log = app.command_log()
        app.save_command_log(journal, overwrite=args.overwrite)
        base.write_text(json.dumps(log["base"], indent=2), encoding="utf-8")
        with Client(args.binary, project=base) as replay:
            replay.replay_command_log(log)
            assert replay.inspect()["digest"] == digest
        with Client(args.binary, project=args.output) as reopened:
            assert reopened.inspect()["digest"] == digest
            reopened.render(image, overwrite=args.overwrite)
        print({"project": str(args.output), "render": str(image),
               "floor_id": floor.id, "digest": digest})


if __name__ == "__main__":
    main()
