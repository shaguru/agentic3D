"""Create a project with a portable base-color texture and UV-aware Bevel."""
import argparse
from pathlib import Path
import shutil
import sys

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "python"))
from ezee import Client


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default=str(ROOT / "target" / "debug" /
        ("ezee.exe" if sys.platform == "win32" else "ezee")))
    parser.add_argument("--output", type=Path, default=ROOT / "artifacts" / "texture-model.ezee")
    args = parser.parse_args()
    path = args.output.resolve()
    texture = path.parent / "textures" / "checker.png"
    texture.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(ROOT / "assets" / "textures" / "checker.png", texture)
    with Client(args.binary) as app:
        obj = app.create_cube("Textured Bevel")
        app.uv_box_project(obj)
        caps = app.inset(obj, [10], .2)
        app.extrude(obj, caps, .5)
        # Edit existing UV0 face corners without changing the source geometry.
        # Empty/omitted face IDs target every mapped face; an explicit list
        # scopes the operation to those mapped source faces.
        obj.uv_transform(rotation_degrees=30, scale=[.65, 1.1],
                          translation=[.125, .25], pivot=[.5, .5])
        mapped_face = obj.inspect()["mesh"]["faces"][0]["id"]
        app.uv_transform(obj, [mapped_face], rotation_degrees=-15, pivot=[.5, .5])
        app.add_bevel(obj, .04)
        app.create_material({"name": "Checker", "base_color": [1, 1, 1, 1],
            "metallic": .05, "roughness": .5,
            "base_color_texture": {"path": "textures/checker.png", "color_space": "srgb"}})
        app.assign_material(obj, "Checker")
        app.save(path)
        report = app.assets()["assets"][0]
        assert report["status"] == "ready" and not report["objects_without_complete_uv0"]
        render = app.render(path.with_suffix(".png"))
        assert render["triangles"] > 0
        mesh = app.evaluate(obj)["mesh"]
        assert len(mesh["uv0"]) == len(mesh["faces"])
        digest = app.inspect()["digest"]
    with Client(args.binary, project=path) as reopened:
        assert reopened.inspect()["digest"] == digest
        assert reopened.assets()["assets"][0]["content_digest"] == report["content_digest"]
    print(f"Saved {path}\nTexture: {report['dimensions']}, digest {report['content_digest']}\nRender: {render['width']}x{render['height']}, digest {render['digest']}")


if __name__ == "__main__":
    main()
