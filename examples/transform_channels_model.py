"""Compare nonuniform rotation Freeze, rotation Reset, and an unchanged reference."""
from __future__ import annotations

import argparse
import json
import math
from pathlib import Path

from ezee import Client


def pose(position=(0, 0, 0), rotation=(0, 0, 0), scale=(1, 1, 1)):
    return {"translation": list(position), "rotation_degrees": list(rotation),
            "scale": list(scale)}


def world_point(point, transform):
    x, y, z = [value * scale for value, scale in zip(point, transform["scale"])]
    rx, ry, rz = map(math.radians, transform["rotation_degrees"])
    x, y = x * math.cos(rz) - y * math.sin(rz), x * math.sin(rz) + y * math.cos(rz)
    x, z = x * math.cos(ry) + z * math.sin(ry), -x * math.sin(ry) + z * math.cos(ry)
    y, z = y * math.cos(rx) - z * math.sin(rx), y * math.sin(rx) + z * math.cos(rx)
    return [value + offset for value, offset in zip((x, y, z), transform["translation"])]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default="target/debug/ezee.exe")
    parser.add_argument("--output", type=Path,
                        default=Path("artifacts/transform-channels-model.ezee"))
    parser.add_argument("--overwrite", action="store_true")
    args = parser.parse_args()
    source = args.output.with_name(args.output.stem + "-source.ezee")
    base = args.output.with_name(args.output.stem + "-base.ezee")
    image = args.output.with_suffix(".png")
    journal = args.output.with_suffix(".command-log.json")
    outputs = (args.output, source, base, image, journal)
    if not args.overwrite and any(path.exists() for path in outputs):
        parser.error("output exists; use --overwrite to replace this example")
    args.output.parent.mkdir(parents=True, exist_ok=True)

    with Client(args.binary) as app:
        for name, color in (("Frozen blue", [.04, .29, .5, 1]),
                            ("Reset orange", [.65, .18, .025, 1]),
                            ("Reference green", [.08, .4, .19, 1])):
            app.create_material({"name": name, "base_color": color,
                                 "metallic": .2, "roughness": .32})

        objects = []
        for name, material, position in (
            ("Freeze rotation: world shape retained", "Frozen blue", (-3, 0, 1.4)),
            ("Reset rotation: world orientation changes", "Reset orange", (0, 0, 1.4)),
            ("Reference: original numeric rotation", "Reference green", (3, 0, 1.4)),
        ):
            obj = app.create_cube(name)
            obj.uv_box_project().assign_material(material)
            shape = obj.add_shape_key("Animated height")
            app.set_shape_key_vertices(obj, shape, [
                {"vertex_id": vertex["id"], "position": [vertex["position"][0],
                    vertex["position"][1], vertex["position"][2] * 1.25]}
                for vertex in obj.inspect()["mesh"]["vertices"]])
            app.set_shape_key_keyframe(obj, shape, 0, 0)
            app.set_shape_key_keyframe(obj, shape, 10, 1)
            obj.add_bevel(.1, segments=3)
            obj.add_weighted_normal()
            obj.transform(pose(position, (12, -16, 28), (.85, .55, 1.1)))
            objects.append(obj)

        frozen, reset, reference = objects
        app.set_frame(5)
        settings = app.inspect()["render_settings"]
        settings.update(width=960, height=540, samples=8, seed=42)
        settings["camera"].update(position=[8, -14, 10], target=[0, 0, 1.0], fov_degrees=40)
        app.set_render_settings(settings)
        frozen.select()
        app.save(source)
        before = frozen.inspect()
        before_meshes = {target: frozen.evaluate(target)["mesh"]
                         for target in ("viewport", "render")}
        reset_before = reset.inspect()

        rotation_only = {"translation": False, "rotation": True, "scale": False}
        freeze_result = frozen.freeze_transform_channels(**rotation_only)
        reset_result = reset.reset_transform_channels(**rotation_only)
        assert len(freeze_result["modifier_ids"]) == 2
        frozen_data, reset_data = frozen.inspect(), reset.inspect()
        assert frozen_data["transform"]["translation"] == before["transform"]["translation"]
        assert frozen_data["transform"]["scale"] == before["transform"]["scale"]
        assert frozen_data["transform"]["rotation_degrees"] == [0, 0, 0]
        assert frozen_data["mesh"] == before["mesh"]
        assert frozen_data["shape_keys"] == before["shape_keys"]
        assert frozen_data["modifiers"][:-2] == before["modifiers"]
        assert reset_data["modifiers"] == reset_before["modifiers"]
        assert reset_data["transform"]["rotation_degrees"] == [0, 0, 0]
        for target, old_mesh in before_meshes.items():
            new_mesh = frozen.evaluate(target)["mesh"]
            assert new_mesh["faces"] == old_mesh["faces"]
            for old, new in zip(old_mesh["vertices"], new_mesh["vertices"]):
                old_world = world_point(old["position"], before["transform"])
                new_world = world_point(new["position"], frozen_data["transform"])
                assert math.dist(old_world, new_world) < 5e-5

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
            assert reopened.object(frozen)["transform"] == frozen_data["transform"]
            assert reopened.object(reset)["transform"] == reset_data["transform"]
        print(json.dumps({
            "project": str(args.output), "source": str(source), "base": str(base),
            "journal": str(journal), "render": str(image), "digest": digest,
            "frozen_object_id": int(frozen), "reset_object_id": int(reset),
            "reference_object_id": int(reference), "freeze": freeze_result,
            "reset": reset_result, "frozen_transform": frozen_data["transform"],
            "reset_transform": reset_data["transform"],
            "frozen_modifier_count": len(frozen_data["modifiers"]),
            "shape_key_count": len(frozen_data["shape_keys"]),
        }, indent=2))


if __name__ == "__main__":
    main()
