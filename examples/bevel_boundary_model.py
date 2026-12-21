"""Create a compact open-boundary bevel model and a reproducible render."""
from __future__ import annotations

import argparse
import json
from pathlib import Path

from ezee import Client


CURVE = [[1.0, 0.0], [.65, .05], [.3, .25], [.08, .6], [0.0, 1.0]]


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default="target/debug/ezee.exe")
    parser.add_argument("--output", type=Path,
                        default=Path("artifacts/bevel-boundary-model.ezee"))
    parser.add_argument("--overwrite", action="store_true")
    args = parser.parse_args()
    image = args.output.with_suffix(".png")
    source = args.output.with_name(args.output.stem + "-source.ezee")
    base = args.output.with_name(args.output.stem + "-base.ezee")
    journal = args.output.with_suffix(".command-log.json")
    outputs = (args.output, source, base, image, journal)
    if not args.overwrite and any(path.exists() for path in outputs):
        parser.error("output exists; use --overwrite to replace this example")
    args.output.parent.mkdir(parents=True, exist_ok=True)

    with Client(args.binary) as app:
        panel = app.create_plane("Boundary corners", width=2.8, length=2.8)
        book = app.create_cube("Open book", size=2.4)
        app.delete_faces(book, [10, 12, 13, 14])
        panel.transform({"translation": [-2.0, 0.0, 0.0],
                         "rotation_degrees": [0.0, 0.0, 0.0],
                         "scale": [1.0, 1.0, 1.0]})
        book.transform({"translation": [2.0, 0.0, 0.0],
                        "rotation_degrees": [0.0, 180.0, 0.0],
                        "scale": [1.0, 1.0, 1.0]})
        app.create_material({"name": "Boundary blue", "base_color": [.04, .30, .48, 1.0],
                             "metallic": .1, "roughness": .38})
        app.create_material({"name": "Open edge orange", "base_color": [.58, .20, .05, 1.0],
                             "metallic": .12, "roughness": .42})
        panel.assign_material("Boundary blue")
        book.assign_material("Open edge orange")
        settings = app.inspect()["render_settings"]
        settings.update(width=960, height=480, samples=8, seed=42)
        settings["camera"].update(position=[8.0, -12.0, 8.0], target=[0, 0, 0],
                                   fov_degrees=36)
        app.set_render_settings(settings)

        boundary_vertices = [vertex["id"] for vertex in panel.inspect()["mesh"]["vertices"]]
        interior_edges = [entry["edge"] for entry in book.edges()
                          if len(entry["faces"]) == 2]
        if not boundary_vertices or not interior_edges:
            raise RuntimeError("boundary bevel fixture has no explicit targets")
        panel.select_vertices(boundary_vertices)
        book.select_edges(interior_edges)
        app.save(source)

        boundary_result = panel.bevel_vertices(
            list(reversed(boundary_vertices)), .26, segments=4,
            boundary=True, profile_curve=CURVE)
        open_result = book.bevel_edges(
            [{"from": edge["to"], "to": edge["from"]} for edge in reversed(interior_edges)],
            .22, segments=4, allow_open=True, profile_curve=CURVE)
        panel.rename("Rounded boundary corners")
        book.rename("Beveled open interior edge")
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
            boundary_stats = reopened.evaluate(panel)["stats"]
            open_stats = reopened.evaluate(book)["stats"]
        print(json.dumps({
            "project": str(args.output),
            "source": str(source),
            "render": str(image),
            "digest": digest,
            "boundary_vertices": {
                "result": boundary_result,
                "boundary_edges": boundary_stats["boundary_edges"],
            },
            "open_edges": {
                "result": open_result,
                "boundary_edges": open_stats["boundary_edges"],
            },
        }, indent=2))


if __name__ == "__main__":
    main()
