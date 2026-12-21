"""Component edits through real Rust CLI, SDK, generated API and MCP."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from ezee import Client, EzeeError

ROOT = Path(__file__).resolve().parents[2]
BINARY = os.environ.get("EZEE_BINARY", str(ROOT / "target/debug/ezee.exe"))
MOVE = {"translation": [0, 0, .4], "rotation_degrees": [0, 0, 0], "scale": [1, 1, 1]}


class ComponentTransformTests(unittest.TestCase):
    def test_shape_target_helpers_preserve_basis_and_round_trip(self):
        with tempfile.TemporaryDirectory() as directory, Client(BINARY) as app:
            cube = app.create_cube("Target editing")
            app.uv_box_project(cube)
            shape = app.add_shape_key(cube, "Lift")
            app.add_shape_key(cube, "Untouched")
            app.set_shape_key_keyframe(cube, shape, 0, 0)
            app.set_shape_key_keyframe(cube, shape, 12, 1)
            before = cube.inspect()
            state = app.inspect()
            app.transform_shape_key(cube, shape, {"faces": [10]}, MOVE)
            after = cube.inspect()
            self.assertEqual(after["mesh"], before["mesh"])
            self.assertEqual(after["shape_keys"][1], before["shape_keys"][1])
            self.assertEqual(after["shape_keys"][0]["keyframes"],
                             before["shape_keys"][0]["keyframes"])
            self.assertNotEqual(after["shape_keys"][0]["vertices"],
                                before["shape_keys"][0]["vertices"])
            self.assertEqual(app.inspect()["selection"], state["selection"])
            app.undo()
            self.assertEqual(cube.inspect(), before)
            app.redo()
            self.assertEqual(cube.inspect(), after)
            cube.transform_shape_key(shape, {"vertices": [7]}, MOVE,
                                     space="world", pivot=[0, 0, 0])
            expected = cube.inspect()
            self.assertEqual(expected["mesh"], before["mesh"])
            path = Path(directory) / "target.ezee"
            app.save(path)
            with Client(BINARY, project=path) as reopened:
                self.assertEqual(reopened.object(cube.id), expected)

    def test_sdk_typed_surface_dry_run_history_replay_save_and_render(self):
        with tempfile.TemporaryDirectory() as directory, Client(BINARY) as app:
            root = Path(directory)
            obj = app.create_cube("Source edit")
            app.uv_box_project(obj)
            app.command("mesh.select_faces", object_id=obj, face_ids=[10])
            before = app.object(obj)
            before_state = app.inspect()
            command = {"command": "mesh.transform_components", "args": {
                "object_id": obj, "targets": {"faces": [10]}, "transform": MOVE}}
            dry = app.batch([command], dry_run=True)
            self.assertEqual(app.inspect(), before_state)
            result = app.transform_components(obj, {"faces": [10]}, MOVE)
            self.assertEqual(result, dry["results"][0]["data"])
            self.assertEqual(result["vertex_ids"], [5, 6, 7, 8])
            self.assertEqual(result["pivot"], [0, 0, 1])
            after = app.object(obj)
            self.assertEqual(after["mesh"]["uv0"], before["mesh"]["uv0"])
            self.assertEqual(after["mesh"]["faces"], before["mesh"]["faces"])
            self.assertEqual(app.inspect()["selection"], before_state["selection"])
            app.undo()
            self.assertEqual(app.inspect()["digest"], before_state["digest"])
            app.redo()
            app.commands.mesh_transform_components(object_id=obj, targets={"faces": [10]},
                transform={**MOVE, "translation": [0, 0, 0], "scale": [.8, .8, 1]})
            digest = app.inspect()["digest"]
            path = root / "transformed.ezee"
            app.save(path)
            journal = app.command_log()
            self.assertEqual(journal["entries"][-1]["operation"]["commands"][0]["command"], "mesh.transform_components")
            base_path = root / "base.ezee"
            base_path.write_text(json.dumps(journal["base"]), encoding="utf-8")
            with Client(BINARY, project=base_path) as replayed:
                replayed.replay_command_log(journal)
                self.assertEqual(replayed.inspect()["digest"], digest)
            with Client(BINARY, project=path) as reopened:
                self.assertEqual(reopened.inspect()["digest"], digest)
                report = reopened.render(root / "render.png", settings={
                    **reopened.inspect()["render_settings"], "width": 32, "height": 24, "samples": 1})
                self.assertEqual(report["triangles"], 12)

    def test_failed_edits_and_stale_revisions_preserve_live_state(self):
        with Client(BINARY) as app:
            obj = app.create_cube()
            before = app.inspect()
            log = app.command_log()
            for targets, transform in [
                ({}, MOVE), ({"vertices": [999]}, MOVE),
                ({"faces": [10, 10]}, MOVE),
                ({"faces": [10]}, {**MOVE, "translation": [0, 0, -2]}),
                ({"faces": [10]}, {**MOVE, "scale": [0, 1, 1]}),
            ]:
                with self.assertRaises(EzeeError):
                    app.transform_components(obj, targets, transform)
                self.assertEqual(app.inspect(), before)
                self.assertEqual(app.command_log(), log)
            with self.assertRaises(EzeeError) as stale:
                app.request("command.execute", {"project_id": app.project_id, "expected_revision": 0,
                    "commands": [{"command": "mesh.transform_components", "args": {
                        "object_id": obj, "targets": {"faces": [10]}, "transform": MOVE}}]})
            self.assertEqual(stale.exception.code, "revision_conflict")

    def test_cli_and_mcp_expose_the_same_component_contract(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            path = root / "cli.ezee"
            subprocess.run([BINARY, "new", str(path)], check=True, capture_output=True)
            commands = [{"command": "mesh.transform_components", "args": {
                "object_id": 1, "targets": {"faces": [10]}, "transform": MOVE}}]
            result = subprocess.run([BINARY, "run", str(path), "-"],
                input=json.dumps(commands), text=True, check=True, capture_output=True)
            self.assertEqual(json.loads(result.stdout)["results"][0]["result"], "GeometryChanged")
            with Client(BINARY, project=path) as inspector:
                state = inspector.inspect()
            requests = [
                {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}},
                {"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {
                    "name": "ezee_commands", "arguments": {"name": "mesh.transform_components"}}},
                {"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {
                    "name": "ezee_execute", "arguments": {"commands": commands,
                        "project_id": state["project_id"], "expected_revision": state["revision"]}}},
            ]
            process = subprocess.run([sys.executable, "-m", "ezee.mcp", "--binary", BINARY, "--project", str(path)],
                input="".join(json.dumps(request)+"\n" for request in requests),
                text=True, capture_output=True, check=True, timeout=30)
            responses = [json.loads(line)["result"] for line in process.stdout.splitlines()]
            self.assertFalse(responses[1]["isError"])
            self.assertEqual(responses[1]["structuredContent"]["commands"][0]["name"], "mesh.transform_components")
            self.assertFalse(responses[2]["isError"])
            self.assertEqual(responses[2]["structuredContent"]["results"][0]["data"]["vertex_ids"], [5, 6, 7, 8])
