"""Build a self-contained textured GLB, import it, and verify portable replay."""
from __future__ import annotations

import argparse
import json
import math
from pathlib import Path
import struct
import zlib

from ezee import Client


def png_chunk(kind: bytes, data: bytes) -> bytes:
    return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))


def checker_png() -> bytes:
    pixels = bytearray()
    colors = [(32, 118, 210, 255), (244, 180, 70, 255)]
    for y in range(8):
        pixels.append(0)  # PNG row filter: None.
        for x in range(8):
            pixels.extend(colors[(x // 2 + y // 2) % 2])
    return (b"\x89PNG\r\n\x1a\n"
            + png_chunk(b"IHDR", struct.pack(">IIBBBBB", 8, 8, 8, 6, 0, 0, 0))
            + png_chunk(b"IDAT", zlib.compress(pixels)) + png_chunk(b"IEND", b""))


def camera_matrix(position, target):
    def normalized(vector):
        length = math.sqrt(sum(value * value for value in vector))
        return [value / length for value in vector]
    def cross(a, b):
        return [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2],
                a[0] * b[1] - a[1] * b[0]]
    back = normalized([a - b for a, b in zip(position, target)])
    right = normalized(cross([0, 1, 0], back))
    up = cross(back, right)
    return [*right, 0, *up, 0, *back, 0, *position, 1]


def build_glb() -> bytes:
    """Construct GLB framing/accessors directly, without an EZEE exporter."""
    corners = [(-1, 0, -1), (1, 0, -1), (1, 0, 1), (-1, 0, 1),
               (-1, 2, -1), (1, 2, -1), (1, 2, 1), (-1, 2, 1)]
    faces = [([0, 1, 2, 3], [0, -1, 0]), ([7, 6, 5, 4], [0, 1, 0]),
             ([3, 2, 6, 7], [0, 0, 1]), ([1, 0, 4, 5], [0, 0, -1]),
             ([0, 3, 7, 4], [-1, 0, 0]), ([2, 1, 5, 6], [1, 0, 0])]
    positions, normals, uvs, indices = [], [], [], []
    for face, normal in faces:
        first = len(positions) // 3
        for vertex in face:
            positions.extend(corners[vertex])
            normals.extend(normal)
        uvs.extend([0, 0, 1, 0, 1, 1, 0, 1])
        indices.extend(first + index for index in [0, 1, 2, 0, 2, 3])
    binary, views = bytearray(), []
    def view(data):
        binary.extend(b"\0" * (-len(binary) % 4))
        index = len(views)
        views.append({"buffer": 0, "byteOffset": len(binary), "byteLength": len(data)})
        binary.extend(data)
        return index
    def floats(values):
        return struct.pack(f"<{len(values)}f", *values)
    view(floats(positions))
    view(floats(normals))
    view(floats(uvs))
    view(struct.pack(f"<{len(indices)}H", *indices))
    view(floats([0, 1, 2]))
    view(floats([-0.6, 0, 0, 0.6, 0, 0, -0.6, 0, 0]))
    view(checker_png())
    root = {
        "asset": {"version": "2.0", "generator": "Independent EZEE GLB demo fixture"},
        "scene": 0, "scenes": [{"nodes": [0, 1, 2]}],
        "nodes": [{"name": "Portable GLB checker box", "mesh": 0},
                  {"name": "GLB camera", "camera": 0,
                   "matrix": camera_matrix([4, 3.5, 6], [0, 1, 0])},
                  {"name": "GLB key", "translation": [3, 6, 5],
                   "extensions": {"KHR_lights_punctual": {"light": 0}}}],
        "meshes": [{"name": "Y-up checker box", "primitives": [{
            "attributes": {"POSITION": 0, "NORMAL": 1, "TEXCOORD_0": 2},
            "indices": 3, "material": 0, "mode": 4}]}],
        "buffers": [{"byteLength": len(binary)}], "bufferViews": views,
        "accessors": [
            {"bufferView": view_index, "componentType": component_type, "count": count, "type": kind}
            for view_index, component_type, count, kind in [
                (0, 5126, 24, "VEC3"), (1, 5126, 24, "VEC3"), (2, 5126, 24, "VEC2"),
                (3, 5123, 36, "SCALAR"), (4, 5126, 3, "SCALAR"), (5, 5126, 3, "VEC3")]],
        "materials": [{"name": "GLB gold and blue", "pbrMetallicRoughness": {
            "baseColorFactor": [1, 1, 1, 1], "metallicFactor": 0.15,
            "roughnessFactor": 0.4, "baseColorTexture": {"index": 0}}}],
        "textures": [{"source": 0}], "images": [{"bufferView": 6, "mimeType": "image/png"}],
        "cameras": [{"type": "perspective", "perspective": {"yfov": math.radians(38), "znear": 0.1}}],
        "extensionsUsed": ["KHR_lights_punctual"],
        "extensions": {"KHR_lights_punctual": {"lights": [{"type": "point",
                          "color": [1, 0.96, 0.88], "intensity": 600}]}},
        "animations": [{"name": "Slide the checker box", "samplers": [{"input": 4, "output": 5,
                        "interpolation": "LINEAR"}], "channels": [{"sampler": 0,
                        "target": {"node": 0, "path": "translation"}}]}],
        "extras": {"ezee_frame_rate": 24, "ezee_current_frame": 12},
    }
    document = json.dumps(root, separators=(",", ":")).encode("utf-8")
    document += b" " * (-len(document) % 4)
    binary.extend(b"\0" * (-len(binary) % 4))
    return (struct.pack("<4sII", b"glTF", 2, 28 + len(document) + len(binary))
            + struct.pack("<I4s", len(document), b"JSON") + document
            + struct.pack("<I4s", len(binary), b"BIN\0") + binary)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default="target/debug/ezee.exe")
    parser.add_argument("--output", type=Path, default=Path("artifacts/glb-import-model.ezee"))
    parser.add_argument("--overwrite", action="store_true")
    args = parser.parse_args()
    source = args.output.with_suffix(".glb")
    base = args.output.with_name(args.output.stem + "-base.ezee")
    journal = args.output.with_suffix(".command-log.json")
    image = args.output.with_suffix(".png")
    report_path = args.output.with_suffix(".glb-import.json")
    outputs = [args.output, source, base, journal, image, report_path]
    if len({path.resolve() for path in outputs}) != len(outputs):
        parser.error("--output must use a distinct .ezee project path")
    if args.output.suffix.lower() != ".ezee":
        parser.error("--output must end in .ezee")
    if not args.overwrite and any(path.exists() for path in outputs):
        parser.error("output exists; use --overwrite to replace this example")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    payload = build_glb()
    source.write_bytes(payload)
    with Client(args.binary) as app:
        before = app.inspect()["digest"]
        imported = app.import_gltf(source)["report"]
        assert imported["warnings"] == [], imported["warnings"]
        assert [imported[key] for key in ["object_count", "material_count", "camera_count",
                                          "light_count", "animation_count"]] == [1] * 5
        object_data = app.object(imported["object_ids"][0])
        assert len(object_data["mesh"]["faces"]) == 12
        assert len(object_data["mesh"]["uv0"]) == 12
        assert [key["frame"] for key in object_data["transform_keyframes"]] == [0, 24, 48]
        assert app.assets()["assets"][0]["status"] == "ready"
        after_import = app.inspect()["digest"]
        app.undo()
        assert app.inspect()["digest"] == before
        app.redo()
        assert app.inspect()["digest"] == after_import
        settings = {**app.inspect()["render_settings"], "width": 320, "height": 240,
                    "samples": 8, "max_bounces": 2, "seed": 17}
        app.set_render_settings(settings)
        app.save(args.output)
        digest = app.inspect()["digest"]
        log = app.command_log()
        base.write_text(json.dumps(log["base"], indent=2), encoding="utf-8")
        app.save_command_log(journal, overwrite=args.overwrite)
        # Exercise the durable scene and journal while the source is unavailable.
        source.unlink()
        try:
            with Client(args.binary, project=base) as replay:
                replay.replay_command_log(log)
                assert replay.inspect()["digest"] == digest
                assert replay.assets()["assets"][0]["status"] == "ready"
            with Client(args.binary, project=args.output) as reopened:
                assert reopened.inspect()["digest"] == digest
                rendered = reopened.render(image, overwrite=args.overwrite)
        finally:
            source.write_bytes(payload)
    report = {"project": str(args.output), "source": str(source), "base": str(base),
              "command_log": str(journal), "image": str(image), "report": str(report_path),
              "source_bytes": len(payload), "import": imported, "digest": digest,
              "source_free_replay": True, "source_free_save_reopen": True,
              "render": rendered}
    report_path.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
