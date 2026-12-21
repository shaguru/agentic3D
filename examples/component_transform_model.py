"""Build, save/reopen, and render a component-edited tapered box."""
from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "python"))
from ezee import Client  # noqa: E402


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default="target/debug/ezee.exe" if sys.platform == "win32" else "target/debug/ezee")
    parser.add_argument("--output", type=Path, default=Path("artifacts/component-transform-model.ezee"))
    parser.add_argument("--overwrite", action="store_true")
    args = parser.parse_args()
    project = args.output.resolve()
    render = project.with_suffix(".png")
    if not args.overwrite and (project.exists() or render.exists()):
        parser.error("output exists; choose a new --output or pass --overwrite")
    project.parent.mkdir(parents=True, exist_ok=True)

    with Client(args.binary) as app:
        object_id = app.create_cube("Component-edited tapered box", 2.0)
        app.command("mesh.select_faces", object_id=object_id, face_ids=[10])
        source = app.object(object_id)["mesh"]
        result = app.transform_components(object_id, {"faces": [10]}, {
            "translation": [0.25, 0.0, 0.7],
            "rotation_degrees": [0.0, 0.0, 0.0],
            "scale": [0.65, 0.65, 1.0],
        }, space="local")
        edited = app.object(object_id)["mesh"]
        assert edited["faces"] == source["faces"]
        assert result["vertex_ids"] == [5, 6, 7, 8]
        digest = app.inspect()["digest"]
        app.undo()
        assert app.object(object_id)["mesh"] == source
        app.redo()
        assert app.inspect()["digest"] == digest
        app.command("material.create", material={
            "name": "Teal", "base_color": [0.035, 0.3, 0.38, 1.0],
            "metallic": 0.2, "roughness": 0.35,
        })
        app.command("material.assign", object_id=object_id, material="Teal")
        settings = app.inspect()["render_settings"]
        settings.update({"width": 640, "height": 480, "samples": 8, "seed": 42})
        settings["camera"].update({"position": [5.0, -7.0, 5.0], "target": [0.0, 0.0, 0.35]})
        app.set_render_settings(settings)
        digest = app.inspect()["digest"]
        app.save(project)

    with Client(args.binary, project=project) as app:
        assert app.inspect()["digest"] == digest
        metadata = app.render(render, overwrite=args.overwrite)
        print(json.dumps({"project": str(project), "digest": digest, "render": metadata}, indent=2))


if __name__ == "__main__":
    main()
