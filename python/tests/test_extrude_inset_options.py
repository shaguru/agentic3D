"""Advanced modeling options through public synchronous, asynchronous and MCP APIs."""
import asyncio
import json
import os
from pathlib import Path
import tempfile
import unittest

from ezee import AsyncClient, Client, EzeeError
from ezee.mcp import Server

ROOT = Path(__file__).resolve().parents[2]
BINARY = os.environ.get("EZEE_BINARY", str(ROOT / "target/debug/ezee.exe"))


class ExtrudeInsetOptionsTests(unittest.TestCase):
    def test_handles_preserve_advanced_options_validation_history_and_replay(self):
        with tempfile.TemporaryDirectory() as folder, Client(BINARY) as app:
            grid = app.create_plane("Region", width=4, length=2,
                                     segments_x=2, segments_y=2)
            faces = [face["id"] for face in grid.inspect()["mesh"]["faces"]]
            source = app.inspect()
            for callback in (
                lambda: grid.inset(faces, 1.0, percentage=True, individual=False),
                lambda: grid.extrude(faces, .4, direction=[0, 0, 0]),
            ):
                with self.assertRaises(EzeeError):
                    callback()
                self.assertEqual(app.inspect(), source)
            caps = grid.inset(faces, .25, percentage=True, individual=False)
            self.assertEqual(len(caps), 4)
            mesh = grid.inspect()["mesh"]
            points = {vertex["id"]: vertex["position"] for vertex in mesh["vertices"]}
            cap_points = [points[v] for face in mesh["faces"] if face["id"] in caps
                          for v in face["vertices"]]
            self.assertAlmostEqual(max(p[0] for p in cap_points), 1.5)
            self.assertAlmostEqual(max(p[1] for p in cap_points), .75)
            caps = grid.extrude(caps, .4, direction=[0, 0, 10])
            self.assertEqual(len(caps), 4)
            digest = app.inspect()["digest"]
            app.undo()
            app.redo()
            self.assertEqual(app.inspect()["digest"], digest)
            project = Path(folder) / "options.ezee"
            app.save(project)
            with Client(BINARY, project=project) as reopened:
                self.assertEqual(reopened.inspect()["digest"], digest)
            log = app.command_log()
            base = Path(folder) / "base.ezee"
            base.write_text(json.dumps(log["base"]), encoding="utf-8")
            with Client(BINARY, project=base) as replay:
                replay.replay_command_log(log)
                self.assertEqual(replay.inspect()["digest"], digest)

    def test_mcp_options_dry_run_matches_generated_command_and_rejects_stale_revision(self):
        with Client(BINARY) as app:
            cube = app.create_cube("MCP options")
            state = app.inspect()
            command = {"command": "mesh.extrude_options", "args": {
                "object_id": int(cube), "face_ids": [10, 14], "distance": .3,
                "individual": True, "direction": None}}
            server = Server(app)
            args = {"project_id": state["project_id"], "expected_revision": state["revision"],
                    "commands": [command], "dry_run": True}
            def execute(arguments):
                return server.handle({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                    "params": {"name": "ezee_execute", "arguments": arguments}})["result"]
            preview = execute(args)
            self.assertFalse(preview["isError"], preview)
            self.assertEqual(app.inspect(), state)
            result = app.commands.mesh_extrude_options(**command["args"])
            self.assertEqual(result, preview["structuredContent"]["results"][0]["data"])
            self.assertEqual(len(result["change"]["selected_faces"]), 2)
            after = app.inspect()
            stale = execute({**args, "dry_run": False})
            self.assertTrue(stale["isError"])
            self.assertIn("revision_conflict", stale["content"][0]["text"])
            self.assertEqual(app.inspect(), after)

    def test_async_handles_forward_percentage_region_and_individual_direction_options(self):
        async def run():
            async with AsyncClient(binary=BINARY) as app:
                grid = await app.create_plane("Async region", segments_x=2, segments_y=2)
                faces = [face["id"] for face in (await grid.inspect())["mesh"]["faces"]]
                caps = await grid.inset(faces, .2, percentage=True, individual=False)
                caps = await grid.extrude(caps, .4, individual=True, direction=[0, 0, 3])
                self.assertEqual(len(caps), 4)
                self.assertEqual((await app.inspect())["selection"]["faces"], caps)
                cube = await app.create_cube("Async individual")
                self.assertEqual(len(await cube.extrude([10, 14], .2, individual=True)), 2)
        asyncio.run(run())


if __name__ == "__main__":
    unittest.main()
