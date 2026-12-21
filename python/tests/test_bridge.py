"""Bridge topology through real SDK, CLI and MCP processes."""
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
BINARY = os.environ.get("EZEE_BINARY", str(ROOT / "target/debug/ezee.exe"))


def caps(app):
    obj = app.create_cube("Bridge fixture")
    app.delete_faces(obj, [11, 12, 13, 14])
    app.uv_box_project(obj)
    app.create_material({"name": "Cap paint", "base_color": [.2, .4, .3, 1],
                         "metallic": .1, "roughness": .4})
    app.add_material_slot(obj, "Cap paint")
    app.assign_face_material(obj, [9], 0)
    edges = [entry["edge"] for entry in app.edges(obj) if len(entry["faces"]) == 1]
    return obj, edges


class BridgeTests(unittest.TestCase):
    def test_sdk_helpers_dry_run_rollback_attributes_history_save_and_render(self):
        with tempfile.TemporaryDirectory() as folder, Client(BINARY) as app:
            root = Path(folder)
            obj, edges = caps(app)
            before = obj.inspect()
            state = app.inspect()
            command = {"command": "mesh.bridge_edge_loops", "args": {
                "object_id": obj, "edges": edges, "spans": 4, "twist": 0, "taper": .7}}
            dry = app.batch([command], dry_run=True)
            self.assertEqual(app.inspect(), state)
            for invalid in [edges[:-1], edges + [edges[0]]]:
                with self.assertRaises(EzeeError):
                    app.bridge_edge_loops(obj, invalid)
                self.assertEqual(app.inspect(), state)
            change = app.bridge_edge_loops(obj, edges, spans=4, taper=.7)
            self.assertEqual(change, dry["results"][0]["data"]["change"])
            self.assertEqual(len(change["created_faces"]), 16)
            self.assertEqual(len(change["created_vertices"]), 12)
            after = obj.inspect()
            self.assertEqual(after["mesh"]["vertices"][:8], before["mesh"]["vertices"])
            self.assertEqual(after["mesh"]["faces"][:2], before["mesh"]["faces"])
            self.assertTrue(all(face["material_slot"] == 0
                                for face in after["mesh"]["faces"][2:]))
            for key, value in before["mesh"]["uv0"].items():
                self.assertEqual(after["mesh"]["uv0"][key], value)
            digest = app.inspect()["digest"]
            app.undo()
            restored = obj.inspect()
            # Undo restores source IDs and content, but never reuses allocated IDs.
            self.assertEqual(restored["mesh"]["next_component_id"],
                             after["mesh"]["next_component_id"])
            self.assertGreater(restored["mesh"]["next_component_id"],
                               before["mesh"]["next_component_id"])
            restored["mesh"]["next_component_id"] = before["mesh"]["next_component_id"]
            self.assertEqual(restored, before)
            self.assertEqual(app.inspect()["digest"], state["digest"])
            app.redo()
            self.assertEqual(app.inspect()["digest"], digest)
            path = root / "bridge.ezee"
            app.save(path)
            with Client(BINARY, project=path) as reopened:
                self.assertEqual(reopened.inspect()["digest"], digest)
                report = reopened.render(root / "bridge.png", settings={
                    **reopened.inspect()["render_settings"], "width": 32, "height": 24, "samples": 1})
                self.assertEqual(report["triangles"], 36)
            app.undo()
            obj.bridge_edge_loops(edges, spans=4, taper=.7)
            self.assertEqual(obj.inspect()["mesh"]["faces"][:2], before["mesh"]["faces"])

    def test_cli_python_and_mcp_produce_the_same_digest(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            source = root / "caps.ezee"
            with Client(BINARY) as app:
                obj, edges = caps(app)
                app.save(source)
                state = app.inspect()
                args = {"object_id": int(obj), "edges": edges, "spans": 3,
                        "twist": 1, "taper": 1.2}
                commands = [{"command": "mesh.bridge_edge_loops", "args": args}]
                app.commands.mesh_bridge_edge_loops(**args)
                expected = app.inspect()["digest"]
            cli = root / "cli.ezee"
            shutil.copyfile(source, cli)
            result = subprocess.run([BINARY, "run", str(cli), "-"], input=json.dumps(commands),
                                    text=True, capture_output=True, check=True, timeout=30)
            self.assertEqual(json.loads(result.stdout)["digest"], expected)
            with Client(BINARY, project=cli) as reopened:
                self.assertEqual(reopened.inspect()["digest"], expected)
            requests = [
                {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}},
                {"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {
                    "name": "ezee_execute", "arguments": {"commands": commands,
                        "project_id": state["project_id"], "expected_revision": state["revision"]}}},
                {"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {
                    "name": "ezee_inspect", "arguments": {}}},
            ]
            process = subprocess.run([sys.executable, "-m", "ezee.mcp", "--binary", BINARY,
                                      "--project", str(source)],
                input="".join(json.dumps(request) + "\n" for request in requests),
                text=True, capture_output=True, check=True, timeout=30)
            responses = [json.loads(line)["result"] for line in process.stdout.splitlines()]
            self.assertFalse(responses[1]["isError"])
            self.assertEqual(responses[1]["structuredContent"]["digest"], expected)
            self.assertEqual(responses[2]["structuredContent"]["digest"], expected)
