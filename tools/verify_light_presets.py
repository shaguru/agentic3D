"""Compare preset rendering with explicit lighting from the frozen design values.

Uses a saved source scene twice, and checks raw PNG pixels, preservation, and
glTF light values without calling the preset helper for the reference scene.
"""
from __future__ import annotations

import argparse
import copy
import json
import math
from pathlib import Path

from PIL import Image, ImageChops

from ezee import Client


PRESETS = {
    "studio": ([.08, .10, .14], [
        ("Studio Key", [4, -4, 6], [1, .95, .9], 250),
        ("Studio Fill", [-4, -2, 3], [.75, .85, 1], 90)]),
    "three_point": ([.015, .02, .03], [
        ("Key", [4, -4, 5], [1, .88, .75], 300),
        ("Fill", [-4, -2, 2], [.65, .8, 1], 80),
        ("Rim", [1, 4, 5], [1, 1, 1], 400)]),
    "product": ([.18, .18, .18], [
        ("Product Key", [3, -4, 5], [1, 1, 1], 350),
        ("Product Fill", [-4, -2, 3], [1, 1, 1], 225)]),
    "overcast": ([.35, .4, .5], [
        ("Overcast Sky", [0, -1, 8], [.9, .95, 1], 100)]),
}


def close(actual, expected):
    if isinstance(expected, dict):
        assert actual.keys() == expected.keys(), (actual, expected)
        for key in expected:
            close(actual[key], expected[key])
    elif isinstance(expected, (tuple, list)):
        assert len(actual) == len(expected), (actual, expected)
        for left, right in zip(actual, expected):
            close(left, right)
    elif isinstance(expected, (int, float)):
        assert math.isclose(actual, expected, abs_tol=1e-6, rel_tol=1e-6), (actual, expected)
    else:
        assert actual == expected, (actual, expected)


def content(scene):
    return {key: value for key, value in scene.items()
            if key not in {"render_settings", "revision", "digest"}}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default="target/release/ezee.exe")
    parser.add_argument("--source", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    output = args.output.resolve()
    output.mkdir(parents=True, exist_ok=False)
    records = []
    compared_pixels = 0
    for preset, (environment, values) in PRESETS.items():
        lights = [dict(name=name, position=position, color=color, intensity=intensity)
                  for name, position, color, intensity in values]
        with Client(args.binary, project=args.source.resolve()) as actual, \
                Client(args.binary, project=args.source.resolve()) as reference:
            settings = actual.inspect()["render_settings"]
            settings.update(width=192, height=128, samples=3, seed=103, max_bounces=2)
            actual.set_render_settings(settings)
            reference.set_render_settings(settings)
            before = actual.inspect()
            explicit = copy.deepcopy(settings)
            explicit.update(environment=environment, lights=lights)
            actual.apply_light_preset(preset)
            reference.set_render_settings(explicit)
            after = actual.inspect()
            close(after["render_settings"], explicit)
            assert content(after) == content(before)
            for key in settings.keys() - {"lights", "environment"}:
                assert after["render_settings"][key] == before["render_settings"][key]
            digest = after["digest"]
            paths = [output / f"{preset}-{variant}.png"
                     for variant in ("preset", "explicit", "repeat")]
            rendered = actual.render(paths[0])
            reference.render(paths[1])
            actual.apply_light_preset(preset)
            assert actual.inspect()["digest"] == digest
            actual.render(paths[2])
            with Image.open(paths[0]) as first:
                first_rgb = first.convert("RGB")
            for path in paths[1:]:
                with Image.open(path) as second:
                    assert ImageChops.difference(first_rgb, second.convert("RGB")).getbbox() is None
                compared_pixels += first_rgb.width * first_rgb.height
            export_path = output / f"{preset}.gltf"
            report = actual.export_gltf(export_path)
            # The fixture deliberately carries bevel/weighted-normal modifiers;
            # glTF correctly reports their evaluated-geometry bake. Lighting
            # itself must not add warnings or lose a light.
            assert all("modifiers were baked into exported render geometry" in warning
                       for warning in report["warnings"]), report
            gltf = json.loads(export_path.read_text(encoding="utf-8"))
            exported = gltf["extensions"]["KHR_lights_punctual"]["lights"]
            assert len(exported) == len(lights)
            for index, light in enumerate(lights):
                node = next(node for node in gltf["nodes"]
                            if node.get("extensions", {}).get("KHR_lights_punctual", {}).get("light") == index)
                close(node["translation"], light["position"])
                close(exported[index]["color"], light["color"])
                close(exported[index]["intensity"], light["intensity"])
                assert exported[index]["name"] == light["name"]
                assert exported[index]["type"] == "point"
            records.append({"preset": preset, "lights": len(lights),
                            "render_digest": rendered["digest"], "differing_pixels": 0})
    assert len({record["render_digest"] for record in records}) == len(PRESETS)
    result = {"cases": records, "comparisons": len(PRESETS) * 2,
              "compared_pixels": compared_pixels, "differing_pixels": 0,
              "preservation": "passed", "gltf_lights": "passed"}
    (output / "verification.json").write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
