"""Mask contracts through real Python SDK, MCP, and Rust subprocesses."""
import copy
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from ezee import Client, EzeeError


class ModifierMaskIntegrationTests(unittest.TestCase):
    def setUp(self):
        self.binary = os.environ.get("EZEE_BINARY", str(
            Path(__file__).resolve().parents[2] / "target" / "debug" /
            ("ezee.exe" if os.name == "nt" else "ezee")))

    def test_sdk_masks_visibility_switch_clear_rollback_and_reopen(self):
        with tempfile.TemporaryDirectory() as folder:
            project = Path(folder) / "masks.ezee"
            with Client(self.binary) as app:
                edge_object = app.create_cube("Rounded edges")
                app.uv_box_project(edge_object)
                edges = [{"from": 2, "to": 6}, {"from": 5, "to": 6}]
                app.select_edges(edge_object, edges)
                source = app.object(edge_object)["mesh"]
                selection = app.inspect()["selection"]
                modifier_id = app.add_bevel(
                    edge_object, .2, segments=4, profile=.7,
                    edge_mask=[{"from": 6, "to": 5}, {"from": 6, "to": 2}])
                edge_eval = app.evaluate(edge_object)
                self.assertEqual(app.object(edge_object)["mesh"], source)
                self.assertEqual(app.inspect()["selection"], selection)
                self.assertEqual(edge_eval["stats"]["boundary_edges"], 0)
                self.assertGreater(edge_eval["stats"]["faces"], 8)
                self.assertEqual(len(edge_eval["mesh"]["uv0"]), edge_eval["stats"]["faces"])
                modifier = app.object(edge_object)["modifiers"][0]
                self.assertEqual(modifier["data"]["edge_mask"], edges)

                # A mask replacement uses the same complete typed setter as the UI.
                vertex_modifier = copy.deepcopy(modifier)
                vertex_modifier["data"].update(
                    edge_mask=[], vertex_mask=[6, 2], segments=1, profile=.5)
                app.modifier_set(edge_object, vertex_modifier)
                self.assertEqual(app.evaluate(edge_object)["stats"]["vertices"], 12)
                cleared = app.object(edge_object)["modifiers"][0]
                cleared["data"]["vertex_mask"] = []
                app.modifier_set(edge_object, cleared)
                self.assertEqual(app.evaluate(edge_object)["stats"]["vertices"], 24)
                app.modifier_set(edge_object, modifier)

                before = app.inspect()
                for args in [
                    {"edge_mask": edges, "vertex_mask": [1]},
                    {"edge_mask": [edges[0], edges[0]]},
                    {"vertex_mask": [1, 1]},
                    {"vertex_mask": [1], "segments": 2},
                    {"edge_mask": [{"from": 1, "to": 999}]},
                ]:
                    with self.subTest(args=args), self.assertRaises(EzeeError):
                        app.add_bevel(edge_object, .01, **args)
                    self.assertEqual(app.inspect(), before)
                invalid = copy.deepcopy(modifier)
                invalid["data"]["vertex_mask"] = [1]
                with self.assertRaises(EzeeError):
                    app.modifier_set(edge_object, invalid)
                self.assertEqual(app.inspect(), before)

                modifier["data"]["show_viewport"] = False
                app.modifier_set(edge_object, modifier)
                self.assertEqual(app.evaluate(edge_object)["mesh"], source)
                self.assertEqual(app.evaluate(edge_object, "render")["mesh"], edge_eval["mesh"])

                vertex_object = app.create_cube("Corners")
                command = {"command": "modifier.add_bevel", "args": {
                    "object_id": vertex_object, "name": "Corners", "width": .2,
                    "segments": 1, "profile": .5, "vertex_mask": [6, 2]}}
                before = app.inspect()
                predicted = app.batch([command], dry_run=True)
                self.assertEqual(app.inspect(), before)
                committed = app.batch([command])
                self.assertEqual(predicted["results"], committed["results"])
                vertex_eval = app.evaluate(vertex_object)
                self.assertEqual(vertex_eval["stats"]["vertices"], 12)
                self.assertEqual(app.object(vertex_object)["modifiers"][0]["data"]["vertex_mask"], [2, 6])
                app.save(project)
                digest = app.inspect()["digest"]

            with Client(self.binary, project=project) as app:
                self.assertEqual(app.inspect()["schema_version"], 22)
                self.assertEqual(app.inspect()["digest"], digest)
                self.assertEqual(app.evaluate(edge_object, "render")["mesh"], edge_eval["mesh"])
                self.assertEqual(app.evaluate(vertex_object), vertex_eval)
                app.modifier_apply(edge_object, modifier_id, target="render")
                self.assertEqual(app.object(edge_object)["mesh"], edge_eval["mesh"])
                self.assertEqual(app.object(edge_object)["modifiers"], [])
                app.undo()
                self.assertEqual(app.inspect()["digest"], digest)
                app.redo()
                self.assertEqual(app.object(edge_object)["mesh"], edge_eval["mesh"])

    def test_mcp_discovers_executes_and_persists_masks_with_atomic_failures(self):
        with tempfile.TemporaryDirectory() as folder:
            source = Path(folder) / "source.ezee"
            output = Path(folder) / "masked.ezee"
            with Client(self.binary) as app:
                app.create_cube("Edge mask")
                app.create_cube("Vertex mask")
                app.save(source)
                original = app.inspect()
            guard = {"project_id": original["project_id"], "expected_revision": original["revision"]}
            changed_guard = {**guard, "expected_revision": guard["expected_revision"] + 1}
            commands = [
                {"command": "modifier.add_bevel", "args": {
                    "object_id": 1, "name": "Edge mask", "width": .2,
                    "segments": 6, "profile": .65, "edge_mask": [{"from": 2, "to": 6}]}},
                {"command": "modifier.add_bevel", "args": {
                    "object_id": 2, "name": "Vertex mask", "width": .2,
                    "segments": 1, "profile": .5, "vertex_mask": [2, 6]}},
            ]
            requests = []

            def rpc(method, params=None):
                requests.append({"jsonrpc": "2.0", "id": len(requests) + 1,
                                 "method": method, "params": params or {}})

            def call(name, arguments=None):
                rpc("tools/call", {"name": name, "arguments": arguments or {}})

            rpc("initialize")
            rpc("tools/list")
            call("ezee_execute", {**guard, "commands": commands, "dry_run": True})
            call("ezee_inspect")
            call("ezee_execute", {**guard, "commands": commands})
            call("ezee_inspect")
            call("ezee_evaluate", {"object_id": 1, "target": "render"})
            call("ezee_evaluate", {"object_id": 2})
            call("ezee_object", {"object_id": 1})
            call("ezee_execute", {**changed_guard, "commands": [{
                "command": "modifier.add_bevel", "args": {
                    **commands[0]["args"], "vertex_mask": [1]}}]})
            call("ezee_inspect")
            call("ezee_save", {**changed_guard, "path": str(output)})
            result = subprocess.run(
                [sys.executable, "-m", "ezee.mcp", "--binary", self.binary, "--project", str(source)],
                input="".join(json.dumps(request) + "\n" for request in requests),
                text=True, capture_output=True, timeout=30, check=True)
            responses = [json.loads(line)["result"] for line in result.stdout.splitlines()]
            self.assertEqual(len(responses), len(requests))
            execute = next(t for t in responses[1]["tools"] if t["name"] == "ezee_execute")
            definition = execute["inputSchema"]["definitions"]["BevelModifier"]
            for field in ("edge_mask", "vertex_mask"):
                self.assertIn(field, definition["properties"])
                self.assertNotIn(field, definition["required"])
                self.assertEqual(definition["properties"][field]["default"], [])
                self.assertIn(field, execute["description"])
            self.assertFalse(responses[2]["isError"])
            self.assertEqual(responses[3]["structuredContent"], original)
            self.assertFalse(responses[4]["isError"])
            self.assertEqual(responses[2]["structuredContent"]["results"],
                             responses[4]["structuredContent"]["results"])
            edited = responses[5]["structuredContent"]
            edge_eval = responses[6]["structuredContent"]
            vertex_eval = responses[7]["structuredContent"]
            self.assertGreater(edge_eval["stats"]["faces"], 7)
            self.assertEqual(vertex_eval["stats"]["vertices"], 12)
            self.assertEqual(len(responses[8]["structuredContent"]["mesh"]["vertices"]), 8)
            self.assertTrue(responses[9]["isError"])
            self.assertEqual(responses[9]["structuredContent"]["error"]["code"], "invalid_argument")
            self.assertEqual(responses[10]["structuredContent"], edited)
            self.assertFalse(responses[11]["isError"])
            with Client(self.binary, project=output) as app:
                self.assertEqual(app.inspect()["digest"], edited["digest"])
                self.assertEqual(app.evaluate(1, "render"), edge_eval)
                self.assertEqual(app.evaluate(2), vertex_eval)


if __name__ == "__main__":
    unittest.main()
