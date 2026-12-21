"""Rebuild a triangulated grid as quads, with history and journal evidence."""
from __future__ import annotations

import argparse
import json
from pathlib import Path

from ezee import Client


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", default="target/debug/ezee.exe")
    parser.add_argument("--output", type=Path, default=Path("artifacts/quadrangulate-model.ezee"))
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
        plane = app.create_plane("Quadrangulate selected triangles", width=6, length=4,
                                 segments_x=3, segments_y=2)
        original = plane.inspect()["mesh"]
        app.create_material({"name": "Quad teal", "base_color": [0.035, 0.32, 0.38, 1.0],
                             "metallic": 0.15, "roughness": 0.4})
        app.create_material({"name": "Quad gold", "base_color": [0.65, 0.3, 0.045, 1.0],
                             "metallic": 0.15, "roughness": 0.4})
        app.assign_material(plane, "Quad teal")
        app.add_material_slot(plane, "Quad gold")
        split = plane.triangulate_faces([face["id"] for face in original["faces"]])
        triangles = split["change"]["selected_faces"]
        plane.select_faces(triangles)
        app.save(source)
        before = app.inspect()["digest"]
        result = plane.quadrangulate_faces(list(reversed(triangles)))
        mesh = plane.inspect()["mesh"]
        assert mesh["vertices"] == original["vertices"]
        assert len(mesh["faces"]) == 6
        assert all(len(face["vertices"]) == 4 for face in mesh["faces"])
        quad_digest = app.inspect()["digest"]
        app.undo()
        assert app.inspect()["digest"] == before
        app.redo()
        assert app.inspect()["digest"] == quad_digest
        # Alternating slots expose each reconstructed quad in the rendered image.
        app.assign_face_material(plane, [face["id"] for face in mesh["faces"]][::2], 0)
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
                      "command_log": str(journal), "paired_triangles": len(triangles),
                      "created_quads": len(result["change"]["created_faces"]),
                      "digest": digest, "render": render}, indent=2))


if __name__ == "__main__":
    main()
