"""Pack two intact UV islands, with editable source and replayable history."""
from __future__ import annotations

import argparse
import json
from pathlib import Path
import shutil

from ezee import Client


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default="target/debug/ezee.exe")
    parser.add_argument("--output", type=Path, default=Path("artifacts/uv-island-pack-model.ezee"))
    parser.add_argument("--overwrite", action="store_true")
    args = parser.parse_args()
    output = args.output.resolve()
    source = output.with_name(output.stem + "-source.ezee")
    base = output.with_name(output.stem + "-base.ezee")
    journal = output.with_suffix(".command-log.json")
    image = output.with_suffix(".png")
    texture = output.parent / "textures" / "island-pack-checker.png"
    if not args.overwrite and any(path.exists() for path in (output, source, base, journal, image, texture)):
        parser.error("output exists; use --overwrite to replace this example")
    texture.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(Path(__file__).resolve().parents[1] / "assets/textures/checker.png", texture)
    with Client(args.binary) as app:
        strip = app.create_plane("Pack two intact UV islands", width=6, length=2, segments_x=3)
        mesh = strip.inspect()["mesh"]
        faces = [face["id"] for face in mesh["faces"]]
        last = faces[-1]
        app.uv_set(strip, [{"face_id": last, "corners": [
            [uv[0] + 3, uv[1] + 2] for uv in mesh["uv0"][str(last)]]}])
        app.create_material({"name": "Island checker", "base_color": [1.0] * 4,
            "metallic": 0.0, "roughness": 0.7,
            "base_color_texture": {"path": "textures/island-pack-checker.png", "color_space": "srgb"}})
        strip.assign_material("Island checker")
        settings = app.inspect()["render_settings"]
        settings.update(width=720, height=400, samples=4, seed=11)
        settings["camera"].update(position=[4, -6, 7], target=[0, 0, 0], fov_degrees=45)
        app.set_render_settings(settings)
        app.save(source)
        before = app.inspect()["digest"]
        source_mesh = strip.inspect()["mesh"]
        strip.uv_pack_islands(padding=0.08)
        packed = strip.inspect()["mesh"]
        assert packed["vertices"] == source_mesh["vertices"]
        assert packed["faces"] == source_mesh["faces"]
        # Common mesh vertices on the first island keep exactly common UVs.
        corner_values = {}
        for face in packed["faces"][:2]:
            for vertex, uv in zip(face["vertices"], packed["uv0"][str(face["id"])]):
                if vertex in corner_values:
                    assert corner_values[vertex] == uv
                corner_values[vertex] = uv
        digest = app.inspect()["digest"]
        app.undo()
        assert app.inspect()["digest"] == before
        app.redo()
        assert app.inspect()["digest"] == digest
        app.save(output)
        log = app.command_log()
        base.write_text(json.dumps(log["base"], indent=2), encoding="utf-8")
        app.save_command_log(journal, overwrite=args.overwrite)
        with Client(args.binary, project=base) as replay:
            replay.replay_command_log(log)
            assert replay.inspect()["digest"] == digest
        with Client(args.binary, project=output) as reopened:
            assert reopened.inspect()["digest"] == digest
            assert all(item["status"] == "ready" for item in reopened.assets()["assets"])
            reopened.render(image, overwrite=args.overwrite)
    print(json.dumps({"project": str(output), "source": str(source), "base": str(base),
        "command_log": str(journal), "render": str(image), "digest": digest,
        "object_id": int(strip), "connected_island_faces": faces[:2], "separate_island_faces": faces[2:]}, indent=2))


if __name__ == "__main__":
    main()
