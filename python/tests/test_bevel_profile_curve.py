"""Custom bevel profile curves through sync/async handles and CLI/MCP."""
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
CURVE = [[1.0, 0.0], [.3, .3], [0.0, 1.0]]
ASYMMETRIC = [[1.0, 0.0], [.65, .05], [.3, .25], [.08, .6], [0.0, 1.0]]
EDGES = [{"from": 2, "to": 6}, {"from": 5, "to": 6}, {"from": 6, "to": 7}]


class BevelProfileCurveTests(unittest.TestCase):
    def assertCurveEqual(self, actual, expected):
        self.assertEqual(len(actual), len(expected))
        for actual_point, expected_point in zip(actual, expected):
            self.assertEqual(len(actual_point), 2)
            for actual_value, expected_value in zip(actual_point, expected_point):
                self.assertAlmostEqual(actual_value, expected_value)

    def test_sync_and_async_helpers_preserve_defaults_and_forward_curves(self):
        with Client(BINARY) as app:
            old = app.create_cube("Default")
            explicit_none = app.create_cube("Default")
            first = old.bevel(.2, segments=2)
            second = explicit_none.bevel(.2, segments=2, profile_curve=None)
            self.assertEqual(first["change"], second["change"])
            self.assertNotIn("effective_width", first)
            self.assertNotIn("effective_width", second)
            self.assertEqual(old.inspect()["mesh"], explicit_none.inspect()["mesh"])

            custom = app.create_cube("Custom")
            result = custom.bevel(.2, segments=2, profile_curve=CURVE)
            self.assertAlmostEqual(result["effective_width"], .2)
            self.assertFalse(result["clamped"])
            self.assertEqual(custom.evaluate()["stats"]["boundary_edges"], 0)
            self.assertNotEqual(custom.inspect()["mesh"]["vertices"],
                                old.inspect()["mesh"]["vertices"])
            named = app.registry("mesh.bevel_options", include_schemas=True)
            entry = next(item for item in named["entries"] if item["name"] == "mesh.bevel_options")
            self.assertIn("profile_curve", entry["input_schema"]["properties"])
            self.assertNotIn("profile_curve", entry["input_schema"].get("required", []))

        async def check_async():
            async with AsyncClient(binary=BINARY) as app:
                all_edges = await app.create_cube("Async all")
                result = await all_edges.bevel(.2, segments=2, profile_curve=CURVE)
                self.assertFalse(result["clamped"])
                selected = await app.create_cube("Async edges")
                result = await selected.bevel_edges(EDGES, .2, segments=4,
                                                   profile_curve=ASYMMETRIC)
                self.assertFalse(result["clamped"])
                modified = await app.create_cube("Async modifier")
                modifier = await modified.add_bevel(.2, segments=2, profile_curve=CURVE)
                data = await app.object(modified)
                self.assertEqual(data["modifiers"][0]["data"]["id"], int(modifier))
                self.assertCurveEqual(data["modifiers"][0]["data"]["profile_curve"], CURVE)
                self.assertEqual((await modified.evaluate())["stats"]["boundary_edges"], 0)
        asyncio.run(check_async())

    def test_modifier_curve_persistence_visibility_apply_and_vertex_guard(self):
        with tempfile.TemporaryDirectory() as folder, Client(BINARY) as app:
            modified = app.create_cube("Candidate")
            direct = app.create_cube("Candidate")
            app.uv_box_project(modified)
            app.uv_box_project(direct)
            source = modified.inspect()["mesh"]
            modifier = modified.add_bevel(.2, segments=4, edge_mask=EDGES,
                                         profile_curve=ASYMMETRIC, miter="sharp")
            direct.bevel_edges(EDGES, .2, segments=4, profile_curve=ASYMMETRIC,
                               miter="sharp")
            self.assertEqual(modified.inspect()["mesh"], source)
            expected = direct.inspect()["mesh"]
            self.assertEqual(modified.evaluate()["mesh"], expected)
            settings = modifier.data()
            self.assertCurveEqual(settings["data"]["profile_curve"], ASYMMETRIC)
            settings["data"]["show_viewport"] = False
            modifier.set(settings)
            self.assertEqual(modified.evaluate()["mesh"], source)
            self.assertEqual(modified.evaluate("render")["mesh"], expected)
            modifier.apply(target="render")
            self.assertEqual(modified.inspect()["mesh"], expected)
            app.undo()
            self.assertCurveEqual(modifier.data()["data"]["profile_curve"], ASYMMETRIC)

            vertex = app.create_cube("Vertex guard")
            before = app.inspect()
            with self.assertRaises(EzeeError):
                vertex.add_bevel(.2, segments=1, vertex_mask=[1],
                                 profile_curve=[[1, 0], [0, 1]])
            self.assertEqual(app.inspect(), before)
            project = Path(folder) / "curves.ezee"
            final_evaluation = modified.evaluate("render")
            app.save(project)
            digest = app.inspect()["digest"]
            with Client(BINARY, project=project) as reopened:
                self.assertEqual(reopened.inspect()["schema_version"], 22)
                self.assertEqual(reopened.inspect()["digest"], digest)
                self.assertEqual(reopened.evaluate(modified, "render"), final_evaluation)
                self.assertCurveEqual(reopened.object(modified)["modifiers"][0]["data"]["profile_curve"],
                                      ASYMMETRIC)

    def test_invalid_profiles_reject_atomically_even_with_clamping(self):
        with Client(BINARY) as app:
            cube = app.create_cube("Validation")
            before = app.inspect()
            journal = app.command_log()
            for curve, segments in [
                ([], 1),
                ([[1, 0]], 1),
                ([[.9, 0], [0, 1]], 1),
                ([[1, 0], [.3, .3], [0, .9]], 2),
                ([[1, 0], [.7, .7], [0, 1]], 2),
                ([[1, 0], [.5, .5], [0, 1]], 2),
                ([[1, 0], [1.1, .1], [0, 1]], 2),
                ([[1, 0], [.3, .3], [.3, .3], [0, 1]], 3),
                (CURVE, 1),
                ([[1, 0], [.3], [0, 1]], 2),
            ]:
                with self.subTest(curve=curve, segments=segments):
                    with self.assertRaises(EzeeError):
                        cube.bevel_edges(EDGES, .2, segments=segments,
                                         profile_curve=curve, clamp_overlap=True)
                    self.assertEqual(app.inspect(), before)
                    self.assertEqual(app.command_log(), journal)
            with self.assertRaises(ValueError):
                cube.bevel(.2, segments=2,
                           profile_curve=[[1, 0], [float("nan"), .3], [0, 1]])
            self.assertEqual(app.inspect(), before)
            self.assertEqual(app.command_log(), journal)

    def test_generated_cli_mcp_dry_run_history_and_replay_share_curve_result(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            source = root / "source.ezee"
            cli_project = root / "cli.ezee"
            with Client(BINARY) as app:
                cube = app.create_cube("Curve parity")
                app.uv_box_project(cube)
                app.save(source)
                state = app.inspect()
                arguments = {"object_id": int(cube), "edges": EDGES, "width": .2,
                             "segments": 4, "profile": .5, "miter": "sharp",
                             "clamp_overlap": False, "profile_curve": ASYMMETRIC}
                commands = [{"command": "mesh.bevel_edges_options", "args": arguments}]
                dry = app.batch(commands, dry_run=True)
                self.assertEqual(app.inspect(), state)
                expected = app.commands.mesh_bevel_edges_options(**arguments)
                self.assertEqual(expected, dry["results"][0]["data"])
                digest = app.inspect()["digest"]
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
                shutil.copyfile(source, cli_project)
            output = subprocess.run([BINARY, "run", str(cli_project), "-"],
                                    input=json.dumps(commands), text=True,
                                    capture_output=True, check=True, timeout=30)
            actual = json.loads(output.stdout)
            self.assertEqual(actual["digest"], digest)
            self.assertEqual(actual["results"][0]["data"]["change"], expected["change"])
            for field in ("requested_width", "effective_width"):
                self.assertAlmostEqual(actual["results"][0]["data"][field], expected[field])
            requests = [
                {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}},
                {"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {
                    "name": "ezee_execute", "arguments": {
                        "project_id": state["project_id"], "expected_revision": state["revision"],
                        "commands": commands, "dry_run": True}}},
                {"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {
                    "name": "ezee_execute", "arguments": {
                        "project_id": state["project_id"], "expected_revision": state["revision"],
                        "commands": commands}}},
                {"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {
                    "name": "ezee_inspect", "arguments": {}}},
            ]
            output = subprocess.run([sys.executable, "-m", "ezee.mcp", "--binary", BINARY,
                                     "--project", str(source)],
                                    input="".join(json.dumps(item) + "\n" for item in requests),
                                    text=True, capture_output=True, check=True, timeout=30)
            responses = [json.loads(line)["result"] for line in output.stdout.splitlines()]
            for result in responses[1:3]:
                self.assertFalse(result["isError"], result)
                self.assertEqual(result["structuredContent"]["results"][0]["data"], expected)
            self.assertEqual(responses[3]["structuredContent"]["digest"], digest)


if __name__ == "__main__":
    unittest.main()
