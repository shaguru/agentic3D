"""Multiple loop cuts through SDK handles, generated methods, CLI and MCP."""
import asyncio
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

from ezee import AsyncClient, Client, EzeeError

ROOT = Path(__file__).resolve().parents[2]
BINARY = os.environ.get("EZEE_BINARY", str(ROOT / "target/debug/ezee.exe"))
SEED = {"from": 1, "to": 2}


class MultipleLoopCutTests(unittest.TestCase):
    def test_sdk_handle_dry_run_atomicity_history_replay_save_and_render(self):
        with tempfile.TemporaryDirectory() as folder, Client(BINARY) as app:
            root = Path(folder)
            obj = app.create_cube("Multiple cuts")
            app.uv_box_project(obj)
            obj.select_edges([SEED])
            before = app.inspect()
            command = {"command": "mesh.loop_cut_multiple", "args": {
                "object_id": int(obj), "edge": SEED, "count": 3, "slide": .2}}
            dry = app.batch([command], dry_run=True)
            self.assertEqual(app.inspect(), before)
            for count, slide in [(0, 0), (65, 0), (3, -1), (3, 1)]:
                with self.assertRaises(EzeeError):
                    obj.loop_cut_multiple(SEED, count=count, slide=slide)
                self.assertEqual(app.inspect(), before)
            change = obj.loop_cut_multiple(SEED, count=3, slide=.2)
            self.assertEqual(change, dry["results"][0]["data"]["change"])
            self.assertEqual(len(change["created_vertices"]), 12)
            self.assertEqual(len(change["created_faces"]), 16)
            self.assertEqual(len(change["removed_faces"]), 4)
            self.assertEqual(len(change["selected_edges"]), 12)
            self.assertEqual(len(change["edge_chains"]), 4)
            self.assertEqual(change["split_edges"], [])
            self.assertEqual(app.inspect()["selection"]["edges"], change["selected_edges"])
            inventory = {(entry["edge"]["from"], entry["edge"]["to"])
                         for entry in app.edges(obj)}
            vertices = {vertex["id"] for vertex in obj.inspect()["mesh"]["vertices"]}
            for chain in change["edge_chains"]:
                self.assertEqual(len(chain["vertices"]), 3)
                self.assertEqual(len(chain["replacements"]), 4)
                self.assertTrue(set(chain["vertices"]) <= vertices)
                self.assertTrue(all((edge["from"], edge["to"]) in inventory
                                    for edge in chain["replacements"]))
                self.assertNotIn((chain["original"]["from"], chain["original"]["to"]), inventory)
            digest = app.inspect()["digest"]
            app.undo()
            self.assertEqual(app.inspect()["digest"], before["digest"])
            app.redo()
            self.assertEqual(app.inspect()["digest"], digest)
            journal = app.command_log()
            base = root / "base.ezee"
            base.write_text(json.dumps(journal["base"]), encoding="utf-8")
            with Client(BINARY, project=base) as replay:
                replay.replay_command_log(journal)
                self.assertEqual(replay.inspect()["digest"], digest)
            project = root / "multiple.ezee"
            app.save(project)
            with Client(BINARY, project=project) as reopened:
                self.assertEqual(reopened.inspect()["digest"], digest)
                self.assertEqual(reopened.evaluate(obj)["stats"]["boundary_edges"], 0)
                rendered = reopened.render(root / "multiple.png", settings={
                    **reopened.inspect()["render_settings"], "width": 32,
                    "height": 24, "samples": 1})
                self.assertEqual(rendered["triangles"], 36)

    def test_cli_python_and_mcp_share_digest_and_final_topology(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            source = root / "source.ezee"
            with Client(BINARY) as app:
                obj = app.create_cube("Cross-client loops")
                app.uv_box_project(obj)
                app.save(source)
                state = app.inspect()
                args = {"object_id": int(obj), "edge": SEED, "count": 4, "slide": -.35}
                commands = [{"command": "mesh.loop_cut_multiple", "args": args}]
                expected_change = app.commands.mesh_loop_cut_multiple(**args)["change"]
                expected_digest = app.inspect()["digest"]
            cli = root / "cli.ezee"
            shutil.copyfile(source, cli)
            result = subprocess.run([BINARY, "run", str(cli), "-"], input=json.dumps(commands),
                                    text=True, capture_output=True, check=True, timeout=30)
            self.assertEqual(json.loads(result.stdout)["digest"], expected_digest)
            with Client(BINARY, project=cli) as reopened:
                self.assertEqual(reopened.inspect()["digest"], expected_digest)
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
            self.assertEqual(responses[1]["structuredContent"]["results"][0]["data"]["change"], expected_change)
            self.assertEqual(responses[1]["structuredContent"]["digest"], expected_digest)
            self.assertEqual(responses[2]["structuredContent"]["digest"], expected_digest)

    def test_async_object_handle_uses_the_same_multiple_cut_command(self):
        async def exercise():
            async with AsyncClient(binary=BINARY) as app:
                obj = await app.create_cube("Async loops")
                change = await obj.loop_cut_multiple(SEED, count=2, slide=.25)
                self.assertEqual(len(change["edge_chains"]), 4)
                self.assertEqual(len(change["selected_edges"]), 8)
                self.assertEqual((await obj.evaluate())["stats"]["boundary_edges"], 0)
        asyncio.run(exercise())


if __name__ == "__main__":
    unittest.main()
