import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

from ezee import Client, EzeeError


ROOT = Path(__file__).resolve().parents[2]
BINARY = os.environ.get("EZEE_BINARY", str(ROOT / "target" / "debug" /
    ("ezee.exe" if os.name == "nt" else "ezee")))


def create_textured(app):
    obj = app.create_cube("Textured cube")
    app.create_material({"name": "Checker", "base_color": [1, 1, 1, 1],
        "metallic": 0.1, "roughness": 0.4,
        "base_color_texture": {"path": "textures/checker.png", "color_space": "srgb"}})
    app.assign_material(obj, "Checker")
    return obj


def copy_texture(folder):
    texture = Path(folder) / "textures" / "checker.png"
    texture.parent.mkdir()
    shutil.copyfile(ROOT / "assets" / "textures" / "checker.png", texture)
    return texture


class TextureIntegrationTests(unittest.TestCase):
    def test_sdk_texture_diagnostics_uv_edits_modifiers_save_reopen_and_missing_file(self):
        with tempfile.TemporaryDirectory() as folder:
            texture = copy_texture(folder)
            path = Path(folder) / "scene.ezee"
            with Client(BINARY) as app:
                obj = create_textured(app)
                self.assertEqual(app.assets()["assets"][0]["status"], "unresolved")
                app.save(path)
                report = app.assets()["assets"][0]
                self.assertEqual(report["status"], "ready")
                self.assertEqual(report["dimensions"], [128, 128])
                self.assertEqual(report["objects_without_complete_uv0"], [obj])
                before = app.inspect()
                app.batch([{"command": "mesh.uv_box_project", "args": {
                    "object_id": obj, "tiles_per_meter": 2}}], dry_run=True)
                self.assertEqual(app.inspect(), before)
                app.uv_box_project(obj, 2)
                source = app.object(obj)["mesh"]
                self.assertEqual(len(source["uv0"]), len(source["faces"]))
                face = source["faces"][0]["id"]
                app.uv_set(obj, [{"face_id": face, "corners": [[0, 0], [1, 0], [1, 1], [0, 1]]}])
                before = app.inspect()
                with self.assertRaises(EzeeError):
                    app.uv_set(obj, [{"face_id": face, "corners": []}])
                self.assertEqual(app.inspect(), before)
                app.uv_clear(obj)
                self.assertEqual(app.assets()["assets"][0]["objects_without_complete_uv0"], [obj])
                app.undo()
                self.assertEqual(app.inspect()["digest"], before["digest"])
                app.add_bevel(obj, .1)
                evaluated = app.evaluate(obj)["mesh"]
                self.assertEqual(len(evaluated["uv0"]), len(evaluated["faces"]))
                app.save(path)
                saved = app.inspect()
            with Client(BINARY, project=path) as app:
                self.assertEqual(app.inspect()["digest"], saved["digest"])
                self.assertEqual(app.assets()["assets"][0]["content_digest"], report["content_digest"])
                self.assertEqual(app.assets()["assets"][0]["objects_without_complete_uv0"], [])
                texture.unlink()
                before = app.inspect()
                self.assertEqual(app.assets()["assets"][0]["status"], "missing")
                self.assertEqual(app.inspect(), before)

    def test_real_mcp_process_discovers_texture_schema_and_reports_uv_changes(self):
        with tempfile.TemporaryDirectory() as folder:
            copy_texture(folder)
            path = Path(folder) / "scene.ezee"
            with Client(BINARY) as app:
                obj = create_textured(app)
                app.save(path)
                guard = {"project_id": app.project_id, "expected_revision": app.revision}
            requests = [
                {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}},
                {"jsonrpc": "2.0", "id": 2, "method": "tools/list"},
                {"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "ezee_assets"}},
                {"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {
                    "name": "ezee_execute", "arguments": {**guard, "commands": [
                        {"command": "mesh.uv_box_project", "args": {"object_id": obj, "tiles_per_meter": 1}}]}}},
                {"jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": {"name": "ezee_assets"}},
                {"jsonrpc": "2.0", "id": 6, "method": "tools/call", "params": {"name": "ezee_inspect"}},
            ]
            process = subprocess.run([sys.executable, "-m", "ezee.mcp", "--binary", BINARY,
                "--project", str(path)], input="".join(json.dumps(r) + "\n" for r in requests),
                text=True, encoding="utf-8", capture_output=True, timeout=30, check=True)
            responses = [json.loads(line) for line in process.stdout.splitlines()]
            self.assertEqual([r["id"] for r in responses], list(range(1, 7)))
            tools = {t["name"]: t for t in responses[1]["result"]["tools"]}
            self.assertTrue(tools["ezee_assets"]["annotations"]["readOnlyHint"])
            self.assertIn("TextureRef", tools["ezee_execute"]["inputSchema"]["definitions"])
            self.assertIn("FaceUv", tools["ezee_execute"]["inputSchema"]["definitions"])
            before = responses[2]["result"]["structuredContent"]["assets"][0]
            self.assertEqual(before["status"], "ready")
            self.assertEqual(before["objects_without_complete_uv0"], [obj])
            self.assertFalse(responses[3]["result"]["isError"])
            after = responses[4]["result"]["structuredContent"]["assets"][0]
            self.assertEqual(after["objects_without_complete_uv0"], [])
            self.assertEqual(after["content_digest"], before["content_digest"])
            self.assertEqual(responses[5]["result"]["structuredContent"]["revision"], guard["expected_revision"] + 1)
