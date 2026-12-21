"""Compare keyed animation against independently authored static reference scenes."""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path

from PIL import Image, ImageChops

from ezee import Client


def pose():
    return {"translation": [0, 0, 0], "rotation_degrees": [0, 0, 0], "scale": [1, 1, 1]}


def reference_value(a, b, frame, interpolation):
    if frame >= 10:
        return b
    if frame <= 2 or interpolation == "step":
        return a
    t = (frame - 2) / 8
    if isinstance(a, list):
        return [x * (1 - t) + y * t for x, y in zip(a, b)]
    return a * (1 - t) + b * t


def compare_mesh(actual, expected):
    if actual.keys() != expected.keys():
        raise AssertionError("different mesh fields")
    error = 0.0

    def walk(a, b):
        nonlocal error
        if isinstance(a, dict):
            if a.keys() != b.keys():
                raise AssertionError("different mesh dictionary keys")
            for key in a:
                walk(a[key], b[key])
        elif isinstance(a, list):
            if len(a) != len(b):
                raise AssertionError("different mesh collection sizes")
            for x, y in zip(a, b):
                walk(x, y)
        elif isinstance(a, float) or isinstance(b, float):
            error = max(error, abs(a - b))
            if abs(a - b) > 0.00005:
                raise AssertionError(f"geometry differs: {a} versus {b}")
        elif a != b:
            raise AssertionError(f"mesh identity/attribute differs: {a} versus {b}")

    walk(actual, expected)
    return error


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default="target/release/ezee.exe")
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()
    output = args.output.resolve()
    output.mkdir(parents=True, exist_ok=False)
    frames = [0, 2, 3, 5, 9, 10, 12]
    cases = [("bevel_width", "modifier", "width", .0625, .25)]
    for group, field, endpoints in (
            ("translation", "translation", (-.5, .75)),
            ("rotation", "rotation_degrees", (-30, 60)),
            ("scale", "scale", (.5, 1.5))):
        for axis in "xyz":
            cases.append((f"transform_{group}_{axis}", "modifier",
                          (field, "xyz".index(axis)), *endpoints))
    for prop, a, b in (
            ("base_color", [.125, .25, .75], [.75, .125, .25]),
            ("metallic", 0, 1), ("roughness", .125, .875),
            ("emission_color", [.25, .125, 0], [.125, .25, .5]),
            ("emission_strength", 0, 2), ("ambient_occlusion", .125, 1)):
        cases.append((prop, "material", prop, a, b))
    evaluations = renders = pixels = 0
    geometry_error = 0.0
    pixel_error = 0
    records = []

    def setup(app):
        obj = app.create_cube("Reference subject")
        obj.uv_box_project()
        app.create_material({"name": "Paint", "base_color": [.125, .25, .5, .75],
                             "metallic": .25, "roughness": .5,
                             "emission_color": [.125, .25, .5],
                             "emission_strength": .25, "ambient_occlusion": .75})
        obj.assign_material("Paint")
        bevel = obj.add_bevel(.125, segments=3)
        obj.add_weighted_normal()
        xform = obj.add_transform(pose())
        settings = app.inspect()["render_settings"]
        settings.update(width=48, height=36, samples=2, max_bounces=1, seed=57)
        app.set_render_settings(settings)
        return obj, bevel, xform

    for prop, kind, field, a, b in cases:
        for interpolation in ("linear", "step"):
            with Client(args.binary) as animated, Client(args.binary) as static:
                obj, bevel, xform = setup(animated)
                ref, ref_bevel, ref_xform = setup(static)
                if kind == "material":
                    target = {"type": "material", "material": "Paint", "property": prop}
                else:
                    modifier = bevel if prop == "bevel_width" else xform
                    target = modifier.property_target(prop)
                animated.set_property_keyframe(target, 2, a, interpolation)
                animated.set_property_keyframe(target, 10, b, interpolation)
                before = animated.inspect()
                source = obj.inspect()
                for frame in frames:
                    value = reference_value(a, b, frame, interpolation)
                    if kind == "material":
                        material = static.material("Paint")["material"]
                        material[field] = value + [material["base_color"][3]] if field == "base_color" else value
                        static.set_material("Paint", material)
                    else:
                        ref_modifier = ref_bevel if prop == "bevel_width" else ref_xform
                        entry = ref_modifier.data()
                        if isinstance(field, tuple):
                            entry["data"]["transform"][field[0]][field[1]] = value
                        else:
                            entry["data"][field] = value
                        ref_modifier.set(entry)
                    for target_name in ("viewport", "render"):
                        actual_mesh = obj.evaluate(target_name, frame)["mesh"]
                        expected_mesh = ref.evaluate(target_name, frame)["mesh"]
                        geometry_error = max(geometry_error, compare_mesh(actual_mesh, expected_mesh))
                        evaluations += 1
                    path_a, path_b = output / "animated.png", output / "static.png"
                    animated.render(path_a, frame=frame, overwrite=True)
                    static.render(path_b, frame=frame, overwrite=True)
                    with Image.open(path_a) as image_a, Image.open(path_b) as image_b:
                        difference = ImageChops.difference(image_a.convert("RGB"), image_b.convert("RGB"))
                        observed = max(high for low, high in difference.getextrema())
                        if observed > 1:
                            raise AssertionError(f"render differs for {prop}/{interpolation}/{frame}: {observed}")
                        pixel_error = max(pixel_error, observed)
                        pixels += image_a.width * image_a.height
                    renders += 1
                after = animated.inspect()
                assert before["digest"] == after["digest"], "explicit-frame reads mutated scene"
                assert before["revision"] == after["revision"], "explicit-frame reads changed revision"
                assert source == obj.inspect(), "property sampling changed base object data"
                records.append({"property": prop, "interpolation": interpolation, "frames": frames})
    report = {"cases": len(records), "mesh_comparisons": evaluations,
              "render_comparisons": renders, "compared_pixels": pixels,
              "maximum_geometry_error": geometry_error,
              "maximum_pixel_channel_error": pixel_error,
              "last_reference_sha256": hashlib.sha256((output / "static.png").read_bytes()).hexdigest(),
              "records": records}
    (output / "verification.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(json.dumps({key: value for key, value in report.items() if key != "records"}, indent=2))


if __name__ == "__main__":
    main()
