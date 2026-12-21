"""Build and render a three-operation box Boolean comparison."""
from __future__ import annotations

import argparse
import json
from pathlib import Path

from ezee import Client


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default="target/debug/ezee.exe")
    parser.add_argument("--output", type=Path, default=Path("artifacts/boolean-boxes-model.ezee"))
    parser.add_argument("--overwrite", action="store_true")
    args = parser.parse_args()
    image = args.output.with_suffix(".png")
    source = args.output.with_name(args.output.stem + "-source.ezee")
    journal = args.output.with_suffix(".command-log.json")
    if not args.overwrite and any(path.exists() for path in [args.output, image, source, journal]):
        parser.error("output exists; use --overwrite to replace the example")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    reports = []
    with Client(args.binary) as app:
        operands = []
        for x, operation, color in [
            (-3.4, "union", [.035, .30, .38, 1.0]),
            (0.0, "intersection", [.48, .19, .06, 1.0]),
            (3.4, "difference", [.25, .10, .38, 1.0]),
        ]:
            material = operation.title()
            app.create_material({"name": material, "base_color": color, "metallic": .15, "roughness": .35})
            pair = []
            for side, offset in [("target", [x, 0.0, 0.0]), ("operand", [x + 1.0, .5, .5])]:
                obj = app.create_cube(f"{operation.title()} {side}", size=2.0)
                app.transform_components(obj, {"vertices": list(range(1, 9))}, {
                    "translation": offset, "rotation_degrees": [0.0, 0.0, 0.0], "scale": [1.0, 1.0, 1.0],
                })
                app.uv_box_project(obj)
                obj.assign_material(material)
                pair.append(int(obj))
            operands.append((operation, *pair))
        settings = app.inspect()["render_settings"]
        settings.update(width=960, height=420, samples=8, seed=42)
        settings["camera"].update(position=[7, -15, 10], target=[.5, .1, .1], fov_degrees=35)
        app.set_render_settings(settings)
        app.command("scene.select_object", id=operands[0][1])
        app.save(source)
        for operation, target, operand in operands:
            result = app.commands.mesh_boolean_boxes(target_object_id=target, operand_object_id=operand, operation=operation)
            assert result["mesh"]["boundary_edges"] == 0
            expected_volume = {"union": 13.75, "intersection": 2.25, "difference": 5.75}[operation]
            assert abs(result["mesh"]["volume"] - expected_volume) < 1.0e-5
            reports.append(result)
        app.save(args.output)
        digest = app.inspect()["digest"]
        app.save_command_log(journal, overwrite=args.overwrite)
        with Client(args.binary, project=args.output) as reopened:
            assert reopened.inspect()["digest"] == digest
            reopened.render(image, overwrite=args.overwrite)
    print(json.dumps({"project": str(args.output), "source": str(source), "render": str(image),
                      "journal": str(journal), "digest": digest, "operations": reports}, indent=2))


if __name__ == "__main__":
    main()
