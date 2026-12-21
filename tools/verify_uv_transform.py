"""Check UV orientation against independently transformed image pixels.

For integral scales/cardinal rotations, transform UVs in one scene and bake
the same mapping into a reference PNG in another. Repeating bilinear sampling
must produce the same rendered pixels, without deriving reference UV arrays.
"""
from __future__ import annotations

import argparse
import json
import math
from pathlib import Path

from PIL import Image, ImageChops

from ezee import Client


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default="target/release/ezee.exe")
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    root = args.output.resolve()
    root.mkdir(parents=True, exist_ok=False)
    size = 32
    original = Image.new("RGB", (size, size))
    for y in range(size):
        for x in range(size):
            original.putpixel((x, y), ((x*7+y*3) % 256, (y*5+x*2) % 256,
                                      220 if (x//4+y//8) % 2 else 35))
    original.save(root / "original.png")
    cases = [
        ("offset", 0, [1, 1], [.25, .375]),
        ("quarter", 90, [1, 1], [0, 0]),
        ("half", 180, [1, 1], [0, 0]),
        ("clockwise", -90, [1, 1], [0, 0]),
        ("mirror_u", 0, [-1, 1], [0, 0]),
        ("mirror_v", 0, [1, -1], [0, 0]),
        ("repeat_u", 0, [2, 1], [0, 0]),
        ("repeat_v", 0, [1, 3], [0, 0]),
        ("composed", 90, [-2, 3], [.25, -.375]),
    ]
    records = []
    max_pixel_error = changed_pixels = 0
    for name, angle, scale, translation in cases:
        # Pixel-center image remapping uses the inverse PIL/top-left convention
        # explicitly. Cardinal sin/cos are rounded to exact integer entries.
        sin = round(math.sin(math.radians(angle)))
        cos = round(math.cos(math.radians(angle)))
        width, height = size*abs(scale[0]), size*abs(scale[1])
        reference = Image.new("RGB", (width, height))
        for y in range(height):
            for x in range(width):
                u, v = (x+.5)/width-.5, 1-(y+.5)/height-.5
                u, v = u*scale[0], v*scale[1]
                tu, tv = .5+cos*u-sin*v+translation[0], .5+sin*u+cos*v+translation[1]
                sx, sy = math.floor((tu % 1)*size), math.floor(((1-tv) % 1)*size)
                reference.putpixel((x, y), original.getpixel((sx, sy)))
        reference_name = f"reference-{name}.png"
        reference.save(root / reference_name)
        paths = [root/f"{name}-transformed.png", root/f"{name}-image-reference.png"]
        with Client(args.binary) as edited, Client(args.binary) as static:
            subjects = []
            for app, texture, project in ((edited, "original.png", "edited.ezee"),
                                           (static, reference_name, "static.ezee")):
                obj = app.create_plane("UV reference", width=3, length=2,
                                       segments_x=2, segments_y=2)
                app.create_material({"name": "Texture", "base_color": [1, 1, 1, 1],
                                     "metallic": 0, "roughness": .6,
                                     "base_color_texture": {"path": texture, "color_space": "srgb"}})
                obj.assign_material("Texture")
                settings = app.inspect()["render_settings"]
                settings.update(width=96, height=64, samples=4, max_bounces=1, seed=91)
                settings["camera"].update(position=[1, -2, 5], target=[0, 0, 0], fov_degrees=38)
                app.set_render_settings(settings)
                app.save(root/project)
                subjects.append(obj)
            source = subjects[0].inspect()["mesh"]
            subjects[0].uv_transform(rotation_degrees=angle, scale=scale,
                                      translation=translation, pivot=[.5, .5])
            after = subjects[0].inspect()["mesh"]
            assert source["vertices"] == after["vertices"]
            assert source["faces"] == after["faces"]
            for app, path in zip((edited, static), paths):
                app.render(path)
            with Image.open(paths[0]) as a, Image.open(paths[1]) as b:
                difference = ImageChops.difference(a.convert("RGB"), b.convert("RGB"))
                maximum = max(channel[1] for channel in difference.getextrema())
                count = sum(any(channel for channel in pixel) for pixel in difference.getdata())
                assert maximum <= 1, (name, maximum, count)
                max_pixel_error = max(max_pixel_error, maximum)
                changed_pixels += count
            # Interchange must keep the sampled UV values; imported texture
            # bytes remain managed by the established glTF image path.
            gltf = root/f"{name}.gltf"
            report = edited.export_gltf(gltf)
            assert not report["warnings"], report
            with Client(args.binary) as imported:
                imported.import_gltf(gltf)
                settings = edited.inspect()["render_settings"]
                imported.set_render_settings(settings)
                round_trip = root/f"{name}-gltf.png"
                imported.render(round_trip)
                with Image.open(paths[0]) as a, Image.open(round_trip) as b:
                    difference = ImageChops.difference(a.convert("RGB"), b.convert("RGB"))
                    assert max(channel[1] for channel in difference.getextrema()) <= 1, name
            records.append({"case": name, "rotation_degrees": angle, "scale": scale,
                            "translation": translation, "maximum_rgb_difference": maximum,
                            "different_pixels": count, "gltf_round_trip": "passed"})
    report = {"cases": records, "texture_reference_render_comparisons": len(records),
              "gltf_render_comparisons": len(records), "compared_pixels": len(records)*2*96*64,
              "maximum_rgb_difference": max_pixel_error, "different_reference_pixels": changed_pixels}
    (root/"verification.json").write_text(json.dumps(report, indent=2)+"\n", encoding="utf-8")
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
