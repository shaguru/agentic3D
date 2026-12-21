"""Compare editable bevel profiles and a clamped custom source edit."""
from __future__ import annotations

import argparse
import json
from pathlib import Path

from ezee import Client


ROUND = [[1.0, 0.0], [.6173166, .0761205], [.2928932, .2928932],
         [.0761205, .6173166], [0.0, 1.0]]
ASYMMETRIC = [[1.0, 0.0], [.50, .08], [.18, .33], [.04, .66], [0.0, 1.0]]
CORNER = [{"from": 2, "to": 6}, {"from": 5, "to": 6}, {"from": 6, "to": 7}]


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default="target/debug/ezee.exe")
    parser.add_argument("--output", type=Path, default=Path("artifacts/bevel-profile-model.ezee"))
    parser.add_argument("--overwrite", action="store_true")
    args = parser.parse_args()
    image = args.output.with_suffix(".png")
    source = args.output.with_name(args.output.stem + "-source.ezee")
    base = args.output.with_name(args.output.stem + "-base.ezee")
    journal = args.output.with_suffix(".command-log.json")
    if not args.overwrite and any(p.exists() for p in (args.output, image, source, base, journal)):
        parser.error("output exists; use --overwrite to replace this example")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with Client(args.binary) as app:
        cubes = []
        for x, name, color in [
            (-2.7, "Round profile", [.035, .30, .38, 1.0]),
            (0.0, "Asymmetric profile", [.48, .19, .06, 1.0]),
            (2.7, "Clamped custom profile", [.25, .10, .38, 1.0]),
        ]:
            cube = app.create_cube(name, size=2.0)
            app.uv_box_project(cube)
            cube.transform({"translation": [x, 0, 0], "rotation_degrees": [0, 0, 0],
                            "scale": [1, 1, 1]})
            app.create_material({"name": name, "base_color": color,
                                 "metallic": .15, "roughness": .4})
            cube.assign_material(name)
            cubes.append(cube)
        settings = app.inspect()["render_settings"]
        settings.update(width=960, height=480, samples=8, seed=42)
        settings["camera"].update(position=[5, -13, 8], target=[0, 0, 0], fov_degrees=30)
        app.set_render_settings(settings)
        cubes[0].select_edges(CORNER)
        app.save(source)
        for cube, profile in zip(cubes[:2], [ROUND, ASYMMETRIC]):
            app.command("modifier.add_bevel_options", object_id=int(cube),
                        name="Editable custom curve", width=.5, segments=len(profile) - 1,
                        profile=.5, profile_curve=profile, miter="sharp", clamp_overlap=False,
                        edge_mask=CORNER, vertex_mask=[])
            assert len(cube.inspect()["mesh"]["vertices"]) == 8
            assert cube.evaluate()["stats"]["boundary_edges"] == 0
        clamped = app.command("mesh.bevel_edges_options", object_id=int(cubes[2]),
                              edges=CORNER, width=2.0, segments=len(ASYMMETRIC) - 1,
                              profile=.5, profile_curve=ASYMMETRIC,
                              miter="patch", clamp_overlap=True)
        assert clamped["clamped"]
        assert cubes[2].evaluate()["stats"]["boundary_edges"] == 0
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
                          "render": str(image), "digest": digest,
                          "clamped_width": {key: clamped[key] for key in
                                            ("requested_width", "effective_width", "clamped")}}, indent=2))


if __name__ == "__main__":
    main()
