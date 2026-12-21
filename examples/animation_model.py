"""Build and render a small deterministic transform/shape-key animation."""
from __future__ import annotations

import argparse
from pathlib import Path

from ezee import Client


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", default="target/debug/ezee.exe")
    parser.add_argument("--output", type=Path, default=Path("artifacts/animation.ezee"))
    args = parser.parse_args()

    args.output.parent.mkdir(parents=True, exist_ok=True)
    with Client(args.binary) as app:
        cube = app.create_cube("Animated cube")
        app.set_transform_keyframe(cube, 0.0, {
            "translation": [0.0, 0.0, 0.0],
            "rotation_degrees": [0.0, 0.0, 0.0],
            "scale": [1.0, 1.0, 1.0],
        })
        app.set_transform_keyframe(cube, 20.0, {
            "translation": [2.0, 0.0, 1.0],
            "rotation_degrees": [0.0, 45.0, 0.0],
            "scale": [1.2, 1.2, 1.2],
        })
        shape_key = app.add_shape_key(cube, "Lift corner")
        vertex = next(vertex for vertex in app.object(cube)["mesh"]["vertices"]
                      if vertex["id"] == 7)
        target = list(vertex["position"])
        target[2] += 1.0
        app.set_shape_key_vertices(cube, shape_key, [{
            "vertex_id": vertex["id"], "position": target,
        }])
        app.set_shape_key_keyframe(cube, shape_key, 0.0, 0.0)
        app.set_shape_key_keyframe(cube, shape_key, 20.0, 1.0)
        app.set_frame(10.0)
        app.save(args.output)
        render_path = args.output.with_suffix(".png")
        metadata = app.render(render_path, frame=10.0, overwrite=True)
        print({"project": str(args.output), "render": metadata})


if __name__ == "__main__":
    main()
