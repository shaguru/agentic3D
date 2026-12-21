"""Create an editable two-loop fixture, bridge it, save/reopen and render."""
from __future__ import annotations

import argparse
from pathlib import Path

from ezee import Client


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", default="target/debug/ezee.exe")
    parser.add_argument("--output", type=Path, default=Path("artifacts/bridge-model.ezee"))
    parser.add_argument("--overwrite", action="store_true")
    args = parser.parse_args()
    source = args.output.with_name(args.output.stem + "-source.ezee")
    image = args.output.with_suffix(".png")
    if not args.overwrite and any(p.exists() for p in (source, args.output, image)):
        parser.error("output exists; use --overwrite to replace this example")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with Client(args.binary) as app:
        cube = app.create_cube("Bridge two caps")
        app.delete_faces(cube, [11, 12, 13, 14])
        app.uv_box_project(cube)
        edges = [entry["edge"] for entry in app.edges(cube) if len(entry["faces"]) == 1]
        app.select_edges(cube, edges)
        app.create_material({"name": "Bridge teal", "base_color": [.035, .30, .38, 1.0],
                             "metallic": .25, "roughness": .35})
        app.assign_material(cube, "Bridge teal")
        app.save(source)
        change = cube.bridge_edge_loops(edges, spans=4, taper=.7)
        app.save(args.output)
        digest = app.inspect()["digest"]
        report = app.render(image, overwrite=args.overwrite)
        with Client(args.binary, project=args.output) as reopened:
            assert reopened.inspect()["digest"] == digest
        print({"source": str(source), "project": str(args.output),
               "created_faces": len(change["created_faces"]), "render": report})


if __name__ == "__main__":
    main()
