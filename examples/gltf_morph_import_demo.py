"""Import two overlapping editable morph targets and export their animation."""
from __future__ import annotations

import argparse
import base64
import json
from pathlib import Path
import struct

from ezee import Client


def write_morph_fixture(path: Path, *, animated=True, interpolation="LINEAR"):
    """Write a small standard Y-up asset, independent of EZEE's exporter."""
    payload = bytearray()
    views, accessors = [], []

    def accessor(values, components, kind="f"):
        while len(payload) % 4:
            payload.append(0)
        offset = len(payload)
        payload.extend(struct.pack("<" + kind * len(values), *values))
        views.append({"buffer": 0, "byteOffset": offset, "byteLength": len(payload) - offset})
        accessors.append({"bufferView": len(views) - 1, "componentType": 5126 if kind == "f" else 5125,
                          "count": len(values) // components, "type": {1: "SCALAR", 3: "VEC3"}[components]})
        return len(accessors) - 1

    positions = accessor([0, 0, 0, 2, 0, 0, 2, 2, 0, 0, 2, 0], 3)
    indices = accessor([0, 1, 2, 0, 2, 3], 1, "I")
    lift = accessor([0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 1], 3)
    lean = accessor([0, 0, 0, 0, 0, 0, .5, 0, .5, .5, 0, .5], 3)
    root = {
        "asset": {"version": "2.0", "generator": "EZEE morph import example fixture"},
        "scene": 0, "scenes": [{"nodes": [0]}],
        "nodes": [{"name": "Editable overlapping morphs", "mesh": 0, "weights": [.25, .5]}],
        "meshes": [{"name": "Morph panel", "weights": [.2, .8], "extras": {"targetNames": ["Lift", "Lean"]},
                    "primitives": [{"attributes": {"POSITION": positions}, "indices": indices,
                                    "targets": [{"POSITION": lift}, {"POSITION": lean}], "material": 0}]}],
        "materials": [{"name": "Morph blue", "pbrMetallicRoughness": {
            "baseColorFactor": [.06, .4, .8, 1], "roughnessFactor": .45, "metallicFactor": .15},
            "doubleSided": True}],
        "extras": {"ezee_frame_rate": 24},
    }
    if animated:
        times = accessor([0, .5, 1], 1)
        weights = accessor([0, 0, .5, .5, 1.25, -.5], 1)
        translations = accessor([0, 0, 0, 1, 0, 0, 2, 0, 0], 3)
        root["animations"] = [{"name": "Lift and lean", "samplers": [
            {"input": times, "output": weights, "interpolation": interpolation},
            {"input": times, "output": translations, "interpolation": "LINEAR"}],
            "channels": [{"sampler": 0, "target": {"node": 0, "path": "weights"}},
                         {"sampler": 1, "target": {"node": 0, "path": "translation"}}]}]
    root["bufferViews"], root["accessors"] = views, accessors
    root["buffers"] = [{"byteLength": len(payload)}]
    if path.suffix.lower() == ".glb":
        encoded = json.dumps(root, separators=(",", ":")).encode()
        encoded += b" " * (-len(encoded) % 4)
        binary = bytes(payload) + bytes(-len(payload) % 4)
        data = struct.pack("<4sII", b"glTF", 2, 28 + len(encoded) + len(binary))
        data += struct.pack("<I4s", len(encoded), b"JSON") + encoded
        data += struct.pack("<I4s", len(binary), b"BIN\0") + binary
        path.write_bytes(data)
    else:
        root["buffers"][0]["uri"] = "data:application/octet-stream;base64," + base64.b64encode(payload).decode()
        path.write_text(json.dumps(root, indent=2), encoding="utf-8")
    return root


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default="target/debug/ezee.exe")
    parser.add_argument("--output", type=Path, default=Path("artifacts/morph-import-model.ezee"))
    parser.add_argument("--overwrite", action="store_true")
    args = parser.parse_args()
    if args.output.suffix.lower() != ".ezee":
        parser.error("--output must end in .ezee")
    source = args.output.with_name(args.output.stem + "-source.glb")
    base = args.output.with_name(args.output.stem + "-base.ezee")
    journal = args.output.with_suffix(".command-log.json")
    exported = args.output.with_suffix(".glb")
    report_path = args.output.with_suffix(".morph-import.json")
    outputs = [args.output, source, base, journal, exported, report_path]
    if not args.overwrite and any(path.exists() for path in outputs):
        parser.error("an output exists; use --overwrite to replace the example")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    write_morph_fixture(source)
    with Client(args.binary) as app:
        app.save(base)
        imported = app.import_gltf(source)
        object_id = imported["report"]["object_ids"][0]
        samples = {str(frame): app.evaluate(object_id, frame=frame)["mesh"]["vertices"]
                   for frame in [0, 6, 12, 18, 24]}
        app.set_frame(12)
        app.save(args.output)
        app.save_command_log(journal, overwrite=args.overwrite)
        export = app.export_gltf(exported)
        report = {"import": imported["report"], "export": export, "samples": samples,
                  "shape_keys": app.object(object_id)["shape_keys"],
                  "instructions": "Select the object, open Shape targets, choose Lift or Lean, and Edit target. Scrub frames 0–24. Imported additive weights may be negative or above one."}
    with Client(args.binary, project=base) as app:
        app.replay_command_log(json.loads(journal.read_text(encoding="utf-8")))
        assert app.evaluate(object_id, frame=12)["mesh"]["vertices"] == samples["12"]
    report_path.write_text(json.dumps(report, indent=2), encoding="utf-8")
    print(json.dumps({"project": str(args.output), "report": str(report_path), "object_id": object_id}))


if __name__ == "__main__":
    main()
