"""Independent binary glTF fixtures through the real CLI, SDK, async and MCP."""
from __future__ import annotations

import asyncio
import copy
import json
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import unittest
import zlib

from jsonschema import Draft7Validator
from ezee import AsyncClient, Client, EzeeError

ROOT = Path(__file__).resolve().parents[2]
BINARY = os.environ.get("EZEE_BINARY", str(ROOT / "target/debug" /
    ("ezee.exe" if os.name == "nt" else "ezee")))


def png_chunk(kind, data):
    return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))


def fixture():
    """A textured, animated, Y-up panel with its camera and point light."""
    binary, views = bytearray(), []
    def view(data):
        binary.extend(b"\0" * (-len(binary) % 4))
        index = len(views)
        views.append({"buffer": 0, "byteOffset": len(binary), "byteLength": len(data)})
        binary.extend(data)
        return index
    view(struct.pack("<12f", -1, 0, 0, 1, 0, 0, 1, 2, 0, -1, 2, 0))
    view(struct.pack("<12f", *([0, 0, 1] * 4)))
    view(struct.pack("<8f", 0, 0, 1, 0, 1, 1, 0, 1))
    view(struct.pack("<6H", 0, 1, 2, 0, 2, 3))
    view(struct.pack("<2f", 0, 1))
    view(struct.pack("<6f", 0, 0, 0, 0.5, 0, 0))
    png = (b"\x89PNG\r\n\x1a\n"
           + png_chunk(b"IHDR", struct.pack(">IIBBBBB", 2, 2, 8, 6, 0, 0, 0))
           + png_chunk(b"IDAT", zlib.compress(bytes([
               0, 255, 40, 15, 255, 20, 160, 255, 255,
               0, 20, 160, 255, 255, 255, 40, 15, 255])))
           + png_chunk(b"IEND", b""))
    view(png)
    root = {
        "asset": {"version": "2.0", "generator": "Independent Python GLB fixture"},
        "scene": 0, "scenes": [{"nodes": [0, 1, 2]}],
        "nodes": [{"name": "Binary panel", "mesh": 0},
                  {"camera": 0, "translation": [0, 1, 5]},
                  {"translation": [2, 4, 3], "extensions": {"KHR_lights_punctual": {"light": 0}}}],
        "meshes": [{"primitives": [{"attributes": {"POSITION": 0, "NORMAL": 1, "TEXCOORD_0": 2},
                                      "indices": 3, "material": 0}]}],
        "buffers": [{"byteLength": len(binary)}], "bufferViews": views,
        "accessors": [
            {"bufferView": view_index, "componentType": component_type, "count": count, "type": kind}
            for view_index, component_type, count, kind in [
                (0, 5126, 4, "VEC3"), (1, 5126, 4, "VEC3"), (2, 5126, 4, "VEC2"),
                (3, 5123, 6, "SCALAR"), (4, 5126, 2, "SCALAR"), (5, 5126, 2, "VEC3")]],
        "materials": [{"name": "Binary checker", "pbrMetallicRoughness": {
            "baseColorFactor": [0.8, 0.9, 1, 1], "metallicFactor": 0.2, "roughnessFactor": 0.45,
            "baseColorTexture": {"index": 0}}}],
        "images": [{"bufferView": 6, "mimeType": "image/png"}], "textures": [{"source": 0}],
        "cameras": [{"type": "perspective", "perspective": {"yfov": 0.6, "znear": 0.1}}],
        "extensionsUsed": ["KHR_lights_punctual"],
        "extensions": {"KHR_lights_punctual": {"lights": [{"type": "point", "intensity": 100}]}},
        "animations": [{"samplers": [{"input": 4, "output": 5, "interpolation": "LINEAR"}],
                        "channels": [{"sampler": 0, "target": {"node": 0, "path": "translation"}}]}],
    }
    return root, bytes(binary)


def container(root, binary):
    document = json.dumps(root, separators=(",", ":")).encode()
    document += b" " * (-len(document) % 4)
    binary += b"\0" * (-len(binary) % 4)
    return (struct.pack("<4sII", b"glTF", 2, 28 + len(document) + len(binary))
            + struct.pack("<I4s", len(document), b"JSON") + document
            + struct.pack("<I4s", len(binary), b"BIN\0") + binary)


def write_fixture(folder):
    root, binary = fixture()
    path = Path(folder) / "independent.glb"
    path.write_bytes(container(root, binary))
    return path, root, binary


class GlbTests(unittest.TestCase):
    def assert_panel(self, object_data):
        mesh = object_data["mesh"]
        self.assertEqual([vertex["position"] for vertex in mesh["vertices"]],
                         [[-1, 0, 0], [1, 0, 0], [1, 2, 0], [-1, 2, 0]])
        self.assertEqual(len(mesh["faces"]), 2)
        self.assertEqual(len(mesh["uv0"]), 2)
        self.assertEqual(len(mesh["corner_normals"]), 2)
        self.assertEqual(object_data["material"], "Binary checker")
        keys = object_data["transform_keyframes"]
        self.assertEqual([key["frame"] for key in keys], [0, 24])
        self.assertAlmostEqual(keys[1]["transform"]["translation"][0], 0.5)

    def test_sync_import_image_history_save_reopen_and_source_free_replay(self):
        with tempfile.TemporaryDirectory() as folder, Client(BINARY) as app:
            path, _, _ = write_fixture(folder)
            before = app.inspect()["digest"]
            report = app.import_gltf(path)["report"]
            self.assertEqual([report[key] for key in ["object_count", "material_count", "camera_count",
                                                     "light_count", "animation_count"]], [1] * 5)
            self.assertEqual(report["warnings"], [])
            self.assert_panel(app.object(1))
            asset = app.assets()["assets"][0]
            self.assertEqual(asset["status"], "ready")
            self.assertEqual(asset["dimensions"], [2, 2])
            self.assertTrue(asset["path"].startswith("ezee-managed://"))
            digest = app.inspect()["digest"]
            app.undo()
            self.assertEqual(app.inspect()["digest"], before)
            self.assertEqual(app.assets()["assets"], [])
            app.redo()
            self.assertEqual(app.inspect()["digest"], digest)
            log = app.command_log()
            base, saved = Path(folder) / "base.ezee", Path(folder) / "saved.ezee"
            base.write_text(json.dumps(log["base"]), encoding="utf-8")
            path.unlink()
            app.save(saved)
            settings = {**app.inspect()["render_settings"], "width": 24, "height": 24,
                        "samples": 1, "max_bounces": 0}
            rendered = app.render(Path(folder) / "before.png", settings=settings)["digest"]
            for project, replay_log in [(saved, None), (base, log)]:
                with Client(BINARY, project=project) as opened:
                    if replay_log is not None:
                        opened.replay_command_log(replay_log)
                    self.assertEqual(opened.inspect()["digest"], digest)
                    self.assert_panel(opened.object(1))
                    self.assertEqual(opened.assets()["assets"][0]["content_digest"], asset["content_digest"])
                    self.assertEqual(opened.render(Path(folder) / "after.png", settings=settings,
                                                   overwrite=True)["digest"], rendered)

    def test_gltf_and_glb_resolve_to_identical_import_commands(self):
        with tempfile.TemporaryDirectory() as folder:
            path, root, binary = write_fixture(folder)
            root["buffers"][0]["uri"] = "independent.bin"
            (Path(folder) / "independent.bin").write_bytes(binary)
            gltf = Path(folder) / "same.gltf"
            gltf.write_text(json.dumps(root), encoding="utf-8")
            results = []
            for source in [path, gltf]:
                with Client(BINARY) as app:
                    report = app.import_gltf(source)["report"]
                    report.pop("path")
                    commands = [command for entry in app.command_log()["entries"]
                                for command in entry["operation"].get("commands", [])]
                    results.append((report, app.object(1), app.inspect()["render_settings"], commands))
            self.assertEqual(results[0], results[1])

    def test_malformed_glb_preserves_document_journal_and_redo(self):
        with tempfile.TemporaryDirectory() as folder, Client(BINARY) as app:
            path, root, binary = write_fixture(folder)
            valid = path.read_bytes()
            cases = [b"", valid[:11], valid[:-4]]
            for offset, value in [(0, 0), (4, 1), (8, len(valid) + 4), (12, 0xfffffffc)]:
                bad = bytearray(valid)
                struct.pack_into("<I", bad, offset, value)
                cases.append(bytes(bad))
            bad_root = copy.deepcopy(root)
            bad_root["buffers"][0]["uri"] = "forbidden.bin"
            cases.append(container(bad_root, binary))
            app.create_cube("Protected redo")
            app.undo()
            state, log = app.inspect(), app.command_log()
            for bad in cases:
                path.write_bytes(bad)
                with self.assertRaises(EzeeError):
                    app.import_gltf(path)
                self.assertEqual(app.inspect(), state)
                self.assertEqual(app.command_log(), log)
            app.redo()
            self.assertEqual(len(app.inspect()["objects"]), 1)

    def test_cli_import_refuses_overwrite_and_does_not_publish_invalid_project(self):
        with tempfile.TemporaryDirectory() as folder:
            path, _, _ = write_fixture(folder)
            saved = Path(folder) / "cli.ezee"
            result = subprocess.run([BINARY, "import-gltf", str(path), str(saved)],
                                    capture_output=True, text=True, timeout=30)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(json.loads(result.stdout)["warnings"], [])
            with Client(BINARY, project=saved) as app:
                self.assert_panel(app.object(1))
            protected = saved.read_bytes()
            result = subprocess.run([BINARY, "import-gltf", str(path), str(saved)],
                                    capture_output=True, text=True, timeout=30)
            self.assertNotEqual(result.returncode, 0)
            self.assertEqual(saved.read_bytes(), protected)
            path.write_bytes(b"bad GLB")
            failed = Path(folder) / "failed.ezee"
            result = subprocess.run([BINARY, "import-gltf", str(path), str(failed)],
                                    capture_output=True, text=True, timeout=30)
            self.assertNotEqual(result.returncode, 0)
            self.assertFalse(failed.exists())

    def test_async_import_uses_the_same_binary_document_path(self):
        with tempfile.TemporaryDirectory() as folder:
            path, _, _ = write_fixture(folder)
            async def run():
                async with AsyncClient(BINARY) as app:
                    result = await app.import_gltf(path)
                    self.assertEqual(result["report"]["warnings"], [])
                    self.assert_panel(await app.object(1))
                    digest = (await app.inspect())["digest"]
                    await app.undo()
                    await app.redo()
                    self.assertEqual((await app.inspect())["digest"], digest)
            asyncio.run(run())

    def test_mcp_schema_and_structured_result_accept_glb(self):
        with tempfile.TemporaryDirectory() as folder:
            path, _, _ = write_fixture(folder)
            requests = [
                {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}},
                {"jsonrpc": "2.0", "id": 2, "method": "tools/list"},
                {"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {
                    "name": "ezee_import_gltf", "arguments": {"path": str(path)}}},
                {"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {
                    "name": "ezee_object", "arguments": {"object_id": 1}}},
                {"jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": {
                    "name": "ezee_assets", "arguments": {}}},
            ]
            process = subprocess.run([sys.executable, "-m", "ezee.mcp", "--binary", BINARY],
                input="".join(json.dumps(request) + "\n" for request in requests),
                capture_output=True, text=True, timeout=30)
            self.assertEqual(process.returncode, 0, process.stderr)
            responses = {response["id"]: response for response in
                         (json.loads(line) for line in process.stdout.splitlines())}
            tool = next(tool for tool in responses[2]["result"]["tools"] if tool["name"] == "ezee_import_gltf")
            Draft7Validator(tool["inputSchema"]).validate({"path": str(path)})
            for request_id in [3, 4, 5]:
                self.assertFalse(responses[request_id]["result"]["isError"])
            imported = responses[3]["result"]["structuredContent"]
            Draft7Validator(tool["outputSchema"]).validate(imported)
            self.assertEqual(imported["report"]["warnings"], [])
            self.assert_panel(responses[4]["result"]["structuredContent"])
            self.assertEqual(responses[5]["result"]["structuredContent"]["assets"][0]["status"], "ready")


if __name__ == "__main__":
    unittest.main()
