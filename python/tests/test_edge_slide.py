"""Existing-edge slide coverage through SDK, generated commands, CLI and MCP."""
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
SEED = {"from": 1, "to": 2}


class EdgeSlideTests(unittest.TestCase):
    def test_slide_preserves_ids_uv_materials_selection_and_replays(self):
        with tempfile.TemporaryDirectory() as folder, Client(BINARY) as app:
            cube = app.create_cube("Existing loop")
            app.uv_box_project(cube)
            material = app.create_material({"name": "Slide surface",
                "base_color": [.2, .3, .4, 1], "metallic": .2, "roughness": .5})
            app.add_material_slot(cube, material)
            app.assign_face_material(cube, [9], 0)
            edges = cube.loop_cut(SEED)["selected_edges"]
            before = cube.inspect()
            state = app.inspect()
            original_edges = cube.edges()
            arguments = {"object_id": int(cube), "edges": edges, "factor": .5}
            dry = app.batch([{"command": "mesh.slide_edges", "args": arguments}],
                            dry_run=True)
            self.assertEqual(app.inspect(), state)
            result = app.commands.mesh_slide_edges(**arguments)
            self.assertEqual(result, dry["results"][0]["data"])
            self.assertEqual(result["object_id"], int(cube))
            self.assertEqual(len(result["vertex_ids"]), 4)
            self.assertEqual(len(result["face_ids"]), 8)
            self.assertEqual(result["pivot"], [0, 0, 0])
            after = cube.inspect()
            self.assertEqual(after["mesh"]["faces"], before["mesh"]["faces"])
            self.assertEqual(after["mesh"]["uv0"], before["mesh"]["uv0"])
            self.assertEqual(after["mesh"]["next_component_id"],
                             before["mesh"]["next_component_id"])
            self.assertEqual(after["material_slots"], before["material_slots"])
            self.assertEqual(cube.edges(), original_edges)
            self.assertEqual(app.inspect()["selection"], state["selection"])
            moved = set(result["vertex_ids"])
            for old, new in zip(before["mesh"]["vertices"], after["mesh"]["vertices"]):
                self.assertEqual(old["id"], new["id"])
                if old["id"] in moved:
                    self.assertAlmostEqual(abs(new["position"][0]), .5, places=6)
                    self.assertEqual(old["position"][1:], new["position"][1:])
                else:
                    self.assertEqual(new, old)
            self.assertEqual(cube.evaluate()["stats"]["boundary_edges"], 0)

            # Input order and endpoint direction never define the rail sign.
            app.undo()
            self.assertEqual(cube.inspect(), before)
            self.assertEqual(app.inspect()["digest"], state["digest"])
            reversed_edges = [{"from": edge["to"], "to": edge["from"]}
                              for edge in reversed(edges)]
            self.assertEqual(cube.slide_edges(reversed_edges, .5), result)
            self.assertEqual(cube.inspect(), after)
            digest = app.inspect()["digest"]
            app.undo()
            app.redo()
            self.assertEqual(app.inspect()["digest"], digest)
            project = Path(folder) / "slide.ezee"
            app.save(project)
            journal = app.command_log()
            base = Path(folder) / "base.ezee"
            base.write_text(json.dumps(journal["base"]), encoding="utf-8")
            with Client(BINARY, project=project) as reopened:
                self.assertEqual(reopened.inspect()["digest"], digest)
            with Client(BINARY, project=base) as replay:
                replay.replay_command_log(journal)
                self.assertEqual(replay.inspect()["digest"], digest)

    def test_partial_duplicate_loops_and_invalid_factors_are_atomic(self):
        with Client(BINARY) as app:
            cube = app.create_cube("Slide validation")
            edges = cube.loop_cut(SEED)["selected_edges"]
            before = app.inspect()
            journal = app.command_log()
            cases = [(edges, factor) for factor in [-1.0, 1.0]]
            cases.extend((invalid, .2) for invalid in
                         [[], edges[:1], [edges[0], edges[0]], [{"from": 900, "to": 901}]])
            for targets, factor in cases:
                with self.assertRaises(EzeeError):
                    app.slide_edges(cube, targets, factor)
                self.assertEqual(app.inspect(), before)
                self.assertEqual(app.command_log(), journal)
            # JSON transport rejects NaN/Infinity locally before sending a request.
            for factor in [float("inf"), float("nan")]:
                with self.assertRaises(ValueError):
                    app.slide_edges(cube, edges, factor)
                self.assertEqual(app.inspect(), before)
                self.assertEqual(app.command_log(), journal)

    def test_neighboring_loops_slide_together_with_coherent_rail_orientation(self):
        with Client(BINARY) as app:
            cube = app.create_cube("Neighboring loops")
            edges = cube.loop_cut_multiple(SEED, count=2)["selected_edges"]
            source = cube.inspect()["mesh"]
            before = {vertex["id"]: vertex["position"] for vertex in source["vertices"]}
            result = cube.slide_edges(edges, .2)
            self.assertEqual(len(result["vertex_ids"]), 8)
            after = cube.inspect()["mesh"]
            displacements = []
            for vertex in after["vertices"]:
                if vertex["id"] in result["vertex_ids"]:
                    old = before[vertex["id"]]
                    displacements.append(vertex["position"][0] - old[0])
                    self.assertEqual(vertex["position"][1:], old[1:])
            for distance in displacements:
                self.assertAlmostEqual(abs(distance), 2 / 3 * .2, places=6)
                self.assertAlmostEqual(distance, displacements[0], places=6)
            self.assertEqual(after["faces"], source["faces"])
            self.assertEqual(cube.evaluate()["stats"]["boundary_edges"], 0)

    def test_cli_mcp_and_generated_python_have_identical_results(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            source = root / "source.ezee"
            with Client(BINARY) as app:
                cube = app.create_cube("Slide parity")
                edges = cube.loop_cut(SEED)["selected_edges"]
                app.save(source)
                state = app.inspect()
                arguments = {"object_id": int(cube), "edges": edges, "factor": -.3}
                commands = [{"command": "mesh.slide_edges", "args": arguments}]
                expected = app.commands.mesh_slide_edges(**arguments)
                digest = app.inspect()["digest"]
            cli_project = root / "cli.ezee"
            shutil.copyfile(source, cli_project)
            process = subprocess.run([BINARY, "run", str(cli_project), "-"],
                input=json.dumps(commands), text=True, capture_output=True, check=True, timeout=30)
            response = json.loads(process.stdout)
            self.assertEqual(response["results"][0]["data"], expected)
            self.assertEqual(response["digest"], digest)
            requests = [
                {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}},
                {"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {
                    "name": "ezee_execute", "arguments": {"commands": commands,
                        "project_id": state["project_id"], "expected_revision": state["revision"],
                        "dry_run": True}}},
                {"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {
                    "name": "ezee_execute", "arguments": {"commands": commands,
                        "project_id": state["project_id"], "expected_revision": state["revision"]}}},
                {"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {
                    "name": "ezee_inspect", "arguments": {}}},
            ]
            process = subprocess.run([sys.executable, "-m", "ezee.mcp", "--binary", BINARY,
                "--project", str(source)], input="".join(json.dumps(r) + "\n" for r in requests),
                text=True, capture_output=True, check=True, timeout=30)
            responses = [json.loads(line)["result"] for line in process.stdout.splitlines()]
            for index in [1, 2]:
                self.assertFalse(responses[index]["isError"], responses[index])
                self.assertEqual(responses[index]["structuredContent"]["results"][0]["data"], expected)
            self.assertEqual(responses[3]["structuredContent"]["digest"], digest)

    def test_async_handle_slides_open_chain_ending_at_boundaries(self):
        async def run() -> None:
            async with AsyncClient(binary=BINARY) as app:
                grid = await app.create_plane("Open chain", width=4, length=2,
                                              segments_x=2, segments_y=2)
                mesh = (await grid.inspect())["mesh"]
                positions = {vertex["id"]: vertex["position"] for vertex in mesh["vertices"]}
                edges = [entry["edge"] for entry in await grid.edges()
                         if len(entry["faces"]) == 2 and
                         all(abs(positions[entry["edge"][end]][0]) < 1e-6
                             for end in ["from", "to"])]
                self.assertEqual(len(edges), 2)
                result = await grid.slide_edges(edges, .25)
                self.assertEqual(len(result["vertex_ids"]), 3)
                self.assertEqual(len(result["face_ids"]), 4)
                after = (await grid.inspect())["mesh"]
                self.assertEqual(after["uv0"], mesh["uv0"])
                for vertex in after["vertices"]:
                    if vertex["id"] in result["vertex_ids"]:
                        self.assertAlmostEqual(abs(vertex["position"][0]), .5, places=6)
                self.assertEqual((await grid.evaluate())["stats"]["boundary_edges"], 8)

        asyncio.run(run())


if __name__ == "__main__":
    unittest.main()
