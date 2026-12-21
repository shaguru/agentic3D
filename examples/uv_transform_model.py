"""Build a textured UV0 scene and compare all-face versus scoped UV transforms."""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import shutil

from ezee import Client


def run_example(binary: str, output: Path, *, overwrite: bool = False,
                width: int = 640, height: int = 360, samples: int = 4) -> dict:
    output = output.resolve()
    source = output.with_name(output.stem + "-source.ezee")
    base = output.with_name(output.stem + "-base.ezee")
    journal = output.with_suffix(".command-log.json")
    before_image = output.with_name(output.stem + "-frame-000.png")
    after_image = output.with_name(output.stem + "-frame-001.png")
    texture = output.parent / "textures" / "checker.png"
    paths = (output, source, base, journal, before_image, after_image)
    if not overwrite and any(path.exists() for path in paths):
        raise FileExistsError("output exists; use --overwrite to replace this example")
    output.parent.mkdir(parents=True, exist_ok=True)
    texture.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(Path(__file__).resolve().parents[1] / "assets/textures/checker.png", texture)

    with Client(binary) as app:
        obj = app.create_cube("UV transform showcase")
        app.uv_box_project(obj)
        app.create_material({
            "name": "Checker", "base_color": [1, 1, 1, 1],
            "metallic": .05, "roughness": .5,
            "base_color_texture": {"path": "textures/checker.png", "color_space": "srgb"},
        })
        obj.assign_material("Checker")
        app.add_bevel(obj, .08, segments=3)
        settings = app.inspect()["render_settings"]
        settings.update(width=width, height=height, samples=samples, seed=42)
        settings["camera"].update(position=[5, -7, 4.5], target=[0, 0, 0], fov_degrees=42)
        app.set_render_settings(settings)
        app.save(source)
        source_digest = app.inspect()["digest"]
        source_report = app.assets()["assets"][0]
        with Client(binary, project=source) as source_client:
            job = source_client.render_start(before_image, overwrite=overwrite)
            status = source_client.wait_render(job["job_id"], timeout=300)
            assert status["state"] == "completed", status

        before_mesh = obj.evaluate()["mesh"]
        source_mesh = obj.inspect()["mesh"]
        all_faces = set(source_mesh["uv0"])
        obj.uv_transform(translation=[.12, .24], rotation_degrees=28,
                         scale=[.72, 1.12], pivot=[.5, .5])
        mapped_face = source_mesh["faces"][0]["id"]
        obj.uv_transform([mapped_face], rotation_degrees=-17, pivot=[.5, .5])
        after_mesh = obj.evaluate()["mesh"]
        assert after_mesh["vertices"] == before_mesh["vertices"]
        assert after_mesh["faces"] == before_mesh["faces"]
        assert set(after_mesh["uv0"]) == set(before_mesh["uv0"])
        assert set(obj.inspect()["mesh"]["uv0"]) == all_faces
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
            assert reopened.assets()["assets"][0]["content_digest"] == source_report["content_digest"]
            job = reopened.render_start(after_image, overwrite=overwrite)
            status = reopened.wait_render(job["job_id"], timeout=300)
            assert status["state"] == "completed", status
            assert reopened.evaluate(obj)["mesh"]["vertices"] == before_mesh["vertices"]
        hashes = [hashlib.sha256(path.read_bytes()).hexdigest() for path in (before_image, after_image)]
        assert hashes[0] != hashes[1], "UV endpoint renders must differ"
        return {
            "project": str(output), "source": str(source), "base": str(base),
            "command_log": str(journal),
            "renders": [str(before_image), str(after_image)],
            "render_sha256": hashes, "digest": digest,
            "source_digest": source_digest, "object_id": int(obj),
            "scoped_face_id": int(mapped_face), "mapped_face_count": len(all_faces),
            "texture": str(texture), "texture_digest": source_report["content_digest"],
        }


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default="target/debug/ezee.exe")
    parser.add_argument("--output", type=Path, default=Path("artifacts/uv-transform-model.ezee"))
    parser.add_argument("--overwrite", action="store_true")
    args = parser.parse_args()
    print(json.dumps(run_example(args.binary, args.output, overwrite=args.overwrite), indent=2))


if __name__ == "__main__":
    main()
