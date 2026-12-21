"""Miter policy and overlap-clamp contracts through sync/async/CLI/MCP."""
from __future__ import annotations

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


class BevelOptionsTests(unittest.TestCase):
    def test_default_parity_explicit_miters_clamp_metadata_and_atomic_failures(self):
        with Client(BINARY) as app:
            legacy = app.create_cube("Legacy")
            explicit = app.create_cube("Explicit")
            old = app.bevel(legacy, .2, segments=1, profile=.5)
            options = app.commands.mesh_bevel_options(
                object_id=int(explicit), width=.2, segments=1, profile=.5,
                miter="auto", clamp_overlap=False)
            self.assertAlmostEqual(options["requested_width"], .2)
            self.assertAlmostEqual(options["effective_width"], .2)
            self.assertFalse(options["clamped"])
            self.assertEqual(options["change"], old["change"])
            self.assertNotIn("effective_width", old)

            patch = app.create_cube("Patch")
            sharp = app.create_cube("Sharp")
            patch_result = patch.bevel(.2, segments=1, miter="patch")
            sharp_result = sharp.bevel(.2, segments=1, miter="sharp")
            self.assertAlmostEqual(patch_result["requested_width"], .2)
            self.assertAlmostEqual(sharp_result["requested_width"], .2)
            self.assertFalse(patch_result["clamped"])
            self.assertFalse(sharp_result["clamped"])
            self.assertNotEqual(app.object(patch)["mesh"]["vertices"],
                                app.object(sharp)["mesh"]["vertices"])

            clamped = app.create_cube("Clamp")
            result = clamped.bevel(2.0, segments=1, miter="patch", clamp_overlap=True)
            self.assertTrue(result["clamped"])
            self.assertEqual(result["requested_width"], 2.0)
            self.assertGreater(result["effective_width"], 0.0)
            self.assertLess(result["effective_width"], 2.0)
            self.assertEqual(app.evaluate(clamped)["stats"]["boundary_edges"], 0)

            strict = app.create_cube("Strict")
            before = app.inspect()
            with self.assertRaises(EzeeError):
                strict.bevel(2.0, segments=1, miter="patch")
            self.assertEqual(app.inspect(), before)
            with self.assertRaises(EzeeError):
                strict.bevel(.2, miter="bogus")
            self.assertEqual(app.inspect(), before)
            journal = app.command_log()
            for invoke in [
                lambda: strict.bevel(.2, segments=17, miter="patch", clamp_overlap=True),
                lambda: strict.bevel_edges([], 2.0, miter="patch", clamp_overlap=True),
            ]:
                with self.assertRaises(EzeeError):
                    invoke()
                self.assertEqual(app.inspect(), before)
                self.assertEqual(app.command_log(), journal)

    def test_async_handles_forward_edge_and_modifier_options(self):
        async def async_check() -> None:
            async with AsyncClient(binary=BINARY) as app:
                cube = await app.create_cube("Async options")
                result = await cube.bevel(.2, segments=1, miter="patch")
                self.assertAlmostEqual(result["requested_width"], .2)
                masked = await app.create_cube("Async masked")
                edge_result = await masked.bevel_edges([{"from": 1, "to": 2}], .2,
                                                       miter="sharp")
                self.assertFalse(edge_result["clamped"])
                modifier_cube = await app.create_cube("Async modifier")
                modifier = await modifier_cube.add_bevel(.2, segments=1,
                                                        miter="sharp", clamp_overlap=True)
                self.assertIsInstance(int(modifier), int)
        asyncio.run(async_check())

    def test_cli_mcp_generated_parity_dry_run_history_save_and_replay(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            source = root / "source.ezee"
            cli = root / "cli.ezee"
            with Client(BINARY) as app:
                cube = app.create_cube("Parity")
                edges = [{"from": 1, "to": 2}]
                app.save(source)
                state = app.inspect()
                args = {"object_id": int(cube), "edges": edges, "width": .2,
                        "segments": 1, "profile": .5, "miter": "sharp",
                        "clamp_overlap": False}
                commands = [{"command": "mesh.bevel_edges_options", "args": args}]
                dry = app.batch(commands, dry_run=True)
                self.assertEqual(app.inspect(), state)
                expected = app.commands.mesh_bevel_edges_options(**args)
                self.assertEqual(expected, dry["results"][0]["data"])
                digest = app.inspect()["digest"]
                project = root / "finished.ezee"
                app.save(project)
                app.undo()
                self.assertEqual(app.inspect()["digest"], state["digest"])
                app.redo()
                self.assertEqual(app.inspect()["digest"], digest)
                journal = app.command_log()
                base = root / "base.ezee"
                base.write_text(json.dumps(journal["base"]), encoding="utf-8")
                with Client(BINARY, project=base) as replay:
                    replay.replay_command_log(journal)
                    self.assertEqual(replay.inspect()["digest"], digest)
                with Client(BINARY, project=project) as reopened:
                    self.assertEqual(reopened.inspect()["schema_version"], 22)
                    self.assertEqual(reopened.inspect()["digest"], digest)
                shutil.copyfile(source, cli)
            response = subprocess.run([BINARY, "run", str(cli), "-"],
                                      input=json.dumps(commands), text=True,
                                      capture_output=True, check=True, timeout=30)
            cli_result = json.loads(response.stdout)
            actual = cli_result["results"][0]["data"]
            self.assertEqual(actual["change"], expected["change"])
            self.assertEqual(actual["clamped"], expected["clamped"])
            for field in ["requested_width", "effective_width"]:
                self.assertAlmostEqual(actual[field], expected[field])
            self.assertEqual(cli_result["digest"], digest)
            requests = [
                {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}},
                {"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {
                    "name": "ezee_execute", "arguments": {
                        "project_id": state["project_id"],
                        "expected_revision": state["revision"],
                        "commands": commands, "dry_run": True}}},
                {"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {
                    "name": "ezee_execute", "arguments": {
                        "project_id": state["project_id"],
                        "expected_revision": state["revision"],
                        "commands": commands}}},
                {"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {
                    "name": "ezee_inspect", "arguments": {}}},
            ]
            mcp = subprocess.run([sys.executable, "-m", "ezee.mcp", "--binary", BINARY,
                                  "--project", str(source)],
                                 input="".join(json.dumps(item) + "\n" for item in requests),
                                 text=True, capture_output=True, check=True, timeout=30)
            responses = [json.loads(line)["result"] for line in mcp.stdout.splitlines()]
            for payload in responses[1:3]:
                self.assertFalse(payload["isError"], payload)
                self.assertEqual(payload["structuredContent"]["results"][0]["data"], expected)
            self.assertEqual(responses[3]["structuredContent"]["digest"], digest)

    def test_modifier_evaluation_visibility_set_apply_and_vertex_guard(self):
        with tempfile.TemporaryDirectory() as folder, Client(BINARY) as app:
            modified = app.create_cube("Candidate")
            direct = app.create_cube("Candidate")
            app.uv_box_project(modified)
            app.uv_box_project(direct)
            source = modified.inspect()["mesh"]
            modifier = modified.add_bevel(2.0, miter="patch", clamp_overlap=True)
            result = direct.bevel(2.0, miter="patch", clamp_overlap=True)
            self.assertTrue(result["clamped"])
            evaluated = modified.evaluate()
            self.assertEqual(modified.inspect()["mesh"], source)
            self.assertEqual(evaluated["mesh"], direct.inspect()["mesh"])
            self.assertEqual(evaluated["stats"]["boundary_edges"], 0)
            settings = modifier.data()
            self.assertEqual(settings["data"]["miter"], "patch")
            self.assertTrue(settings["data"]["clamp_overlap"])
            self.assertEqual(settings["data"]["width"], 2.0)
            settings["data"]["show_viewport"] = False
            modifier.set(settings)
            self.assertEqual(modified.evaluate()["mesh"], source)
            self.assertEqual(modified.evaluate("render")["mesh"], evaluated["mesh"])
            modifier.apply(target="render")
            self.assertEqual(modified.inspect()["mesh"], evaluated["mesh"])
            app.undo()
            self.assertEqual(modifier.data()["data"]["miter"], "patch")

            vertex = app.create_cube("Vertex mask guard")
            before = app.inspect()
            for options in [{"miter": "patch"}, {"clamp_overlap": True}]:
                with self.assertRaises(EzeeError):
                    vertex.add_bevel(.2, vertex_mask=[1], **options)
                self.assertEqual(app.inspect(), before)
            project = Path(folder) / "modifiers.ezee"
            final_evaluated = modified.evaluate("render")
            app.save(project)
            digest = app.inspect()["digest"]
            with Client(BINARY, project=project) as reopened:
                self.assertEqual(reopened.inspect()["digest"], digest)
                self.assertEqual(reopened.evaluate(modified, "render"), final_evaluated)


if __name__ == "__main__":
    unittest.main()
