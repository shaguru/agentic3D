"""Animate three editable bars with Bend, Twist, and Taper modifiers."""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path

from ezee import Client


def pose(translation=(0, 0, 0)):
    return {"translation": list(translation), "rotation_degrees": [0, 0, 0], "scale": [1, 1, 1]}


def run_example(binary: str, output: Path, *, overwrite: bool = False,
                width: int = 960, height: int = 540, samples: int = 8) -> dict:
    output = output.resolve()
    source = output.with_name(output.stem + "-source.ezee")
    base = output.with_name(output.stem + "-base.ezee")
    journal = output.with_suffix(".command-log.json")
    images = [output.with_name(output.stem + f"-frame-{frame:03}.png") for frame in (0, 24)]
    if not overwrite and any(path.exists() for path in (output, source, base, journal, *images)):
        raise FileExistsError("output exists; use --overwrite to replace this example")
    output.parent.mkdir(parents=True, exist_ok=True)

    with Client(binary) as app:
        bars = []
        for index, (mode, color) in enumerate((("bend", [.025, .34, .45, 1]),
                                              ("twist", [.65, .19, .035, 1]),
                                              ("taper", [.3, .13, .55, 1]))):
            material = mode.title() + " paint"
            app.create_material({"name": material, "base_color": color,
                                 "metallic": .2, "roughness": .32})
            bar = app.create_cylinder(mode.title() + " · source remains editable", radius=.65,
                                      depth=4, segments=4, height_segments=16)
            bar.assign_material(material)
            bar.transform(pose(((index - 1) * 3.4, 0, 2.15)))
            bars.append((mode, bar, bar.inspect()["mesh"]))
        app.create_material({"name": "Ground", "base_color": [.055, .065, .08, 1],
                             "metallic": .05, "roughness": .65})
        floor = app.create_plane("Ground", width=20, length=14)
        floor.assign_material("Ground")
        app.set_animation_settings({"frame_start": 0, "frame_end": 24, "frame_rate": 24})
        settings = app.inspect()["render_settings"]
        settings.update(width=width, height=height, samples=samples, seed=42)
        settings["camera"].update(position=[10, -16, 9], target=[0, 0, 2], fov_degrees=37)
        app.set_render_settings(settings)
        bars[0][1].select()
        app.save(source)

        modifiers = []
        for mode, bar, mesh in bars:
            modifier = bar.add_simple_deform(mode=mode, axis="z", angle_degrees=0,
                                             factor=0, length=4, origin=[0, 0, 0],
                                             name=mode.title())
            property = "simple_deform_factor" if mode == "taper" else "simple_deform_angle"
            endpoint = {"bend": 80, "twist": 160, "taper": .85}[mode]
            app.set_modifier_keyframe(bar, modifier, property, 0, 0)
            app.set_modifier_keyframe(bar, modifier, property, 24, endpoint)
            bar.add_weighted_normal()
            modifiers.append({"mode": mode, "object_id": int(bar), "modifier_id": int(modifier),
                              "property": property, "endpoint": endpoint})
            assert bar.inspect()["mesh"] == mesh
            assert bar.evaluate(frame=0)["mesh"]["vertices"] != bar.evaluate(frame=24)["mesh"]["vertices"]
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
            for _, bar, mesh in bars:
                assert reopened.object(bar)["mesh"] == mesh
        hashes = [hashlib.sha256(path.read_bytes()).hexdigest() for path in images]
        assert hashes[0] != hashes[1], "endpoint renders must differ"
        return {"project": str(output), "source": str(source), "base": str(base),
                "command_log": str(journal), "renders": [str(image) for image in images],
                "render_sha256": hashes, "digest": digest, "frame": 12, "modifiers": modifiers}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default="target/debug/ezee.exe")
    parser.add_argument("--output", type=Path, default=Path("artifacts/simple-deform-model.ezee"))
    parser.add_argument("--overwrite", action="store_true")
    args = parser.parse_args()
    print(json.dumps(run_example(args.binary, args.output, overwrite=args.overwrite), indent=2))


if __name__ == "__main__":
    main()
