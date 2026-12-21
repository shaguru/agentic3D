"""Crossed Knife grids verified by independent planar graph invariants."""
from __future__ import annotations
import asyncio
from collections import Counter
import json
import os
from pathlib import Path
import tempfile
import subprocess
import sys
import unittest
from ezee import AsyncClient, Client

ROOT = Path(__file__).resolve().parents[2]
BINARY = os.environ.get("EZEE_BINARY", str(ROOT / "target/debug/ezee.exe"))


def grid_cuts(mesh):
    face = mesh["faces"][0]
    vertices = face["vertices"]
    def point(edge_index, fraction):
        a, b = vertices[edge_index], vertices[(edge_index + 1) % 4]
        return {"kind": "edge", "edge": {"from": min(a, b), "to": max(a, b)},
                "position": fraction if a < b else 1 - fraction}
    return [{"face_id": face["id"], "start": point(axis, t), "end": point(axis + 2, 1 - t)}
            for axis in [0, 1] for t in [0.25, 0.75]]


class KnifeIntersectionTests(unittest.TestCase):
    def assert_grid(self, mesh, change):
        self.assertEqual(len(mesh["vertices"]), 16)
        self.assertEqual(len(mesh["faces"]), 9)
        self.assertEqual(len(change["selected_edges"]), 12)
        positions = {vertex["id"]: vertex["position"] for vertex in mesh["vertices"]}
        incidence, degree = Counter(), Counter()
        area = 0
        for face in mesh["faces"]:
            vertices = face["vertices"]
            self.assertEqual(len(vertices), 4)
            twice_area = 0
            for a, b in zip(vertices, vertices[1:] + vertices[:1]):
                incidence[tuple(sorted([a, b]))] += 1
                p, q = positions[a], positions[b]
                twice_area += p[0] * q[1] - q[0] * p[1]
            self.assertGreater(twice_area, 0)
            area += twice_area / 2
        self.assertAlmostEqual(area, 16)
        self.assertEqual(Counter(incidence.values()), {1: 12, 2: 12})
        for a, b in incidence:
            degree[a] += 1
            degree[b] += 1
        self.assertEqual(Counter(degree.values()), {2: 4, 3: 8, 4: 4})
        self.assertEqual(len(positions) - len(incidence) + len(mesh["faces"]), 1)

    def test_dry_run_generated_history_save_and_replay_grid(self):
        with tempfile.TemporaryDirectory() as folder, Client(BINARY) as app:
            plane = app.create_plane("Crossed grid", width=4, length=4)
            cuts = grid_cuts(plane.inspect()["mesh"])
            before = app.inspect()["digest"]
            command = {"command": "mesh.knife", "args": {"object_id": int(plane), "cuts": cuts}}
            dry = app.batch([command], dry_run=True)
            self.assertEqual(app.inspect()["digest"], before)
            result = app.commands.mesh_knife(object_id=int(plane), cuts=cuts)
            self.assertEqual(result, dry["results"][0]["data"])
            mesh = plane.inspect()["mesh"]
            self.assert_grid(mesh, result["change"])
            after = app.inspect()["digest"]
            app.undo()
            self.assertEqual(app.inspect()["digest"], before)
            app.redo()
            self.assertEqual(app.inspect()["digest"], after)
            saved, base = Path(folder) / "grid.ezee", Path(folder) / "base.ezee"
            app.save(saved)
            log = app.command_log()
            base.write_text(json.dumps(log["base"]), encoding="utf-8")
            with Client(BINARY, project=base) as replay:
                replay.replay_command_log(log)
                self.assertEqual(replay.inspect()["digest"], after)
                self.assertEqual(replay.object(1)["mesh"], mesh)
            with Client(BINARY, project=saved) as opened:
                self.assertEqual(opened.inspect()["digest"], after)

    def test_async_crossings_share_the_same_result(self):
        async def run():
            async with AsyncClient(BINARY) as app:
                plane = await app.create_plane("Async crossed grid", width=4, length=4)
                result = await plane.knife(grid_cuts((await plane.inspect())["mesh"]))
                self.assert_grid((await plane.inspect())["mesh"], result["change"])
        asyncio.run(run())

    def test_cli_and_mcp_crossings_return_the_same_graph(self):
        with tempfile.TemporaryDirectory() as folder:
            source, project = Path(folder) / "source.ezee", Path(folder) / "cli.ezee"
            with Client(BINARY) as app:
                plane = app.create_plane("Crossed grid", width=4, length=4)
                cuts = grid_cuts(plane.inspect()["mesh"])
                app.save(source)
                state = app.inspect()
            project.write_bytes(source.read_bytes())
            command = {"command": "mesh.knife", "args": {"object_id": 1, "cuts": cuts}}
            commands = json.dumps([command])
            dry = subprocess.run([BINARY, "run", str(project), "-", "--dry-run"],
                input=commands, capture_output=True, text=True, timeout=30)
            self.assertEqual(dry.returncode, 0, dry.stderr)
            self.assertEqual(project.read_bytes(), source.read_bytes())
            actual = subprocess.run([BINARY, "run", str(project), "-"], input=commands,
                capture_output=True, text=True, timeout=30)
            self.assertEqual(actual.returncode, 0, actual.stderr)
            cli_change = json.loads(actual.stdout)["results"][0]["data"]["change"]
            self.assertEqual(cli_change, json.loads(dry.stdout)["results"][0]["data"]["change"])
            with Client(BINARY, project=project) as app:
                self.assert_grid(app.object(1)["mesh"], cli_change)
            requests = [
                {"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {
                    "name": "ezee_execute", "arguments": {"project_id": state["project_id"],
                    "expected_revision": state["revision"], "commands": [command]}}},
                {"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {
                    "name": "ezee_object", "arguments": {"object_id": 1}}},
            ]
            process = subprocess.run([sys.executable, "-m", "ezee.mcp", "--binary", BINARY,
                "--project", str(source)], input="".join(json.dumps(r) + "\n" for r in requests),
                capture_output=True, text=True, timeout=30)
            self.assertEqual(process.returncode, 0, process.stderr)
            responses = [json.loads(line)["result"] for line in process.stdout.splitlines()]
            self.assertTrue(all(not result["isError"] for result in responses))
            mcp_change = responses[0]["structuredContent"]["results"][0]["data"]["change"]
            self.assertEqual(mcp_change, cli_change)
            self.assert_grid(responses[1]["structuredContent"]["mesh"], mcp_change)
