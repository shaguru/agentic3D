"""Create a selected-edge Connect ring with editable source and replay evidence."""
from __future__ import annotations

import argparse
import json
from pathlib import Path

from ezee import Client


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", default="target/debug/ezee.exe")
    parser.add_argument("--output", type=Path, default=Path("artifacts/interior-connect-model.ezee"))
    parser.add_argument("--overwrite", action="store_true")
    args = parser.parse_args()
    source = args.output.with_name(args.output.stem + "-source.ezee")
    base = args.output.with_name(args.output.stem + "-base.ezee")
    journal = args.output.with_suffix(".command-log.json")
    image = args.output.with_suffix(".png")
    if not args.overwrite and any(path.exists() for path in (args.output, source, base, journal, image)):
        parser.error("output exists; use --overwrite to replace this example")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with Client(args.binary) as app:
        cube = app.create_cube("Connect selected vertical edges")
        app.uv_box_project(cube)
        app.create_material({"name": "Connect teal", "base_color": [0.03, 0.28, 0.38, 1.0],
                             "metallic": 0.2, "roughness": 0.38})
        app.assign_material(cube, "Connect teal")
        app.create_material({"name": "Connect bands", "base_color": [0.75, 0.28, 0.055, 1.0],
                             "metallic": 0.1, "roughness": 0.4})
        app.add_material_slot(cube, "Connect bands")
        edges = [{"from": vertex, "to": vertex + 4} for vertex in range(1, 5)]
        cube.select_edges(edges)
        app.save(source)
        before = app.inspect()["digest"]
        change = cube.connect_edges(edges, segments=3, slide=0.25)
        connected_digest = app.inspect()["digest"]
        assert len(change["selected_edges"]) == 12
        assert len(cube.inspect()["mesh"]["faces"]) == 18
        app.undo()
        assert app.inspect()["digest"] == before
        app.redo()
        assert app.inspect()["digest"] == connected_digest
        # Alternating material strips make the actual cuts visible in a PNG.
        band_faces = [face for children in change["face_remap"].values() for face in children[1::2]]
        app.assign_face_material(cube, band_faces, 0)
        app.save(args.output)
        digest = app.inspect()["digest"]
        log = app.command_log()
        base.write_text(json.dumps(log["base"], indent=2), encoding="utf-8")
        app.save_command_log(journal, overwrite=args.overwrite)
        with Client(args.binary, project=base) as replay:
            replay.replay_command_log(log)
            assert replay.inspect()["digest"] == digest
        with Client(args.binary, project=args.output) as reopened:
            assert reopened.inspect()["digest"] == digest
            render = reopened.render(image, overwrite=args.overwrite)
    print(json.dumps({"source": str(source), "project": str(args.output), "base": str(base),
                      "command_log": str(journal), "created_edges": len(change["selected_edges"]),
                      "digest": digest, "render": render}, indent=2))


if __name__ == "__main__":
    main()
