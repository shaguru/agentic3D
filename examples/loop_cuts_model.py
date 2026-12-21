"""Insert a slidable loop pattern, verify replay/reopen, and render the result."""
from __future__ import annotations

import argparse
import json
from pathlib import Path

from ezee import Client


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", default="target/debug/ezee.exe")
    parser.add_argument("--output", type=Path, default=Path("artifacts/loop-cuts-model.ezee"))
    parser.add_argument("--overwrite", action="store_true")
    parser.add_argument("--count", type=int, default=4)
    parser.add_argument("--slide", type=float, default=.25)
    parser.add_argument("--offset", type=float,
                        help="Signed absolute offset in local meters, replacing normalized slide")
    parser.add_argument("--edge-slide", type=float,
                        help="Slide the inserted edge loop(s) after cutting, in [-.99, .99]")
    args = parser.parse_args()
    source = args.output.with_name(args.output.stem + "-source.ezee")
    journal = args.output.with_suffix(".command-log.json")
    base = args.output.with_name(args.output.stem + "-base.ezee")
    image = args.output.with_suffix(".png")
    if not args.overwrite and any(path.exists() for path in (source, args.output, journal, base, image)):
        parser.error("output exists; use --overwrite to replace this example")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with Client(args.binary) as app:
        cube = app.create_cube("Multiple loop cuts")
        app.uv_box_project(cube)
        app.create_material({"name": "Loop blue", "base_color": [.035, .20, .36, 1.0],
                             "metallic": .2, "roughness": .4})
        app.assign_material(cube, "Loop blue")
        seed = {"from": 1, "to": 2}
        cube.select_edges([seed])
        app.save(source)
        if args.offset is None:
            change = cube.loop_cut_multiple(seed, count=args.count, slide=args.slide)
        else:
            change = cube.loop_cut_offset(seed, count=args.count, offset=args.offset)
        edge_slide = None
        if args.edge_slide is not None:
            edge_slide = cube.slide_edges(change["selected_edges"], args.edge_slide)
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
            assert reopened.evaluate(cube)["stats"]["boundary_edges"] == 0
            reopened.render(image, overwrite=args.overwrite)
        report = {"source": str(source), "project": str(args.output),
                  "selected_edges": len(change["selected_edges"]), "digest": digest,
                  "render": str(image)}
        if edge_slide is not None:
            report["edge_slide_vertices"] = len(edge_slide["vertex_ids"])
        print(report)


if __name__ == "__main__":
    main()
