"""Unwrap a curved cylinder patch with LSCM, pack, and verify history/replay."""
from __future__ import annotations
import argparse
import json
import math
from pathlib import Path
import shutil
from ezee import Client


def cylinder_mesh(columns=8, rows=3):
    """A developable open patch with deliberately nonuniform initial UVs."""
    vertices, faces, uv0 = [], [], {}
    for row in range(rows + 1):
        for col in range(columns + 1):
            angle = -1.2 + 2.4 * col / columns
            vertices.append({"id": 1 + row * (columns + 1) + col,
                             "position": [2 * math.sin(angle), -2 * math.cos(angle),
                                          3 * (row / rows - 0.5)]})
    next_id = len(vertices) + 1
    for row in range(rows):
        for col in range(columns):
            a = 1 + row * (columns + 1) + col
            ids = [a, a + 1, a + columns + 2, a + columns + 1]
            faces.append({"id": next_id, "vertices": ids})
            uv0[str(next_id)] = [[(c / columns) ** 2, r / rows]
                                for c, r in [(col, row), (col + 1, row),
                                             (col + 1, row + 1), (col, row + 1)]]
            next_id += 1
    return {"name": "Curved cylinder chart", "vertices": vertices, "faces": faces,
            "uv0": uv0, "next_component_id": next_id}


def import_cylinder(app):
    result = app.command("scene.import_data", data={
        "objects": [{"name": "Conformal cylinder", "mesh": cylinder_mesh(),
                     "transform": {"translation": [0, 0, 0], "rotation_degrees": [0, 0, 0],
                                   "scale": [1, 1, 1]}, "material": None,
                     "transform_keyframes": []}],
        "materials": [], "render_camera": None, "lights": [],
        "frame_rate": None, "current_frame": None})
    return app.object_handle(result["object_ids"][0])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default="target/debug/ezee.exe")
    parser.add_argument("--output", type=Path, default=Path("artifacts/conformal-uv-model.ezee"))
    parser.add_argument("--overwrite", action="store_true")
    args = parser.parse_args()
    output = args.output.resolve()
    source = output.with_name(output.stem + "-source.ezee")
    base = output.with_name(output.stem + "-base.ezee")
    journal, image = output.with_suffix(".command-log.json"), output.with_suffix(".png")
    layout = output.with_suffix(".uv.svg")
    if not args.overwrite and any(path.exists() for path in [output, source, base, journal, image, layout]):
        parser.error("output exists; use --overwrite to replace this example")
    output.parent.mkdir(parents=True, exist_ok=True)
    texture = output.parent / "textures/conformal-checker.png"
    texture.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(Path(__file__).resolve().parents[1] / "assets/textures/checker.png", texture)
    with Client(args.binary) as app:
        cylinder = import_cylinder(app)
        app.create_material({"name": "Conformal checker", "base_color": [1, 1, 1, 1],
                             "roughness": 0.7, "metallic": 0,
                             "base_color_texture": {"path": "textures/conformal-checker.png",
                                                    "color_space": "srgb"}})
        cylinder.assign_material("Conformal checker")
        settings = app.inspect()["render_settings"]
        settings.update(width=640, height=480, samples=8, seed=17)
        settings["camera"].update(position=[4, -7, 3], target=[0, -1.3, 0])
        app.set_render_settings(settings)
        app.save(source)
        before, original = app.inspect()["digest"], cylinder.inspect()["mesh"]
        cylinder.uv_unwrap_conformal()
        unwrapped = cylinder.inspect()["mesh"]
        assert unwrapped["vertices"] == original["vertices"] and unwrapped["faces"] == original["faces"]
        assert unwrapped["uv0"] != original["uv0"]
        flattened = app.inspect()["digest"]
        app.undo()
        assert app.inspect()["digest"] == before
        app.redo()
        assert app.inspect()["digest"] == flattened
        cylinder.uv_pack_islands(padding=0.04)
        after = app.inspect()["digest"]
        app.save(output)
        log = app.command_log()
        base.write_text(json.dumps(log["base"], indent=2), encoding="utf-8")
        app.save_command_log(journal, overwrite=args.overwrite)
        with Client(args.binary, project=base) as replay:
            replay.replay_command_log(log)
            assert replay.inspect()["digest"] == after
        with Client(args.binary, project=output) as reopened:
            assert reopened.inspect()["digest"] == after
            assert all(asset["status"] == "ready" for asset in reopened.assets()["assets"])
            render = reopened.render(image, overwrite=args.overwrite)
        polygons = []
        packed = cylinder.inspect()["mesh"]["uv0"]
        for values in packed.values():
            points = " ".join(f"{20 + u*560:.4f},{580-v*560:.4f}" for u, v in values)
            polygons.append(f'<polygon points="{points}" fill="#3d8980" fill-opacity="0.16" stroke="#a9ece2"/>')
        layout.write_text('<svg xmlns="http://www.w3.org/2000/svg" width="600" height="600" viewBox="0 0 600 600">'
                          '<rect width="600" height="600" fill="#161c26"/>' + "".join(polygons) + '</svg>', encoding="utf-8")
    print(json.dumps({"project": str(output), "source": str(source), "base": str(base),
                      "command_log": str(journal), "uv_layout": str(layout), "digest": after,
                      "faces": len(original["faces"]), "render": render}, indent=2))


if __name__ == "__main__":
    main()
