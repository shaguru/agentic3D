"""Build a crossed Knife grid with shared intersections and replayable history."""
from __future__ import annotations
import argparse
import json
from pathlib import Path
from ezee import Client


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default="target/debug/ezee.exe")
    parser.add_argument("--output", type=Path, default=Path("artifacts/knife-intersections-model.ezee"))
    parser.add_argument("--overwrite", action="store_true")
    args = parser.parse_args()
    source = args.output.with_name(args.output.stem + "-source.ezee")
    base = args.output.with_name(args.output.stem + "-base.ezee")
    journal, image = args.output.with_suffix(".command-log.json"), args.output.with_suffix(".png")
    if not args.overwrite and any(path.exists() for path in [args.output, source, base, journal, image]):
        parser.error("output exists; use --overwrite to replace this example")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with Client(args.binary) as app:
        plane = app.create_plane("Shared Knife intersections", width=4, length=4)
        face = plane.inspect()["mesh"]["faces"][0]
        vertices = face["vertices"]
        def point(index, fraction):
            a, b = vertices[index], vertices[(index + 1) % 4]
            return {"kind": "edge", "edge": {"from": min(a, b), "to": max(a, b)},
                    "position": fraction if a < b else 1 - fraction}
        cuts = [{"face_id": face["id"], "start": point(axis, t), "end": point(axis + 2, 1 - t)}
                for axis in [0, 1] for t in [0.25, 0.75]]
        app.save(source)
        before = app.inspect()["digest"]
        result = plane.knife(cuts)
        mesh = plane.inspect()["mesh"]
        assert len(mesh["vertices"]) == 16 and len(mesh["faces"]) == 9
        assert len(result["change"]["selected_edges"]) == 12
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
    print(json.dumps({"project": str(args.output), "source": str(source), "base": str(base),
        "command_log": str(journal), "digest": after, "intersections": 4,
        "selected_segments": 12, "faces": 9, "render": render}, indent=2))


if __name__ == "__main__":
    main()
