"""Compare four deterministic lighting presets on one unchanged PBR scene."""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path

from ezee import Client

PRESETS = ("studio", "three_point", "product", "overcast")


def pose(translation=(0, 0, 0)):
    return {"translation": list(translation), "rotation_degrees": [0, 0, 0], "scale": [1, 1, 1]}


def nonlighting(settings):
    return {key: value for key, value in settings.items() if key not in {"lights", "environment"}}


def run_example(binary: str, output: Path, *, overwrite: bool = False,
                width: int = 640, height: int = 360, samples: int = 4) -> dict:
    output = output.resolve()
    source = output.with_name(output.stem + "-source.ezee")
    base = output.with_name(output.stem + "-base.ezee")
    journal = output.with_suffix(".command-log.json")
    projects = [output.with_name(output.stem + f"-{preset}.ezee") for preset in PRESETS]
    images = [output.with_name(output.stem + f"-{preset}.png") for preset in PRESETS]
    if not overwrite and any(path.exists() for path in (output, source, base, journal, *projects, *images)):
        raise FileExistsError("output exists; use --overwrite to replace this example")
    output.parent.mkdir(parents=True, exist_ok=True)

    with Client(binary) as app:
        for name, color, metallic, roughness in (
                ("Blue paint", [.035, .22, .38, 1], .2, .3),
                ("Warm metal", [.6, .32, .11, 1], .8, .22),
                ("Ground", [.14, .15, .17, 1], .05, .65)):
            app.create_material({"name": name, "base_color": color,
                                 "metallic": metallic, "roughness": roughness})
        box = app.create_cube("Painted bevel")
        box.add_bevel(.15, segments=4)
        box.add_weighted_normal()
        box.assign_material("Blue paint").transform(pose((-1.4, 0, 1.05)))
        sphere = app.create_uv_sphere("Metal sphere", radius=1, segments=24, rings=12)
        sphere.add_weighted_normal()
        sphere.assign_material("Warm metal").transform(pose((1.4, 0, 1.05)))
        app.create_plane("Ground", width=14, length=12).assign_material("Ground")
        box.select()
        settings = app.inspect()["render_settings"]
        settings.update(width=width, height=height, samples=samples, max_bounces=2, seed=42)
        settings["camera"].update(position=[7, -12, 7], target=[0, 0, 1], fov_degrees=37)
        app.set_render_settings(settings)
        expected_nonlighting = nonlighting(app.inspect()["render_settings"])
        source_mesh = box.inspect()["mesh"]
        app.save(source)

        comparisons = []
        for preset, project, image in zip(PRESETS, projects, images):
            assert app.apply_light_preset(preset) == {"ids": []}
            current = app.inspect()
            assert nonlighting(current["render_settings"]) == expected_nonlighting
            assert box.inspect()["mesh"] == source_mesh
            app.save(project)
            job = app.render_start(image, overwrite=overwrite)
            status = app.wait_render(job["job_id"], timeout=300)
            assert status["state"] == "completed", status
            comparisons.append({"preset": preset, "project": str(project), "render": str(image),
                                "digest": current["digest"],
                                "render_sha256": hashlib.sha256(image.read_bytes()).hexdigest(),
                                "light_count": len(current["render_settings"]["lights"]),
                                "environment": current["render_settings"]["environment"]})
        assert len({entry["render_sha256"] for entry in comparisons}) == len(PRESETS)
        app.apply_light_preset("studio")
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
            assert nonlighting(reopened.inspect()["render_settings"]) == expected_nonlighting
        return {"project": str(output), "source": str(source), "base": str(base),
                "command_log": str(journal), "digest": digest, "preset": "studio",
                "renders": [str(image) for image in images],
                "preset_projects": [str(project) for project in projects],
                "render_sha256": [entry["render_sha256"] for entry in comparisons],
                "presets": comparisons}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default="target/debug/ezee.exe")
    parser.add_argument("--output", type=Path, default=Path("artifacts/light-presets-model.ezee"))
    parser.add_argument("--overwrite", action="store_true")
    args = parser.parse_args()
    print(json.dumps(run_example(args.binary, args.output, overwrite=args.overwrite), indent=2))


if __name__ == "__main__":
    main()
