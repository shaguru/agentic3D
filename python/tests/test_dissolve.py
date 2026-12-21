"""Edge/vertex dissolve coverage through SDK, CLI, MCP, and replay."""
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


def interior_edge(obj):
    entries = [entry for entry in obj.edges() if len(entry["faces"]) == 2]
    if len(entries) != 1:
        raise AssertionError(f"expected one interior edge, got {entries}")
    return entries[0]["edge"]


class DissolveTests(unittest.TestCase):
    def test_grid_edge_then_collinear_vertex_dissolve_preserves_surface(self):
        with tempfile.TemporaryDirectory() as folder, Client(BINARY) as app:
            grid = app.create_plane("Dissolve fixture", width=4.0, length=2.0,
                                    segments_x=2, segments_y=1)
            edge = interior_edge(grid)
            before = grid.inspect()
            source_positions = {vertex["id"]: vertex["position"]
                                for vertex in before["mesh"]["vertices"]}
            source_uv = {
                vertex_id: uv
                for face in before["mesh"]["faces"]
                for vertex_id, uv in zip(face["vertices"],
                                         before["mesh"]["uv0"][str(face["id"])])
            }
            state = app.inspect()
            arguments = {"object_id": int(grid), "edges": [edge]}
            dry = app.batch([{"command": "mesh.dissolve_edges", "args": arguments}],
                            dry_run=True)
            self.assertEqual(app.inspect(), state)
            result = grid.dissolve_edges([edge])
            self.assertEqual(result, dry["results"][0]["data"])
            self.assertEqual(result["object_id"], int(grid))
            self.assertIn("change", result)
            merged = grid.inspect()["mesh"]
            self.assertEqual(len(merged["faces"]), 4)
            self.assertEqual(len(merged["vertices"]), 6)
            self.assertEqual(grid.evaluate()["stats"]["boundary_edges"], 6)
            self.assertTrue(all(len(face["vertices"]) == 3 for face in merged["faces"]))
            self.assertTrue(all(str(face["id"]) in merged["uv0"]
                                for face in merged["faces"]))
            self.assertNotIn(edge, [entry["edge"] for entry in grid.edges()])
            for face in merged["faces"]:
                self.assertEqual(merged["uv0"][str(face["id"])],
                                 [source_uv[vertex_id] for vertex_id in face["vertices"]])
            for vertex in merged["vertices"]:
                self.assertEqual(vertex["position"], source_positions[vertex["id"]])

            vertex_result = grid.dissolve_vertices([2, 5])
            self.assertEqual(vertex_result["object_id"], int(grid))
            final_mesh = grid.inspect()["mesh"]
            self.assertEqual(len(final_mesh["faces"]), 2)
            self.assertEqual(len(final_mesh["vertices"]), 4)
            self.assertEqual({v["id"] for v in final_mesh["vertices"]}, {1, 3, 4, 6})
            self.assertTrue(all(len(face["vertices"]) == 3 for face in final_mesh["faces"]))
            self.assertEqual(grid.evaluate()["stats"]["boundary_edges"], 4)
            for face in final_mesh["faces"]:
                self.assertEqual(final_mesh["uv0"][str(face["id"])],
                                 [source_uv[vertex_id] for vertex_id in face["vertices"]])
            for vertex in final_mesh["vertices"]:
                self.assertEqual(vertex["position"], source_positions[vertex["id"]])

            digest = app.inspect()["digest"]
            app.undo()
            app.undo()
            restored = grid.inspect()
            self.assertGreaterEqual(restored["mesh"]["next_component_id"],
                                    before["mesh"]["next_component_id"])
            # Undo restores geometry while reserving IDs used by the undone branch.
            restored["mesh"]["next_component_id"] = before["mesh"]["next_component_id"]
            self.assertEqual(restored, before)
            app.redo()
            app.redo()
            self.assertEqual(app.inspect()["digest"], digest)
            project = Path(folder) / "dissolve.ezee"
            app.save(project)
            with Client(BINARY, project=project) as reopened:
                self.assertEqual(reopened.inspect()["digest"], digest)
                self.assertEqual(reopened.object(grid)["mesh"], grid.inspect()["mesh"])
            journal = app.command_log()
            base = Path(folder) / "base.ezee"
            base.write_text(json.dumps(journal["base"]), encoding="utf-8")
            with Client(BINARY, project=base) as replay:
                replay.replay_command_log(journal)
                self.assertEqual(replay.inspect()["digest"], digest)

    def test_async_handle_forwards_both_dissolves(self):
        async def run() -> None:
            async with AsyncClient(binary=BINARY) as app:
                grid = await app.create_plane("Async dissolve", width=4.0, length=2.0,
                                              segments_x=2, segments_y=1)
                edge = next(entry["edge"] for entry in await grid.edges()
                            if len(entry["faces"]) == 2)
                edge_result = await grid.dissolve_edges([edge])
                self.assertEqual(edge_result["object_id"], int(grid))
                vertex_result = await grid.dissolve_vertices([2, 5])
                self.assertEqual(vertex_result["object_id"], int(grid))
                self.assertEqual(len((await grid.inspect())["mesh"]["faces"]), 2)

        asyncio.run(run())

    def test_planar_interior_vertex_fan_dissolves_without_losing_boundary(self):
        with Client(BINARY) as app:
            grid = app.create_plane("Interior fan", width=4.0, length=4.0,
                                    segments_x=2, segments_y=2)
            source = grid.inspect()["mesh"]
            center = next(vertex["id"] for vertex in source["vertices"]
                          if vertex["position"] == [0.0, 0.0, 0.0])
            boundary = {vertex["id"]: vertex["position"] for vertex in source["vertices"]
                        if vertex["id"] != center}
            result = grid.dissolve_vertices([center])
            mesh = grid.inspect()["mesh"]
            self.assertEqual(result["change"]["removed_vertices"], [center])
            self.assertEqual({vertex["id"]: vertex["position"] for vertex in mesh["vertices"]},
                             boundary)
            self.assertFalse(any(center in face["vertices"] for face in mesh["faces"]))
            self.assertEqual(grid.evaluate()["stats"]["boundary_edges"], 8)

    def test_cli_mcp_and_generated_sdk_share_dissolve_results(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            source = root / "source.ezee"
            cli_project = root / "cli.ezee"
            with Client(BINARY) as app:
                grid = app.create_plane("Parity", width=4.0, length=2.0,
                                        segments_x=2, segments_y=1)
                edge = interior_edge(grid)
                app.save(source)
                state = app.inspect()
                arguments = {"object_id": int(grid), "edges": [edge]}
                vertex_arguments = {"object_id": int(grid), "vertex_ids": [2, 5]}
                commands = [{"command": "mesh.dissolve_edges", "args": arguments},
                            {"command": "mesh.dissolve_vertices", "args": vertex_arguments}]
                expected = [app.commands.mesh_dissolve_edges(**arguments),
                            app.commands.mesh_dissolve_vertices(**vertex_arguments)]
                digest = app.inspect()["digest"]
            shutil.copyfile(source, cli_project)
            cli = subprocess.run([BINARY, "run", str(cli_project), "-"],
                                 input=json.dumps(commands), text=True,
                                 capture_output=True, check=True, timeout=30)
            cli_result = json.loads(cli.stdout)
            self.assertEqual([result["data"] for result in cli_result["results"]], expected)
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
            mcp = subprocess.run(
                [sys.executable, "-m", "ezee.mcp", "--binary", BINARY,
                 "--project", str(source)],
                input="".join(json.dumps(item) + "\n" for item in requests),
                text=True, capture_output=True, check=True, timeout=30,
            )
            responses = [json.loads(line)["result"] for line in mcp.stdout.splitlines()]
            for payload in responses[1:3]:
                self.assertFalse(payload["isError"], payload)
                self.assertEqual([result["data"] for result in
                                  payload["structuredContent"]["results"]], expected)
            self.assertEqual(responses[3]["structuredContent"]["digest"], digest)

    def test_invalid_targets_are_atomic(self):
        with Client(BINARY) as app:
            grid = app.create_plane("Dissolve validation", width=4.0, length=2.0,
                                    segments_x=2, segments_y=1)
            before = app.inspect()
            journal = app.command_log()
            boundary = next(entry["edge"] for entry in grid.edges()
                            if len(entry["faces"]) == 1)
            for invoke in (
                lambda: grid.dissolve_edges([boundary]),
                lambda: grid.dissolve_edges([]),
                lambda: grid.dissolve_edges([{"from": 900, "to": 901}]),
                lambda: grid.dissolve_vertices([]),
                lambda: grid.dissolve_vertices([900]),
            ):
                with self.assertRaises(EzeeError):
                    invoke()
                self.assertEqual(app.inspect(), before)
                self.assertEqual(app.command_log(), journal)

    def test_material_boundary_and_nonplanar_face_region_reject_atomically(self):
        with Client(BINARY) as app:
            grid = app.create_plane("Material boundary", width=4.0, length=2.0,
                                    segments_x=2, segments_y=1)
            for name, color in (("Left", [.8, .1, .1, 1.0]),
                                ("Right", [.1, .2, .8, 1.0])):
                app.create_material({"name": name, "base_color": color,
                                     "metallic": 0.0, "roughness": .5})
                grid.add_material_slot(name)
            grid.assign_face_material([7], 0)
            grid.assign_face_material([8], 1)
            cube = app.create_cube("Nonplanar region")
            before = app.inspect()
            journal = app.command_log()
            for invoke in (
                lambda: grid.dissolve_edges([interior_edge(grid)]),
                lambda: cube.dissolve_edges([cube.edges()[0]["edge"]]),
            ):
                with self.assertRaises(EzeeError):
                    invoke()
                self.assertEqual(app.inspect(), before)
                self.assertEqual(app.command_log(), journal)


if __name__ == "__main__":
    unittest.main()
