"""Compare patch/sharp miters and clamped widths, then verify project replay."""
from __future__ import annotations

import argparse
import json
from pathlib import Path

from ezee import Client


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default="target/debug/ezee.exe")
    parser.add_argument("--output", type=Path, default=Path("artifacts/bevel-options-model.ezee"))
    parser.add_argument("--overwrite", action="store_true")
    args = parser.parse_args()
    image = args.output.with_suffix(".png")
    source = args.output.with_name(args.output.stem + "-source.ezee")
    base = args.output.with_name(args.output.stem + "-base.ezee")
    journal = args.output.with_suffix(".command-log.json")
    if not args.overwrite and any(p.exists() for p in (args.output, image, source, base, journal)):
        parser.error("output exists; use --overwrite to replace this example")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    corner = [{"from": 2, "to": 6}, {"from": 5, "to": 6}, {"from": 6, "to": 7}]
    with Client(args.binary) as app:
        objects = []
        for x, name, color in [
            (-2.7, "Patch corner", [.035, .30, .38, 1.0]),
            (0.0, "Sharp corner", [.48, .19, .06, 1.0]),
            (2.7, "Clamped width", [.25, .10, .38, 1.0]),
        ]:
            cube = app.create_cube(name, size=2.0)
            app.uv_box_project(cube)
            cube.transform({"translation": [x, 0, 0], "rotation_degrees": [0, 0, 0],
                            "scale": [1, 1, 1]})
            app.create_material({"name": name, "base_color": color,
                                 "metallic": .15, "roughness": .4})
            cube.assign_material(name)
            objects.append(cube)
        settings = app.inspect()["render_settings"]
        settings.update(width=960, height=480, samples=8, seed=42)
        settings["camera"].update(position=[5, -13, 8], target=[0, 0, 0], fov_degrees=30)
        app.set_render_settings(settings)
        objects[0].select_edges(corner)
        app.save(source)
        reports = []
        for cube, miter, width, clamp in [
            (objects[0], "patch", .35, False),
            (objects[1], "sharp", .35, False),
            (objects[2], "auto", 2.0, True),
        ]:
            report = app.command("mesh.bevel_edges_options", object_id=int(cube), edges=corner,
                                 width=width, segments=6, profile=.5,
                                 miter=miter, clamp_overlap=clamp)
            reports.append({key: report[key] for key in
                            ("requested_width", "effective_width", "clamped")})
            assert cube.evaluate()["stats"]["boundary_edges"] == 0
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
        print(json.dumps({"project": str(args.output), "source": str(source),
                          "render": str(image), "digest": digest, "bevels": reports}, indent=2))


if __name__ == "__main__":
    main()
