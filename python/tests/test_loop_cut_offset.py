"""Absolute loop-cut offset coverage through SDK, generated API and MCP."""
from __future__ import annotations

import asyncio
import json
import math
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

from ezee import AsyncClient, Client, EzeeError
from ezee.mcp import Server

ROOT = Path(__file__).resolve().parents[2]
BINARY = os.environ.get("EZEE_BINARY", str(ROOT / "target/debug/ezee.exe"))
SEED = {"from": 1, "to": 2}


class LoopCutOffsetTests(unittest.TestCase):
    def test_absolute_offset_is_meter_based_atomic_and_replayable(self):
        with tempfile.TemporaryDirectory() as folder, Client(BINARY) as app:
            cube = app.create_cube("Absolute loop offsets")
            source_positions = {vertex["id"]: vertex["position"]
                                for vertex in cube.inspect()["mesh"]["vertices"]}
            zero = app.batch([{"command": "mesh.loop_cut_offset", "args": {
                "object_id": int(cube), "edge": SEED, "count": 3, "offset": 0.0}}],
                dry_run=True)
            legacy = app.batch([{"command": "mesh.loop_cut_multiple", "args": {
                "object_id": int(cube), "edge": SEED, "count": 3, "slide": 0.0}}],
                dry_run=True)
            self.assertEqual(zero["results"], legacy["results"])
            before = app.inspect()
            dry = app.batch([{"command": "mesh.loop_cut_offset", "args": {
                "object_id": int(cube), "edge": SEED, "count": 3, "offset": .25}}],
                dry_run=True)
            self.assertEqual(app.inspect(), before)
            result = app.commands.mesh_loop_cut_offset(object_id=int(cube), edge=SEED,
                                                       count=3, offset=.25)
            self.assertEqual(result, dry["results"][0]["data"])
            change = result["change"]
            self.assertEqual(len(change["created_vertices"]), 12)
            self.assertEqual(len(change["edge_chains"]), 4)
            self.assertEqual(len(change["selected_edges"]), 12)
            positions = {vertex["id"]: vertex["position"]
                         for vertex in cube.inspect()["mesh"]["vertices"]}
            seed_chain = next(chain for chain in change["edge_chains"] if chain["original"] == SEED)
            for vertex_id, expected_distance in zip(seed_chain["vertices"], [.75, 1.25, 1.75]):
                self.assertAlmostEqual(math.dist(source_positions[1], positions[vertex_id]),
                                       expected_distance, places=5)
            digest = app.inspect()["digest"]
            app.undo()
            self.assertEqual(app.inspect()["digest"], before["digest"])
            app.redo()
            self.assertEqual(app.inspect()["digest"], digest)
            project = Path(folder) / "offset.ezee"
            app.save(project)
            journal = app.command_log()
            base = Path(folder) / "base.ezee"
            base.write_text(json.dumps(journal["base"]), encoding="utf-8")
            with Client(BINARY, project=project) as reopened:
                self.assertEqual(reopened.inspect()["digest"], digest)
                self.assertEqual(reopened.evaluate(cube)["stats"]["boundary_edges"], 0)
            with Client(BINARY, project=base) as replay:
                replay.replay_command_log(journal)
                self.assertEqual(replay.inspect()["digest"], digest)

    def test_offset_cli_mcp_and_python_digest_parity(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            source = root / "source.ezee"
            with Client(BINARY) as app:
                cube = app.create_cube("Offset parity")
                app.uv_box_project(cube)
                app.save(source)
                state = app.inspect()
                arguments = {"object_id": int(cube), "edge": SEED, "count": 4, "offset": -.15}
                commands = [{"command": "mesh.loop_cut_offset", "args": arguments}]
                expected = app.commands.mesh_loop_cut_offset(**arguments)
                digest = app.inspect()["digest"]
            cli_project = root / "cli.ezee"
            shutil.copyfile(source, cli_project)
            result = subprocess.run([BINARY, "run", str(cli_project), "-"],
                input=json.dumps(commands), text=True, capture_output=True, check=True, timeout=30)
            self.assertEqual(json.loads(result.stdout)["digest"], digest)
            requests = [
                {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}},
                {"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {
                    "name": "ezee_execute", "arguments": {"commands": commands,
                        "project_id": state["project_id"], "expected_revision": state["revision"]}}},
                {"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {
                    "name": "ezee_inspect", "arguments": {}}},
            ]
            result = subprocess.run([sys.executable, "-m", "ezee.mcp", "--binary", BINARY,
                "--project", str(source)], input="".join(json.dumps(r) + "\n" for r in requests),
                text=True, capture_output=True, check=True, timeout=30)
            responses = [json.loads(line)["result"] for line in result.stdout.splitlines()]
            self.assertFalse(responses[1]["isError"], responses[1])
            self.assertEqual(responses[1]["structuredContent"]["results"][0]["data"], expected)
            self.assertEqual(responses[2]["structuredContent"]["digest"], digest)

    def test_invalid_absolute_offsets_leave_revision_and_history_unchanged(self):
        with Client(BINARY) as app:
            cube = app.create_cube("Invalid offsets")
            before = app.inspect()
            # Cube seed length is two meters; this puts all three cuts outside.
            for count, offset in [(0, 0.1), (65, 0.1), (3, 2.0), (3, -2.0)]:
                with self.assertRaises(EzeeError):
                    cube.loop_cut_offset(SEED, count=count, offset=offset)
                self.assertEqual(app.inspect(), before)
            # Non-finite floats reject locally before JSON can reach the process.
            with self.assertRaises(ValueError):
                cube.loop_cut_offset(SEED, count=3, offset=float("nan"))
            self.assertEqual(app.inspect(), before)

    def test_mcp_and_async_surfaces_use_the_same_offset_command(self):
        with Client(BINARY) as app:
            cube = app.create_cube("MCP offset")
            state = app.inspect()
            command = {"command": "mesh.loop_cut_offset", "args": {
                "object_id": int(cube), "edge": SEED, "count": 2, "offset": -.2}}
            server = Server(app)
            response = server.handle({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                "params": {"name": "ezee_execute", "arguments": {
                    "project_id": state["project_id"], "expected_revision": state["revision"],
                    "commands": [command], "dry_run": True}}})["result"]
            self.assertFalse(response["isError"], response)
            self.assertEqual(app.inspect(), state)

        async def run() -> None:
            async with AsyncClient(binary=BINARY) as app:
                obj = await app.create_cube("Async offset")
                change = await obj.loop_cut_offset(SEED, count=2, offset=.2)
                self.assertEqual(len(change["edge_chains"]), 4)
                self.assertEqual(len(change["selected_edges"]), 8)
                self.assertEqual((await obj.evaluate())["stats"]["boundary_edges"], 0)

        asyncio.run(run())


if __name__ == "__main__":
    unittest.main()
