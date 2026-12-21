"""Create three editable, animated bars with axial limits and smooth falloff."""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "python"))
from ezee import Client  # noqa: E402


def run_example(binary: str, output: Path, *, overwrite: bool = False) -> dict:
    output = Path(output).resolve()
    if output.suffix.lower() != ".ezee":
        raise ValueError("--output must end in .ezee")
    base = output.with_name(output.stem + "-base.ezee")
    journal = output.with_suffix(".command-log.json")
    image = output.with_suffix(".png")
    report_path = output.with_suffix(".bounded-deform.json")
    if not overwrite and any(path.exists() for path in (output, base, journal, image, report_path)):
        raise FileExistsError("output exists; choose another path or use --overwrite")
    output.parent.mkdir(parents=True, exist_ok=True)
    records = []
    with Client(binary) as app:
        for index, (mode, color) in enumerate([
            ("bend", [.035, .4, .55, 1]), ("twist", [.85, .25, .04, 1]),
            ("taper", [.4, .13, .65, 1]),
        ]):
            material = mode.title() + " paint"
            app.create_material({"name": material, "base_color": color,
                                 "metallic": .2, "roughness": .35})
            bar = app.create_cylinder(mode.title() + " | limits -0.6 to 0.8 | falloff 0.2",
                                      radius=.42, depth=4, segments=4, height_segments=24)
            bar.assign_material(material)
            bar.transform({"translation": [(index - 1) * 3, 0, 2.1],
                           "rotation_degrees": [0, 0, 0], "scale": [1, 1, 1]})
            source = bar.inspect()["mesh"]
            modifier = bar.add_simple_deform(mode=mode, axis="z", angle_degrees=0,
                                             factor=0, length=2, limits=[-.6, .8],
                                             falloff=.2, name=mode.title() + " with limits")
            property_name = "simple_deform_factor" if mode == "taper" else "simple_deform_angle"
            endpoint = {"bend": 100, "twist": 200, "taper": 1.1}[mode]
            modifier.set_keyframe(property_name, 0, 0)
            modifier.set_keyframe(property_name, 24, endpoint)
            zero = bar.evaluate(frame=0)["mesh"]
            deformed = bar.evaluate(frame=24)["mesh"]
            assert zero == source
            assert deformed["vertices"] != source["vertices"]
            actual = {vertex["id"]: vertex["position"] for vertex in deformed["vertices"]}
            for vertex in source["vertices"]:
                if vertex["position"][2] <= -.6:
                    assert actual[vertex["id"]] == vertex["position"]
            assert deformed["faces"] == source["faces"]
            assert deformed["uv0"] == source["uv0"]
            assert bar.inspect()["mesh"] == source
            bar.add_weighted_normal()
            authored = modifier.data()["data"]
            records.append({"mode": mode, "object_id": int(bar), "modifier_id": int(modifier),
                            "limits": authored["limits"], "falloff": authored["falloff"],
                            "unchanged_lower_region": True, "source_cage_unchanged": True,
                            "animation_changes_geometry": True})
        app.create_material({"name": "Ground", "base_color": [.055, .065, .08, 1],
                             "metallic": .05, "roughness": .65})
        app.create_plane("Ground", width=18, length=12).assign_material("Ground")
        app.set_animation_settings({"frame_start": 0, "frame_end": 24, "frame_rate": 24})
        settings = app.inspect()["render_settings"]
        settings.update(width=480, height=320, samples=4, max_bounces=2, seed=42)
        settings["camera"].update(position=[8, -15, 8], target=[0, 0, 2], fov_degrees=37)
        app.set_render_settings(settings)
        app.set_frame(24)
        app.object_handle(records[0]["object_id"]).select()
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
            job = reopened.render_start(image, overwrite=overwrite)
            status = reopened.wait_render(job["job_id"], timeout=300)
            assert status["state"] == "completed", status
            assert reopened.inspect()["digest"] == digest
    report = {"project": str(output), "base": str(base), "command_log": str(journal),
              "render": str(image), "render_sha256": hashlib.sha256(image.read_bytes()).hexdigest(),
              "digest": digest, "modifiers": records, "save_reopen_replay_match": True}
    report_path.write_text(json.dumps(report, indent=2), encoding="utf-8")
    return report


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default="target/debug/ezee.exe")
    parser.add_argument("--output", type=Path, default=Path("artifacts/bounded-deform-model.ezee"))
    parser.add_argument("--overwrite", action="store_true")
    args = parser.parse_args()
    print(json.dumps(run_example(args.binary, args.output, overwrite=args.overwrite), indent=2))
