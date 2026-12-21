"""Connect two compatible open boundary edges and verify the full lifecycle."""
from __future__ import annotations

import argparse
import json
from pathlib import Path

from ezee import Client


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", default="target/debug/ezee.exe")
    parser.add_argument("--output", type=Path, default=Path("artifacts/connect-model.ezee"))
    parser.add_argument("--overwrite", action="store_true")
    args = parser.parse_args()

    source = args.output.with_name(args.output.stem + "-source.ezee")
    journal_path = args.output.with_suffix(".command-log.json")
    base_path = args.output.with_name(args.output.stem + "-base.ezee")
    image = args.output.with_suffix(".png")
    artifacts = (source, args.output, journal_path, base_path, image)
    if not args.overwrite and any(path.exists() for path in artifacts):
        parser.error("output exists; use --overwrite to replace this example")
    args.output.parent.mkdir(parents=True, exist_ok=True)

    with Client(args.binary) as app:
        object_id = app.create_cube("Connect boundary pair")
        # Removing the four side faces leaves two compatible open caps. UV0 is
        # projected before the source snapshot so the new quad can prove corner
        # lineage through the generated command path.
        app.delete_faces(object_id, [11, 12, 13, 14])
        app.uv_box_project(object_id, tiles_per_meter=1.0)
        app.create_material({
            "name": "Connect teal",
            "base_color": [0.03, 0.28, 0.38, 1.0],
            "metallic": 0.2,
            "roughness": 0.38,
        })
        app.assign_material(object_id, "Connect teal")

        mesh = app.object(object_id)["mesh"]
        positions = {vertex["id"]: vertex["position"] for vertex in mesh["vertices"]}
        boundary = [entry["edge"] for entry in app.edges(object_id)
                    if len(entry["faces"]) == 1]
        lower = next(edge for edge in boundary if positions[edge["from"]][2] < 0.0)
        upper = next(edge for edge in boundary if positions[edge["from"]][2] > 0.0)
        selected = [lower, upper]
        app.select_edges(object_id, selected)
        app.save(source)
        source_digest = app.inspect()["digest"]

        change = app.commands.mesh_connect_boundary_edges(
            object_id=object_id,
            edges=selected,
        )["change"]
        result_digest = app.inspect()["digest"]
        assert change["created_faces"] == [15]
        assert change["selected_faces"] == [15]
        assert len(app.object(object_id)["mesh"]["faces"]) == 3

        app.undo()
        assert app.inspect()["digest"] == source_digest
        app.redo()
        assert app.inspect()["digest"] == result_digest
        app.save(args.output)

        log = app.command_log()
        app.save_command_log(journal_path, overwrite=args.overwrite)
        base_path.write_text(json.dumps(log["base"], indent=2), encoding="utf-8")

        with Client(args.binary, project=base_path) as replayed:
            replayed.replay_command_log(log)
            assert replayed.inspect()["digest"] == result_digest
        with Client(args.binary, project=args.output) as reopened:
            assert reopened.inspect()["digest"] == result_digest
            render = reopened.render(image, overwrite=args.overwrite)

    print(json.dumps({
        "source": str(source),
        "project": str(args.output),
        "base": str(base_path),
        "command_log": str(journal_path),
        "created_faces": change["created_faces"],
        "source_digest": source_digest,
        "digest": result_digest,
        "render": render,
    }, indent=2))


if __name__ == "__main__":
    main()
