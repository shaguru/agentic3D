"""Cut a continuous two-face path with shared vertices, history and replay."""
from __future__ import annotations
import argparse
import json
from pathlib import Path
from ezee import Client


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", default="target/debug/ezee.exe")
    parser.add_argument("--output", type=Path, default=Path("artifacts/knife-model.ezee"))
    parser.add_argument("--overwrite", action="store_true")
    args = parser.parse_args()
    source = args.output.with_name(args.output.stem + "-source.ezee")
    base = args.output.with_name(args.output.stem + "-base.ezee")
    journal = args.output.with_suffix(".command-log.json")
    image = args.output.with_suffix(".png")
    if not args.overwrite and any(path.exists() for path in [args.output, source, base, journal, image]):
        parser.error("output exists; use --overwrite to replace this example")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with Client(args.binary) as app:
        plane = app.create_plane("Continuous Knife path", width=6, length=4, segments_x=2, segments_y=1)
        mesh = plane.inspect()["mesh"]
        positions = {vertex["id"]: vertex["position"] for vertex in mesh["vertices"]}
        cuts = []
        for face in mesh["faces"]:
            sides = []
            vertices = face["vertices"]
            for a, b in zip(vertices, vertices[1:] + vertices[:1]):
                if positions[a][0] == positions[b][0]:
                    sides.append({"kind": "edge", "edge": {"from": min(a, b), "to": max(a, b)}, "position": 0.5})
            assert len(sides) == 2
            cuts.append({"face_id": face["id"], "start": sides[0], "end": sides[1]})
        app.save(source)
        before = app.inspect()["digest"]
        result = plane.knife(cuts)
        output = plane.inspect()["mesh"]
        assert len(result["change"]["created_vertices"]) == 3
        assert len(output["faces"]) == 4
        after = app.inspect()["digest"]
        app.undo()
        assert app.inspect()["digest"] == before
        app.redo()
        assert app.inspect()["digest"] == after
        app.save(args.output)
        log = app.command_log()
        base.write_text(json.dumps(log["base"], indent=2), encoding="utf-8")
        app.save_command_log(journal, overwrite=args.overwrite)
        with Client(args.binary, project=base) as replay:
            replay.replay_command_log(log)
            assert replay.inspect()["digest"] == after
        with Client(args.binary, project=args.output) as opened:
            assert opened.inspect()["digest"] == after
            render = opened.render(image, overwrite=args.overwrite)
    print(json.dumps({"source": str(source), "project": str(args.output), "base": str(base),
                      "command_log": str(journal), "digest": after, "face_cuts": len(cuts),
                      "created_vertices": len(result["change"]["created_vertices"]),
                      "created_faces": len(result["change"]["created_faces"]), "render": render}, indent=2))


if __name__ == "__main__":
    main()
