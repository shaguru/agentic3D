"""Create a portable glTF morph + transform animation through the Python SDK.

Run from the repository root with PYTHONPATH=python, for example:
    python examples/gltf_morph_model.py --binary target/debug/ezee.exe

The two targets explicitly list disjoint source vertices. Native overlapping
target precedence cannot yet be represented by glTF's additive morph weights;
use set_shape_key_vertices() to keep these authored vertex lists sparse.
"""
from __future__ import annotations

import argparse
import json
from pathlib import Path

from ezee import Client


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default="target/debug/ezee.exe")
    parser.add_argument("--output", type=Path,
                        default=Path("artifacts/gltf-morph-model.ezee"))
    args = parser.parse_args()
    args.output.parent.mkdir(parents=True, exist_ok=True)

    with Client(args.binary) as app:
        cube = app.create_cube("Two-target morph cube", size=2.0)
        app.set_animation_settings({"frame_start": 0.0, "frame_end": 48.0,
                                    "frame_rate": 24.0})
        app.uv_box_project(cube)
        app.create_material({"name": "Copper", "base_color": [0.55, 0.16, 0.055, 1.0],
                             "metallic": 0.7, "roughness": 0.32})
        app.create_material({"name": "Blue cap", "base_color": [0.025, 0.23, 0.5, 1.0],
                             "metallic": 0.4, "roughness": 0.28})
        app.assign_material(cube, "Copper")
        app.add_material_slot(cube, "Blue cap")
        app.assign_face_material(cube, [10], 0)

        vertices = app.object(cube)["mesh"]["vertices"]
        for name, side, offset, keys in [
            ("Lift top", 1, 0.8, [(0.0, 0.0), (24.0, 1.0), (48.0, 0.0)]),
            ("Lower base", -1, -0.5, [(0.0, 0.0), (12.0, 0.0),
                                      (36.0, 1.0), (48.0, 0.0)]),
        ]:
            shape = app.add_shape_key(cube, name)
            targets = []
            for vertex in vertices:
                if vertex["position"][2] * side > 0.0:
                    target = list(vertex["position"])
                    target[2] += offset
                    targets.append({"vertex_id": vertex["id"], "position": target})
            app.set_shape_key_vertices(cube, shape, targets)
            for frame, weight in keys:
                app.set_shape_key_keyframe(cube, shape, frame, weight,
                                           interpolation="linear")

        for frame, translation, rotation in [
            (0.0, [-1.0, 0.0, 0.0], [0.0, 0.0, -20.0]),
            (24.0, [1.0, 0.0, 0.4], [0.0, 0.0, 20.0]),
            (48.0, [-1.0, 0.0, 0.0], [0.0, 0.0, -20.0]),
        ]:
            app.set_transform_keyframe(cube, frame, {
                "translation": translation,
                "rotation_degrees": rotation,
                "scale": [1.0, 1.0, 1.0],
            }, interpolation="linear")

        app.set_frame(18.0)
        app.save(args.output)
        output_gltf = args.output.with_suffix(".gltf")
        export = app.export_gltf(output_gltf)
        document = json.loads(output_gltf.read_text(encoding="utf-8"))
        print(json.dumps({
            "project": str(args.output),
            "gltf": str(output_gltf),
            "export": export,
            "target_names": document["meshes"][0]["extras"]["targetNames"],
            "default_weights_at_frame_18": document["meshes"][0]["weights"],
            "animation_channels": [channel["target"]["path"]
                                   for channel in document["animations"][0]["channels"]],
        }, indent=2))


if __name__ == "__main__":
    main()
