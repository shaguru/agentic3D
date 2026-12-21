"""Interior-edge Connect lifecycle through live Python, async, and MCP clients."""
from __future__ import annotations

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from jsonschema import Draft7Validator
from ezee import AsyncClient, Client, EzeeError


ROOT = Path(__file__).resolve().parents[2]
BINARY = os.environ.get("EZEE_BINARY", str(ROOT / "target/debug/ezee.exe"))
RING = [{"from": vertex, "to": vertex + 4} for vertex in range(1, 5)]


class ConnectEdgesIntegrationTests(unittest.TestCase):
    def test_handle_dry_run_history_save_and_replay_preserve_the_contract(self):
        with tempfile.TemporaryDirectory() as folder, Client(BINARY) as app:
            cube = app.create_cube("Connect ring")
            app.uv_box_project(cube)
            cube.select_edges(RING)
            before = app.inspect()["digest"]
            with self.assertRaises(EzeeError):
                cube.connect_edges(RING, segments=0)
            self.assertEqual(app.inspect()["digest"], before)
            command = {"command": "mesh.connect_edges", "args": {
                "object_id": int(cube), "edges": RING, "segments": 2, "slide": 0.25}}
            dry = app.batch([command], dry_run=True)
            self.assertTrue(dry["dry_run"])
            self.assertEqual(len(dry["results"][0]["data"]["change"]["selected_edges"]), 8)
            self.assertEqual(app.inspect()["digest"], before)
            change = cube.connect_edges(RING, segments=2, slide=0.25)
            self.assertEqual(len(change["selected_edges"]), 8)
            self.assertEqual(len(cube.inspect()["mesh"]["faces"]), 14)
            after = app.inspect()["digest"]
            app.undo()
            self.assertEqual(app.inspect()["digest"], before)
            app.redo()
            self.assertEqual(app.inspect()["digest"], after)
            path = Path(folder) / "connect.ezee"
            app.save(path)
            with Client(BINARY, project=path) as reopened:
                self.assertEqual(reopened.inspect()["digest"], after)
            log = app.command_log()
            base = Path(folder) / "base.ezee"
            base.write_text(json.dumps(log["base"]), encoding="utf-8")
            with Client(BINARY, project=base) as replay:
                replay.replay_command_log(log)
                self.assertEqual(replay.inspect()["digest"], after)

    def test_mcp_execute_discovers_and_validates_connect_result(self):
        process = subprocess.Popen(
            [sys.executable, "-m", "ezee.mcp", "--binary", BINARY],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True,
        )
        request_id = 0

        def request(method, params=None):
            nonlocal request_id
            request_id += 1
            payload = {"jsonrpc": "2.0", "id": request_id, "method": method}
            if params is not None:
                payload["params"] = params
            process.stdin.write(json.dumps(payload) + "\n")
            process.stdin.flush()
            return json.loads(process.stdout.readline())["result"]

        def call(name, arguments=None):
            result = request("tools/call", {"name": name, "arguments": arguments or {}})
            self.assertFalse(result.get("isError"), result)
            return result["structuredContent"]

        try:
            tools = {tool["name"]: tool for tool in request("tools/list")["tools"]}
            registry = call("ezee_registry", {"name": "mesh.connect_edges"})
            self.assertEqual(registry["entries"][0]["name"], "mesh.connect_edges")
            state = call("ezee_inspect")
            created = call("ezee_execute", {
                "project_id": state["project_id"], "expected_revision": state["revision"],
                "commands": [{"command": "scene.create_cube", "args": {"name": "MCP ring", "size": 2.0}}],
            })
            object_id = created["results"][0]["data"]["id"]
            # Omitted optional args exercise the Rust command defaults through MCP.
            result = call("ezee_execute", {
                "project_id": created["project_id"], "expected_revision": created["revision"],
                "commands": [{"command": "mesh.connect_edges", "args": {"object_id": object_id, "edges": RING}}],
            })
            Draft7Validator(tools["ezee_execute"]["outputSchema"]).validate(result)
            self.assertEqual(len(result["results"][0]["data"]["change"]["selected_edges"]), 4)
        finally:
            process.terminate()
            process.wait(timeout=5)
            process.stdin.close()
            process.stdout.close()


class AsyncConnectEdgesIntegrationTests(unittest.IsolatedAsyncioTestCase):
    async def test_async_handle_connect_routes_same_arguments(self):
        async with AsyncClient(binary=BINARY) as app:
            cube = await app.create_cube("Async ring")
            change = await cube.connect_edges(RING, segments=2, slide=-0.25)
            self.assertEqual(len(change["selected_edges"]), 8)
            self.assertEqual(len((await cube.inspect())["mesh"]["faces"]), 14)
