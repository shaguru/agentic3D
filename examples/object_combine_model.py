"""Detach a cap and attach transformed parts into a portable comparison model."""
from __future__ import annotations

import argparse
import json
from pathlib import Path

from ezee import Client


def pose(position, scale=(1, 1, 1), rotation=0):
    return {"translation": list(position), "rotation_degrees": [0, 0, rotation],
            "scale": list(scale)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default="target/debug/ezee.exe")
    parser.add_argument("--output", type=Path,
                        default=Path("artifacts/object-combine-model.ezee"))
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
        app.create_material({"name": "Body blue", "base_color": [.05, .28, .42, 1],
                             "metallic": .12, "roughness": .38})
        app.create_material({"name": "Parts orange", "base_color": [.58, .19, .035, 1],
                             "metallic": .12, "roughness": .42})
        shell = app.create_cube("Detach source")
        shell.transform(pose((-2, 0, 0))).assign_material("Body blue").uv_box_project()
        target = app.create_cube("Attach target")
        target.transform(pose((2, 0, 0))).assign_material("Body blue").uv_box_project()
        parts = []
        for name, position, scale in [
            ("Handle left", (2, -.65, 1.65), (.16, .16, .65)),
            ("Handle right", (2, .65, 1.65), (.16, .16, .65)),
            ("Handle crossbar", (2, 0, 2.3), (.16, .8, .16)),
        ]:
            part = app.create_cube(name)
            part.transform(pose(position, scale)).assign_material("Parts orange").uv_box_project()
            parts.append(part)
        settings = app.inspect()["render_settings"]
        settings.update(width=960, height=540, samples=8, seed=42)
        settings["camera"].update(position=[8, -12, 8], target=[0, 0, .7], fov_degrees=38)
        app.set_render_settings(settings)
        shell.select_faces([10])
        app.save(source)

        detached = shell.detach_faces([10], name="Detached cap")
        cap = app.object_handle(detached["object_id"])
        cap.transform(pose((-2, 0, 1.4))).assign_material("Parts orange")
        shell.rename("Open shell after detach")
        attached = target.attach_objects(list(reversed(parts)))
        target.rename("Attached body and handle")
        target.select()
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
            attached_stats = reopened.evaluate(target)["stats"]
            detached_stats = reopened.evaluate(cap)["stats"]
        print(json.dumps({
            "project": str(args.output), "source": str(source), "render": str(image),
            "digest": digest, "detached_object_id": detached["object_id"],
            "attached_object_id": attached["object_id"],
            "detached": {"result": detached, "stats": detached_stats},
            "attached": {"result": attached, "stats": attached_stats},
        }, indent=2))


if __name__ == "__main__":
    main()
