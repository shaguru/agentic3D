"""Compact agent scene-summary and wireframe snapshot contracts."""
from __future__ import annotations

import os
from pathlib import Path
import json
import subprocess
import sys
import tempfile
import unittest

from jsonschema import Draft7Validator

from ezee import AsyncClient, Client, EzeeError
from ezee.mcp import Server

ROOT = Path(__file__).resolve().parents[2]
BINARY = os.environ.get("EZEE_BINARY", str(ROOT / "target" / "debug" /
                       ("ezee.exe" if os.name == "nt" else "ezee")))


class MCPSnapshotTests(unittest.TestCase):
    def test_snapshot_refreshes_cached_write_guard_for_sdk_and_mcp(self):
        with Client(BINARY) as app:
            cube = app.create_cube("Rediscovery")
            server = Server(app)
            for via_mcp in (False, True):
                # A client can lag a shared editor after a human or another
                # client commits. Snapshot rediscovery must refresh its guard.
                app.revision = 0
                if via_mcp:
                    response = server.handle({"jsonrpc": "2.0", "id": 1,
                        "method": "tools/call", "params": {
                            "name": "ezee_snapshot", "arguments": {}}})["result"]
                    self.assertFalse(response["isError"], response)
                    snapshot = response["structuredContent"]
                else:
                    snapshot = app.snapshot()
                self.assertEqual(app.revision, snapshot["summary"]["revision"])
                self.assertEqual(app.project_id, snapshot["summary"]["project_id"])
                app.commands.scene_rename(object_id=cube,
                                          name="MCP refreshed" if via_mcp else "SDK refreshed")

    def test_summary_and_snapshot_are_bounded_and_deterministic(self):
        with Client(BINARY) as app:
            first = app.create_cube("First")
            second = app.create_cube("Second")
            before = app.inspect()
            journal = app.command_log()
            # Exercise the object filter and an explicit target without asking
            # the host to decode a full polygon mesh.
            server = Server(app)
            tools = {tool["name"]: tool for tool in server.tools}
            for name in ("ezee_summary", "ezee_snapshot"):
                self.assertIn(name, tools)
                self.assertEqual(tools[name]["annotations"]["readOnlyHint"], True)

            summary_request = {"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                "params": {"name": "ezee_summary", "arguments": {
                    "object_ids": [first, second], "target": "source",
                    "max_objects": 1,
                }}}
            summary_response = server.handle(summary_request)["result"]
            self.assertFalse(summary_response["isError"], summary_response)
            summary = summary_response["structuredContent"]
            Draft7Validator(tools["ezee_summary"]["outputSchema"]).validate(summary)
            self.assertEqual(summary["matching_object_count"], 2)
            self.assertEqual(summary["returned_object_count"], 1)
            self.assertEqual(summary["omitted_object_count"], 1)
            self.assertTrue(summary["truncated"])
            self.assertIsNotNone(summary["bounds"])

            snapshot_request = {"jsonrpc": "2.0", "id": 2, "method": "tools/call",
                "params": {"name": "ezee_snapshot", "arguments": {
                    "object_ids": [first], "target": "viewport",
                    "max_vertices": 4, "max_edges": 4,
                }}}
            first_response = server.handle(snapshot_request)["result"]
            second_response = server.handle({**snapshot_request, "id": 3})["result"]
            self.assertFalse(first_response["isError"], first_response)
            self.assertFalse(second_response["isError"], second_response)
            snapshot = first_response["structuredContent"]
            Draft7Validator(tools["ezee_snapshot"]["outputSchema"]).validate(snapshot)
            self.assertEqual(snapshot, second_response["structuredContent"])
            self.assertLessEqual(snapshot["returned_vertices"], 4)
            self.assertLessEqual(snapshot["returned_edges"], 4)
            self.assertTrue(snapshot["wireframes"])
            self.assertIn(snapshot["wireframes"][0]["id_space"], {"source", "evaluated"})
            for wireframe in snapshot["wireframes"]:
                returned_ids = {vertex[0] for vertex in wireframe["vertices"]}
                for edge in wireframe["edges"]:
                    self.assertTrue(set(edge).issubset(returned_ids))
            self.assertEqual(app.inspect(), before)
            self.assertEqual(app.command_log(), journal)

    def test_python_targets_frame_filters_and_read_only_queries(self):
        with Client(BINARY) as app:
            cube = app.create_cube("SDK snapshot")
            modifier = cube.add_transform({
                "translation": [1, 0, 0], "rotation_degrees": [0, 0, 0],
                "scale": [1, 1, 1],
            })
            cube.set_modifier_keyframe(modifier, "transform_translation_x", 0, 0)
            cube.set_modifier_keyframe(modifier, "transform_translation_x", 10, 4)
            app.set_frame(3)
            before = app.inspect()
            source = app.snapshot(object_ids=[cube], target="source", frame=5)
            evaluated = app.snapshot(object_ids=[cube], target="viewport", frame=5)
            self.assertEqual(source["wireframes"][0]["id_space"], "source")
            self.assertEqual(evaluated["wireframes"][0]["id_space"], "evaluated")
            self.assertEqual(source["summary"]["bounds"], {
                "min": [-1, -1, -1], "max": [1, 1, 1],
            })
            self.assertEqual(evaluated["summary"]["bounds"], {
                "min": [1, -1, -1], "max": [3, 1, 1],
            })
            self.assertEqual(app.inspect(), before)
            app.commands.scene_hide(object_id=cube, hidden=True)
            self.assertEqual(app.summary()["matching_object_count"], 0)
            self.assertEqual(app.summary(include_hidden=True)["matching_object_count"], 1)

    def test_invalid_budgets_and_filters_return_structured_errors_without_mutation(self):
        with Client(BINARY) as app:
            app.create_cube("Reject safely")
            server = Server(app)
            before = app.inspect()
            for params in ({"max_objects": 0}, {"max_vertices": 32769},
                           {"max_edges": 65537}, {"object_ids": [9999]},
                           {"target": "camera"}, {"frame": -1},
                           {"unknown": True}):
                response = server.handle({"jsonrpc": "2.0", "id": 1,
                    "method": "tools/call", "params": {
                        "name": "ezee_snapshot", "arguments": params,
                    }})["result"]
                self.assertTrue(response["isError"], params)
                self.assertIn("code", response["structuredContent"]["error"])
                self.assertEqual(app.inspect(), before)
            with self.assertRaises(EzeeError):
                app.summary(max_objects=0)

    def test_mcp_subprocess_preserves_protocol_schemas_and_read_only_snapshot(self):
        with tempfile.TemporaryDirectory() as directory, Client(BINARY) as app:
            cube = app.create_cube("MCP wireframe")
            path = Path(directory) / "snapshot.ezee"
            app.save(path)
            expected = app.snapshot(target="source", object_ids=[cube])
            messages = [
                {"jsonrpc": "2.0", "id": 1, "method": "tools/list"},
                {"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {
                    "name": "ezee_snapshot", "arguments": {
                        "target": "source", "object_ids": [cube],
                    }}},
            ]
            result = subprocess.run(
                [sys.executable, "-m", "ezee.mcp", "--binary", BINARY,
                 "--project", str(path)],
                input="".join(json.dumps(message) + "\n" for message in messages),
                capture_output=True, text=True, check=True, timeout=30,
            )
            listed, response = [json.loads(line) for line in result.stdout.splitlines()]
            tool = next(tool for tool in listed["result"]["tools"]
                        if tool["name"] == "ezee_snapshot")
            snapshot = response["result"]["structuredContent"]
            self.assertFalse(response["result"]["isError"], response)
            Draft7Validator(tool["outputSchema"]).validate(snapshot)
            # Opening a saved document resets the session revision while
            # preserving its digest, bounds, IDs, and wireframe data.
            self.assertEqual(snapshot["wireframes"], expected["wireframes"])
            self.assertEqual(snapshot["summary"]["digest"], expected["summary"]["digest"])


class AsyncSnapshotTests(unittest.IsolatedAsyncioTestCase):
    async def test_async_wrappers_use_the_same_target_and_global_budgets(self):
        async with AsyncClient(binary=BINARY) as app:
            cube = await app.create_cube("Async snapshot")
            summary = await app.summary(object_ids=[cube], target="source", max_objects=1)
            snapshot = await app.snapshot(object_ids=[cube], target="source",
                                          max_vertices=8, max_edges=12)
            self.assertEqual(snapshot["summary"], summary)
            self.assertEqual(snapshot["returned_vertices"], 8)
            self.assertEqual(snapshot["returned_edges"], 12)


if __name__ == "__main__":
    unittest.main()
