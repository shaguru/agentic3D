"""Build, inspect, save/reopen, and render a non-destructive Array modifier."""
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
    parser.add_argument("--output", type=Path, default=Path("artifacts/array-model.ezee"))
    parser.add_argument("--overwrite", action="store_true")
    args = parser.parse_args()
    project = args.output.resolve()
    render = project.with_suffix(".png")
    if not args.overwrite and (project.exists() or render.exists()):
        parser.error("output exists; choose a new --output or pass --overwrite")
    project.parent.mkdir(parents=True, exist_ok=True)

    with Client(args.binary) as app:
        object_id = app.create_cube("Array model", 2.0)
        modifier_id = app.add_array(object_id, count=4, offset=[2.5, 0.0, 0.0])
        settings = app.inspect()["render_settings"]
        settings.update({"width": 960, "height": 480, "samples": 8, "seed": 42})
        settings["camera"].update({"position": [8.0, -12.0, 7.0], "target": [3.75, 0.0, 0.0]})
        app.set_render_settings(settings)
        evaluated = app.evaluate(object_id)
        assert evaluated["stats"] == {
            "vertices": 32,
            "edges": 48,
            "faces": 24,
            "triangles": 48,
            "boundary_edges": 0,
        }
        digest = app.inspect()["digest"]
        app.save(project)

    with Client(args.binary, project=project) as app:
        assert app.inspect()["digest"] == digest
        metadata = app.render(render, overwrite=args.overwrite)
        print(json.dumps({
            "project": str(project),
            "modifier_id": modifier_id,
            "digest": digest,
            "evaluated": app.evaluate(object_id)["stats"],
            "render": metadata,
        }, indent=2))


if __name__ == "__main__":
    main()
