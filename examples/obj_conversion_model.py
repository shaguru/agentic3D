"""Import a centimeter/Y-up OBJ, then save and replay without its source file."""
from __future__ import annotations
import argparse
import json
from pathlib import Path
from ezee import Client

BOX = """o Centimeter Y-up box
v -100 0 -100
v 100 0 -100
v 100 0 100
v -100 0 100
v -100 200 -100
v 100 200 -100
v 100 200 100
v -100 200 100
f 1 2 3 4
f 5 6 2 1
f 6 7 3 2
f 7 8 4 3
f 8 5 1 4
f 8 7 6 5
"""


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default="target/debug/ezee.exe")
    parser.add_argument("--output", type=Path, default=Path("artifacts/obj-conversion-model.ezee"))
    parser.add_argument("--overwrite", action="store_true")
    args = parser.parse_args()
    obj = args.output.with_suffix(".obj")
    base = args.output.with_name(args.output.stem + "-base.ezee")
    journal, image = args.output.with_suffix(".command-log.json"), args.output.with_suffix(".png")
    if not args.overwrite and any(path.exists() for path in [args.output, obj, base, journal, image]):
        parser.error("output exists; use --overwrite to replace this example")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    obj.write_text(BOX, encoding="utf-8")
    with Client(args.binary) as app:
        before = app.inspect()["digest"]
        report = app.import_obj(obj, meters_per_unit=0.01, up_axis="y")["report"]
        bounds = report["conversion"]["bounds_after"]
        for key, expected in [("min", [-1, -1, 0]), ("max", [1, 1, 2])]:
            assert all(abs(a - b) < 1e-6 for a, b in zip(bounds[key], expected))
        after = app.inspect()["digest"]
        app.undo()
        assert app.inspect()["digest"] == before
        app.redo()
        assert app.inspect()["digest"] == after
        app.save(args.output)
        log = app.command_log()
        base.write_text(json.dumps(log["base"], indent=2), encoding="utf-8")
        app.save_command_log(journal, overwrite=args.overwrite)
        obj.unlink()
        try:
            with Client(args.binary, project=base) as replay:
                replay.replay_command_log(log)
                assert replay.inspect()["digest"] == after
        finally:
            obj.write_text(BOX, encoding="utf-8")
        with Client(args.binary, project=args.output) as opened:
            assert opened.inspect()["digest"] == after
            render = opened.render(image, overwrite=args.overwrite)
    print(json.dumps({"project": str(args.output), "obj": str(obj), "base": str(base),
        "command_log": str(journal), "digest": after, "conversion": report["conversion"],
        "source_free_replay": True, "render": render}, indent=2))


if __name__ == "__main__":
    main()
