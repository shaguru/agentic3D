"""Create three PBR alpha modes and texture-shaped shadows using only stdlib."""
from __future__ import annotations

import argparse
import binascii
import json
from pathlib import Path
import struct
import zlib

from ezee import Client


def alpha_png() -> bytes:
    size = 64
    rows = bytearray()
    for y in range(size):
        rows.append(0)
        for x in range(size):
            # Large square windows keep the cutout and its shadows easy to see.
            window = (x % 32 in range(6, 26)) and (y % 32 in range(6, 26))
            rows.extend((70, 190, 205, 0 if window else 255))

    def chunk(kind: bytes, data: bytes) -> bytes:
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", binascii.crc32(kind + data) & 0xFFFFFFFF)

    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(bytes(rows))) + chunk(b"IEND", b""))


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", default="target/debug/ezee.exe")
    parser.add_argument("--output", type=Path, default=Path("artifacts/texture-alpha-model.ezee"))
    parser.add_argument("--overwrite", action="store_true")
    args = parser.parse_args()
    image = args.output.with_suffix(".png")
    texture = args.output.parent / "textures" / "alpha-windows.png"
    if not args.overwrite and any(path.exists() for path in (args.output, image, texture)):
        parser.error("output exists; use --overwrite to replace this example")
    texture.parent.mkdir(parents=True, exist_ok=True)
    texture.write_bytes(alpha_png())
    with Client(args.binary) as app:
        app.create_material({"name": "Ground", "base_color": [0.6, 0.58, 0.52, 1.0],
                             "metallic": 0.0, "roughness": 0.85})
        ground = app.create_plane("Ground", width=11.0, length=5.0)
        app.assign_material(ground, "Ground")
        for x, mode in zip((-3.0, 0.0, 3.0), ("alpha_mask", "opaque", "blend")):
            panel = app.create_plane(mode, width=2.3, length=2.3)
            app.command("scene.transform", object_id=int(panel), transform={
                "translation": [x, 0.0, 1.2], "rotation_degrees": [0.0, 0.0, 0.0], "scale": [1.0] * 3})
            name = f"Alpha {mode}"
            app.create_material({"name": name, "base_color": [1.0, 1.0, 1.0, 1.0],
                                 "metallic": 0.05, "roughness": 0.45, "blend_mode": mode,
                                 "transmission": 0.35 if mode == "blend" else 0.0,
                                 "base_color_texture": {"path": "textures/alpha-windows.png", "color_space": "srgb"}})
            app.assign_material(panel, name)
        app.set_render_settings({"width": 800, "height": 480, "samples": 16, "max_bounces": 1,
                                 "seed": 7, "environment": [0.04, 0.05, 0.07],
                                 "camera": {"position": [6.0, -9.0, 9.0], "target": [0.0, 0.0, 0.5], "up": [0.0, 0.0, 1.0], "fov_degrees": 45.0},
                                 "lights": [{"name": "Key", "position": [-2.0, -3.0, 7.0], "color": [1.0] * 3, "intensity": 450.0}]})
        app.save(args.output)
        assert all(asset["status"] == "ready" for asset in app.assets()["assets"])
        digest = app.inspect()["digest"]
        with Client(args.binary, project=args.output) as reopened:
            assert reopened.inspect()["digest"] == digest
            render = reopened.render(image, overwrite=args.overwrite)
    print(json.dumps({"project": str(args.output), "texture": str(texture), "digest": digest,
                      "modes_left_to_right": ["alpha_mask", "opaque", "blend"], "render": render}, indent=2))


if __name__ == "__main__":
    main()
