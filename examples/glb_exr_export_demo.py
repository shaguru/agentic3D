"""Export a portable GLB and unclipped linear EXR alongside a display PNG."""
from __future__ import annotations

import argparse
import json
from pathlib import Path
import struct

from ezee import Client


def inspect_glb(path):
    data = path.read_bytes()
    magic, version, length = struct.unpack_from("<4sII", data)
    assert (magic, version, length) == (b"glTF", 2, len(data))
    json_length, kind = struct.unpack_from("<I4s", data, 12)
    assert kind == b"JSON" and json_length % 4 == 0
    root = json.loads(data[20:20 + json_length])
    offset = 20 + json_length
    bin_length, kind = struct.unpack_from("<I4s", data, offset)
    assert kind == b"BIN\0" and offset + 8 + bin_length == len(data)
    assert "uri" not in root["buffers"][0]
    assert 0 <= bin_length - root["buffers"][0]["byteLength"] <= 3
    return {"bytes": len(data), "binary_bytes": root["buffers"][0]["byteLength"],
            "mesh_count": len(root["meshes"]), "animation_count": len(root.get("animations", []))}


def inspect_exr(path, metadata):
    data = path.read_bytes()
    magic, version = struct.unpack_from("<II", data)
    assert magic == 20000630 and version & 255 == 2
    offset, attributes = 8, {}
    while data[offset]:
        stop = data.index(0, offset)
        name = data[offset:stop].decode("ascii")
        offset = stop + 1
        stop = data.index(0, offset)
        kind = data[offset:stop].decode("ascii")
        offset = stop + 1
        size = struct.unpack_from("<I", data, offset)[0]
        offset += 4
        attributes[name] = (kind, data[offset:offset + size])
        offset += size
    channels, offset = [], 0
    payload = attributes["channels"][1]
    while payload[offset]:
        stop = payload.index(0, offset)
        name = payload[offset:stop].decode("ascii")
        sample_type, _, xs, ys = struct.unpack_from("<iB3xii", payload, stop + 1)
        assert sample_type == 2 and xs == ys == 1
        channels.append(name)
        offset = stop + 17
    assert sorted(channels) == ["B", "G", "R"]
    assert attributes["ezeeColorSpace"][1] == b"scene_linear_srgb"
    assert attributes["ezeePixelDigest"][1].decode() == metadata["digest"]
    chromaticities = struct.unpack("<8f", attributes["chromaticities"][1])
    return {"bytes": len(data), "channels": channels, "sample_type": "float32",
            "chromaticities": list(chromaticities), "pixel_digest": metadata["digest"]}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default="target/debug/ezee.exe")
    parser.add_argument("--output", type=Path, default=Path("artifacts/glb-exr-export-model.ezee"))
    parser.add_argument("--overwrite", action="store_true")
    args = parser.parse_args()
    if args.output.suffix.lower() != ".ezee":
        parser.error("--output must end in .ezee")
    glb, exr, png = [args.output.with_suffix(suffix) for suffix in [".glb", ".exr", ".png"]]
    base = args.output.with_name(args.output.stem + "-base.ezee")
    journal = args.output.with_suffix(".command-log.json")
    report_path = args.output.with_suffix(".export.json")
    frames = args.output.with_name(args.output.stem + "-exr-frames")
    outputs = [args.output, glb, exr, png, base, journal, report_path, frames]
    if not args.overwrite and any(path.exists() for path in outputs):
        parser.error("output exists; use --overwrite to replace this example")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with Client(args.binary) as app:
        cube = app.create_cube("GLB / EXR blue bevel", size=2)
        app.uv_box_project(cube)
        app.create_material({"name": "Blue metal", "base_color": [.035, .2, .55, 1],
                             "metallic": .4, "roughness": .28})
        app.assign_material(cube, "Blue metal")
        cube.add_bevel(.12, segments=3)
        cube.add_weighted_normal()
        for frame, x in [(0, -.35), (12, .35), (24, -.35)]:
            app.set_transform_keyframe(cube, frame, {
                "translation": [x, 0, 0], "rotation_degrees": [0, 0, 15], "scale": [1, 1, 1]})
        light_card = app.create_cube("Unclipped emissive gold", size=.45)
        light_card.transform({"translation": [1.6, .25, .1], "rotation_degrees": [0, 0, 15],
                              "scale": [1, 1, 2.8]})
        app.create_material({"name": "Gold emission", "base_color": [.8, .25, .025, 1],
                             "emission_color": [1, .3, .06], "emission_strength": 8,
                             "metallic": .15, "roughness": .3})
        app.assign_material(light_card, "Gold emission")
        app.set_frame(6)
        settings = app.inspect()["render_settings"]
        settings.update(width=320, height=240, samples=8, max_bounces=2, seed=53)
        settings["camera"].update(position=[5, -8, 4], target=[.35, 0, 0], fov_degrees=35)
        app.set_render_settings(settings)
        app.save(args.output)
        before, log = app.inspect(), app.command_log()
        export = app.export_gltf(glb)
        binary = inspect_glb(glb)
        linear = app.render(exr, overwrite=args.overwrite)
        linear_header = inspect_exr(exr, linear)
        display = app.render(png, overwrite=args.overwrite)
        range_result = app.render_range(frames, start=0, end=12, step=12, format="exr",
            settings={**settings, "width": 80, "height": 60, "samples": 1}, overwrite=args.overwrite)
        for row in range_result["frames"]:
            inspect_exr(Path(row["path"]), row)
        assert app.inspect() == before, "exports/renders must not modify saved settings or scene"
        assert app.command_log() == log, "exports/renders must not create history"
        app.save_command_log(journal, overwrite=args.overwrite)
        base.write_text(json.dumps(log["base"], indent=2), encoding="utf-8")
        with Client(args.binary, project=base) as replay:
            replay.replay_command_log(log)
            assert replay.inspect()["digest"] == before["digest"]
        with Client(args.binary) as imported:
            imported_report = imported.import_gltf(glb)["report"]
            assert imported_report["object_count"] == 2
            assert len(imported.object(1)["transform_keyframes"]) == 3
    report = {"project": str(args.output), "glb": str(glb), "exr": str(exr), "png": str(png),
              "base": str(base), "journal": str(journal), "report": str(report_path),
              "digest": before["digest"], "export": export, "glb_structure": binary,
              "linear": linear, "exr_header": linear_header, "display": display,
              "range": range_result, "glb_reimport": imported_report,
              "scene_and_history_unchanged": True, "journal_replay": True}
    report_path.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
