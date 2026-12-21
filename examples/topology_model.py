"""Fill an open boundary, triangulate its cap, save/reopen, replay, and render."""
from __future__ import annotations

import argparse
import json
from pathlib import Path

from ezee import Client


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", default="target/debug/ezee.exe")
    parser.add_argument("--output", type=Path, default=Path("artifacts/topology-model.ezee"))
    parser.add_argument("--overwrite", action="store_true")
    args = parser.parse_args()
    source = args.output.with_name(args.output.stem + "-source.ezee")
    journal = args.output.with_suffix(".command-log.json")
    base = args.output.with_name(args.output.stem + "-base.ezee")
    image = args.output.with_suffix(".png")
    if not args.overwrite and any(p.exists() for p in (source, args.output, journal, image, base)):
        parser.error("output exists; use --overwrite to replace this example")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with Client(args.binary) as app:
        box = app.create_cube("Fill and triangulate")
        app.delete_faces(box, [10])
        app.uv_box_project(box)
        app.create_material({"name": "Body", "base_color": [.045, .20, .25, 1.0], "metallic": .2, "roughness": .4})
        app.assign_material(box, "Body")
        app.create_material({"name": "Repaired cap", "base_color": [.65, .18, .045, 1.0], "metallic": .15, "roughness": .4})
        app.add_material_slot(box, "Repaired cap")
        edges = [e["edge"] for e in app.edges(box) if len(e["faces"]) == 1]
        app.select_edges(box, edges)
        app.save(source)
        cap = box.fill_holes(edges, material_slot=0)["change"]["created_faces"]
        triangles = box.triangulate_faces(cap)["change"]["created_faces"]
        app.save(args.output)
        digest = app.inspect()["digest"]
        app.save_command_log(journal, overwrite=args.overwrite)
        base.write_text(json.dumps(app.command_log()["base"], indent=2), encoding="utf-8")
        with Client(args.binary, project=base) as replay:
            replay.replay_command_log(app.command_log())
            assert replay.inspect()["digest"] == digest
        with Client(args.binary, project=args.output) as reopened:
            assert reopened.inspect()["digest"] == digest
            assert reopened.evaluate(box)["stats"]["boundary_edges"] == 0
            reopened.render(image, overwrite=args.overwrite)
        print({"source": str(source), "project": str(args.output), "triangles": triangles, "digest": digest, "render": str(image)})


if __name__ == "__main__":
    main()
