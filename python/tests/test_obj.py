"""OBJ contracts across real CLI, Python, JSON-RPC, and MCP processes."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from ezee import Client, EzeeError

ROOT = Path(__file__).resolve().parents[2]
BINARY = os.environ.get("EZEE_BINARY", str(ROOT / "target/debug" /
    ("ezee.exe" if os.name == "nt" else "ezee")))
OBJ = """mtllib paint.mtl
o Panel
v -1 -1 0
v 1 -1 0
v 1 1 0
v -1 1 0
vt 0 0
vt 1 0
vt 1 1
vt 0 1
vn 0 0 1
usemtl Paint
f -4/1/1 -3/2/1 -2/3/1 -1/4/1
"""


def fixture(root):
    path = root / "model.obj"
    path.write_text(OBJ, encoding="utf-8")
    (root / "paint.mtl").write_text(
        "newmtl Paint\nKd 0.2 0.4 0.8\nNs 98\nmap_Kd skipped.png\n", encoding="utf-8")
    return path


class ObjIntegrationTests(unittest.TestCase):
    def test_sdk_import_save_undo_replay_and_render(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            path = fixture(root)
            saved = root / "saved.ezee"
            journal = root / "journal.json"
            with Client(BINARY) as app:
                before = app.inspect()
                result = app.import_obj(path)
                self.assertEqual(result["report"]["object_ids"], [1])
                self.assertEqual(result["report"]["object_count"], 1)
                self.assertEqual(result["report"]["material_count"], 1)
                self.assertTrue(any("texture" in warning for warning in result["report"]["warnings"]))
                mesh = app.object(1)["mesh"]
                self.assertEqual(len(mesh["faces"]), 1)
                self.assertEqual(len(mesh["faces"][0]["vertices"]), 4)
                self.assertEqual(len(mesh["uv0"]), 1)
                self.assertEqual(len(mesh["corner_normals"]), 1)
                digest = app.inspect()["digest"]
                app.save(saved)
                app.save_command_log(journal)
                app.undo()
                self.assertEqual(app.inspect()["digest"], before["digest"])
                app.redo()
                self.assertEqual(app.inspect()["digest"], digest)
                image = app.render(root / "panel.png", settings={
                    **app.inspect()["render_settings"], "width": 32, "height": 24,
                    "samples": 1, "max_bounces": 0})
                self.assertEqual(image["triangles"], 2)
            path.unlink()
            (root / "paint.mtl").unlink()
            replayed = root / "replayed.ezee"
            result = subprocess.run([BINARY, "replay", str(journal), str(replayed)],
                                    capture_output=True, text=True, timeout=30)
            self.assertEqual(result.returncode, 0, result.stderr)
            for project in (saved, replayed):
                with Client(BINARY, project=project) as app:
                    self.assertEqual(app.inspect()["digest"], digest)

    def test_cli_import_and_overwrite_refusal(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            path = fixture(root)
            output = root / "imported.ezee"
            result = subprocess.run([BINARY, "import-obj", str(path), str(output)],
                                    capture_output=True, text=True, timeout=30)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(json.loads(result.stdout)["object_count"], 1)
            before = output.read_bytes()
            duplicate = subprocess.run([BINARY, "import-obj", str(path), str(output)],
                                       capture_output=True, text=True, timeout=30)
            self.assertNotEqual(duplicate.returncode, 0)
            self.assertEqual(output.read_bytes(), before)

    def test_revision_guards_and_invalid_import_preserve_state(self):
        with tempfile.TemporaryDirectory() as directory:
            path = fixture(Path(directory))
            with Client(BINARY) as app:
                app.create_cube("Keep")
                before = app.inspect()
                journal = app.command_log()
                with self.assertRaises(EzeeError) as stale:
                    app.request("project.import_obj", {"project_id": app.project_id,
                        "expected_revision": 0, "path": str(path)})
                self.assertEqual(stale.exception.code, "revision_conflict")
                path.write_text("v 0 0 0\nf 0 1 2\n", encoding="utf-8")
                with self.assertRaises(EzeeError):
                    app.import_obj(path)
                self.assertEqual(app.inspect(), before)
                self.assertEqual(app.command_log(), journal)

    def test_mcp_discovers_and_imports_obj(self):
        with tempfile.TemporaryDirectory() as directory:
            path = fixture(Path(directory))
            requests = [
                {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}},
                {"jsonrpc": "2.0", "id": 2, "method": "tools/list"},
                {"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {
                    "name": "ezee_import_obj", "arguments": {"path": str(path)}}},
            ]
            result = subprocess.run([sys.executable, "-m", "ezee.mcp", "--binary", BINARY],
                input="".join(json.dumps(request) + "\n" for request in requests),
                capture_output=True, text=True, check=True, timeout=30)
            responses = [json.loads(line) for line in result.stdout.splitlines()]
            tools = {tool["name"]: tool for tool in responses[1]["result"]["tools"]}
            self.assertFalse(tools["ezee_import_obj"]["annotations"]["readOnlyHint"])
            self.assertFalse(responses[2]["result"]["isError"])
            self.assertEqual(responses[2]["result"]["structuredContent"]["report"]["object_count"], 1)
