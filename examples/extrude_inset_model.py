"""Build a region-inset panel and individually extruded cube, then verify replay."""
from __future__ import annotations

import argparse
import json
from pathlib import Path

from ezee import Client


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default="target/debug/ezee.exe")
    parser.add_argument("--output", type=Path, default=Path("artifacts/extrude-inset-model.ezee"))
    parser.add_argument("--overwrite", action="store_true")
    args = parser.parse_args()
    source = args.output.with_name(args.output.stem + "-source.ezee")
    image = args.output.with_suffix(".png")
    journal = args.output.with_suffix(".command-log.json")
    base = args.output.with_name(args.output.stem + "-base.ezee")
    if not args.overwrite and any(p.exists() for p in (source, args.output, image, journal, base)):
        parser.error("output exists; use --overwrite to replace this example")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with Client(args.binary) as app:
        panel = app.create_plane("Region inset panel", width=2.8, length=2.0,
                                 segments_x=2, segments_y=2)
        cube = app.create_cube("Individual face extrusion", size=1.5)
        for obj, position, color in (
            (panel, [-1.8, 0, -.4], [.035, .28, .4, 1]),
            (cube, [1.2, 0, 0], [.55, .16, .055, 1]),
        ):
            obj.transform({"translation": position, "rotation_degrees": [0, 0, 0],
                           "scale": [1, 1, 1]})
            material = obj.inspect()["name"] + " paint"
            app.create_material({"name": material, "base_color": color,
                                 "metallic": .3, "roughness": .4})
            obj.assign_material(material)
        app.uv_box_project(cube)
        panel_faces = [face["id"] for face in panel.inspect()["mesh"]["faces"]]
        app.select_faces(panel, panel_faces)
        app.save(source)
        caps = panel.inset(panel_faces, .2, percentage=True, individual=False)
        panel.extrude(caps, .5, direction=[.2, 0, 1])
        mesh = cube.inspect()["mesh"]
        positions = {vertex["id"]: vertex["position"] for vertex in mesh["vertices"]}
        cube_faces = [face["id"] for face in mesh["faces"]
                      if all(positions[v][2] > 0 for v in face["vertices"])
                      or all(positions[v][0] > 0 for v in face["vertices"])]
        caps = cube.extrude(cube_faces, .3, individual=True)
        cube.inset(caps, .25, percentage=True)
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
            reopened.render(image, overwrite=args.overwrite)
            assert reopened.inspect()["digest"] == digest
        print({"project": str(args.output), "source": str(source),
               "render": str(image), "digest": digest})


if __name__ == "__main__":
    main()
