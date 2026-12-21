"""Create a small grid, dissolve its interior edge and collinear boundary points."""
from __future__ import annotations

import argparse
import json
from pathlib import Path

from ezee import Client


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default="target/debug/ezee.exe")
    parser.add_argument("--output", type=Path,
                        default=Path("artifacts/dissolve-model.ezee"))
    parser.add_argument("--overwrite", action="store_true")
    args = parser.parse_args()
    image = args.output.with_suffix(".png")
    source = args.output.with_name(args.output.stem + "-source.ezee")
    journal_path = args.output.with_suffix(".command-log.json")
    base_path = args.output.with_name(args.output.stem + "-base.ezee")
    if not args.overwrite and any(path.exists() for path in
                                  (args.output, image, source, journal_path, base_path)):
        parser.error("output exists; use --overwrite to replace this example")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with Client(args.binary) as app:
        grid = app.create_plane("Before dissolve: 2 quads", width=4.0, length=2.0,
                                segments_x=2, segments_y=1)
        app.create_material({"name": "Dissolve surface", "base_color": [.04, .35, .42, 1.0],
                             "metallic": .15, "roughness": .4})
        grid.assign_material("Dissolve surface")
        settings = app.inspect()["render_settings"]
        settings.update(width=640, height=480, samples=8, seed=42)
        settings["camera"].update(position=[5, -7, 6], target=[0, 0, 0], fov_degrees=40)
        app.set_render_settings(settings)
        interior = next(entry["edge"] for entry in grid.edges()
                        if len(entry["faces"]) == 2)
        grid.select_edges([interior])
        app.save(source)
        edge_result = grid.dissolve_edges([interior])
        vertex_result = grid.dissolve_vertices([2, 5])
        grid.rename("After dissolve: 2 triangles, 4 vertices")
        app.save(args.output)
        digest = app.inspect()["digest"]
        log = app.command_log()
        app.save_command_log(journal_path, overwrite=args.overwrite)
        base_path.write_text(json.dumps(log["base"], indent=2), encoding="utf-8")
        with Client(args.binary, project=base_path) as replay:
            replay.replay_command_log(log)
            assert replay.inspect()["digest"] == digest
        with Client(args.binary, project=args.output) as reopened:
            assert reopened.inspect()["digest"] == digest
            reopened.render(image, overwrite=args.overwrite)
        print(json.dumps({
            "project": str(args.output),
            "source": str(source),
            "render": str(image),
            "digest": digest,
            "edge_result": edge_result,
            "vertex_result": vertex_result,
            "vertices": len(grid.inspect()["mesh"]["vertices"]),
            "faces": len(grid.inspect()["mesh"]["faces"]),
        }, indent=2))


if __name__ == "__main__":
    main()
