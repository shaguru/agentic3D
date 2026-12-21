"""Animate editable modifier values and a shared PBR material, then replay them."""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path

from ezee import Client


def pose(translation=(0, 0, 0), scale=(1, 1, 1)):
    return {"translation": list(translation), "rotation_degrees": [0, 0, 0],
            "scale": list(scale)}


def run_example(binary: str, output: Path, *, overwrite: bool = False,
                width: int = 960, height: int = 540, samples: int = 8) -> dict:
    output = output.resolve()
    source = output.with_name(output.stem + "-source.ezee")
    base = output.with_name(output.stem + "-base.ezee")
    journal = output.with_suffix(".command-log.json")
    images = [output.with_name(output.stem + f"-frame-{frame:03}.png")
              for frame in (0, 24)]
    if not overwrite and any(path.exists() for path in (output, source, base, journal, *images)):
        raise FileExistsError("output exists; use --overwrite to replace this example")
    output.parent.mkdir(parents=True, exist_ok=True)

    with Client(binary) as app:
        app.create_material({"name": "Animated paint", "base_color": [.025, .25, .48, 1],
                             "metallic": .25, "roughness": .22})
        app.create_material({"name": "Floor", "base_color": [.055, .065, .08, 1],
                             "metallic": .05, "roughness": .65})
        tower = app.create_cube("Animated bevel and XForm")
        tower.uv_box_project().assign_material("Animated paint")
        bevel = tower.add_bevel(.08, segments=4)
        tower.add_weighted_normal()
        xform = tower.add_transform(pose())
        tower.transform(pose((-1.55, 0, 1.05)))

        companion = app.create_cube("Shared paint companion", size=1.4)
        companion.uv_box_project().assign_material("Animated paint")
        companion.add_bevel(.12, segments=4)
        companion.add_weighted_normal()
        companion.transform(pose((1.55, 0, .75)))
        floor = app.create_plane("Ground", width=16, length=12)
        floor.assign_material("Floor")
        app.set_animation_settings({"frame_start": 0, "frame_end": 24, "frame_rate": 24})
        settings = app.inspect()["render_settings"]
        settings.update(width=width, height=height, samples=samples, seed=42)
        settings["camera"].update(position=[7, -12, 7], target=[0, 0, 1.3], fov_degrees=36)
        app.set_render_settings(settings)
        tower.select()
        app.save(source)

        bevel.set_keyframe("bevel_width", 0, .025)
        bevel.set_keyframe("bevel_width", 24, .3)
        xform.set_keyframe("transform_scale_z", 0, 1)
        xform.set_keyframe("transform_scale_z", 24, 1.65)
        xform.set_keyframe("transform_translation_z", 0, 0)
        xform.set_keyframe("transform_translation_z", 24, .65)
        app.set_material_keyframe("Animated paint", "base_color", 0, [.025, .25, .48])
        app.set_material_keyframe("Animated paint", "base_color", 24, [.7, .13, .025])
        app.set_material_keyframe("Animated paint", "roughness", 0, .15)
        app.set_material_keyframe("Animated paint", "roughness", 24, .7)
        app.set_frame(12)
        app.save(output)
        digest = app.inspect()["digest"]
        log = app.command_log()
        app.save_command_log(journal, overwrite=overwrite)
        base.write_text(json.dumps(log["base"], indent=2), encoding="utf-8")
        with Client(binary, project=base) as replayed:
            replayed.replay_command_log(log)
            assert replayed.inspect()["digest"] == digest
        with Client(binary, project=output) as reopened:
            assert reopened.inspect()["digest"] == digest
            for frame, image in zip((0, 24), images):
                job = reopened.render_start(image, frame=frame, overwrite=overwrite)
                status = reopened.wait_render(job["job_id"], timeout=300)
                assert status["state"] == "completed", status
            assert abs(reopened.object(tower)["modifiers"][0]["data"]["width"] - .08) < 1e-5
            assert (reopened.evaluate(tower, frame=0)["mesh"]["vertices"] !=
                    reopened.evaluate(tower, frame=24)["mesh"]["vertices"])
        hashes = [hashlib.sha256(path.read_bytes()).hexdigest() for path in images]
        assert hashes[0] != hashes[1], "endpoint renders must differ"
        return {"project": str(output), "source": str(source), "base": str(base),
                "command_log": str(journal), "renders": [str(image) for image in images],
                "render_sha256": hashes, "digest": digest, "frame": 12,
                "animated_object_id": int(tower), "bevel_modifier_id": int(bevel),
                "xform_modifier_id": int(xform), "shared_material": "Animated paint"}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default="target/debug/ezee.exe")
    parser.add_argument("--output", type=Path, default=Path("artifacts/property-keying-model.ezee"))
    parser.add_argument("--overwrite", action="store_true")
    args = parser.parse_args()
    print(json.dumps(run_example(args.binary, args.output, overwrite=args.overwrite), indent=2))


if __name__ == "__main__":
    main()
