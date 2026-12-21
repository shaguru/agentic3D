"""Freeze a shaped stack, reset object TRS, and edit a portable XForm fixture."""
from __future__ import annotations

import argparse
import json
from pathlib import Path

from ezee import Client


def pose(position=(0, 0, 0), scale=(1, 1, 1), rotation=0):
    return {"translation": list(position), "rotation_degrees": [0, 0, rotation],
            "scale": list(scale)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default="target/debug/ezee.exe")
    parser.add_argument("--output", type=Path,
                        default=Path("artifacts/transform-freeze-model.ezee"))
    parser.add_argument("--overwrite", action="store_true")
    args = parser.parse_args()
    source = args.output.with_name(args.output.stem + "-source.ezee")
    base = args.output.with_name(args.output.stem + "-base.ezee")
    image = args.output.with_suffix(".png")
    journal = args.output.with_suffix(".command-log.json")
    if not args.overwrite and any(path.exists() for path in (args.output, source, base, image, journal)):
        parser.error("output exists; use --overwrite to replace this example")
    args.output.parent.mkdir(parents=True, exist_ok=True)

    with Client(args.binary) as app:
        for name, color in (("Frozen blue", [.06, .3, .45, 1]),
                            ("Reset orange", [.6, .19, .035, 1]),
                            ("XForm green", [.08, .4, .23, 1])):
            app.create_material({"name": name, "base_color": color,
                                 "metallic": .15, "roughness": .35})

        frozen = app.create_cube("Freeze source with animated shape")
        frozen.uv_box_project().assign_material("Frozen blue")
        shape = frozen.add_shape_key("Stretch")
        app.set_shape_key_vertices(frozen, shape, [
            {"vertex_id": v["id"], "position": [v["position"][0], v["position"][1],
                                                   v["position"][2] * 1.3]}
            for v in frozen.inspect()["mesh"]["vertices"]])
        app.set_shape_key_keyframe(frozen, shape, 0, 0)
        app.set_shape_key_keyframe(frozen, shape, 10, 1)
        frozen.add_bevel(.1, segments=3)
        frozen.add_weighted_normal()
        frozen.transform(pose((-3, 0, 1), (.85, .7, 1.2), 20))

        reset = app.create_cube("Reset source")
        reset.uv_box_project().assign_material("Reset orange")
        reset.add_bevel(.1, segments=3)
        reset.add_weighted_normal()
        reset.transform(pose((0, 2, 2.5), (1.2, .6, .8), -20))

        editable = app.create_cube("Editable XForm", size=1.5)
        editable.uv_box_project().assign_material("XForm green")
        editable.add_bevel(.08, segments=3)
        editable.add_weighted_normal()
        xform = editable.add_transform(pose((3, 0, .4), (.8, 1, 1.5), -25))

        app.set_frame(5)
        settings = app.inspect()["render_settings"]
        settings.update(width=960, height=540, samples=8, seed=42)
        settings["camera"].update(position=[8, -14, 10], target=[0, 0, .6], fov_degrees=40)
        app.set_render_settings(settings)
        frozen.select()
        app.save(source)

        freeze_result = frozen.freeze_transforms()
        reset_result = reset.reset_transforms()
        frozen.rename("Frozen: animated shape and stack retained")
        reset.rename("Reset: original TRS removed")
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
            frozen_data = reopened.object(frozen)
            reset_data = reopened.object(reset)
            assert frozen_data["transform"] == pose()
            assert reset_data["transform"] == pose()
            assert frozen_data["shape_keys"]
        print(json.dumps({
            "project": str(args.output), "source": str(source), "render": str(image),
            "digest": digest, "frozen_object_id": int(frozen), "reset_object_id": int(reset),
            "freeze": freeze_result, "reset": reset_result,
            "editable_xform_id": int(xform), "editable_xform_object_id": int(editable),
            "shape_key_count": len(frozen_data["shape_keys"]),
            "frozen_modifier_count": len(frozen_data["modifiers"]),
            "frozen_transform": frozen_data["transform"],
            "reset_transform": reset_data["transform"],
        }, indent=2))


if __name__ == "__main__":
    main()
