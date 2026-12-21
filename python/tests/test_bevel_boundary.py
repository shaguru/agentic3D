"""Open-boundary bevel through SDK handles, modifiers, CLI, MCP, and replay."""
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
CURVE = [[1.0, 0.0], [.65, .05], [.3, .25], [.08, .6], [0.0, 1.0]]


class RecordingClient(Client):
    def command(self, name, /, **args):
        self.last_command = (name, args)
        return super().command(name, **args)


def open_book(app, name="Open book"):
    obj = app.create_cube(name)
    app.delete_faces(obj, [10, 12, 13, 14])
    edges = [entry["edge"] for entry in obj.edges() if len(entry["faces"]) == 2]
    if len(edges) != 1:
        raise AssertionError(f"expected one two-face edge, got {edges}")
    return obj, edges


class BevelBoundaryTests(unittest.TestCase):
    @staticmethod
    def mesh_without_name(mesh):
        value = dict(mesh)
        value.pop("name", None)
        return value

    def assertWidth(self, result, requested, *, clamped=False):
        self.assertAlmostEqual(result["requested_width"], requested)
        self.assertEqual(result["clamped"], clamped)
        self.assertGreater(result["effective_width"], 0)
        if clamped:
            self.assertLess(result["effective_width"], requested)
        else:
            self.assertAlmostEqual(result["effective_width"], requested)

    def test_legacy_defaults_keep_wire_routing_and_closed_results(self):
        class Recorder:
            def command(self, name, **args):
                return {"command": name, "args": args}

        recorder = Recorder()
        self.assertEqual(Client.bevel_edges(recorder, 1, [{"from": 1, "to": 2}], .2), {
            "command": "mesh.bevel_edges", "args": {
                "object_id": 1, "edges": [{"from": 1, "to": 2}],
                "width": .2, "segments": 1, "profile": .5}})
        self.assertEqual(Client.bevel_vertices(recorder, 1, [1], .2), {
            "command": "mesh.bevel_vertices", "args": {
                "object_id": 1, "vertex_ids": [1], "width": .2,
                "segments": 1, "profile": .5}})
        for options in [{"clamp_overlap": True}, {"profile_curve": [[1, 0], [0, 1]]}]:
            with self.assertRaisesRegex(ValueError, "require boundary=True"):
                Client.bevel_vertices(recorder, 1, [1], .2, **options)
        with RecordingClient(BINARY) as app:
            legacy = app.create_cube("Legacy")
            explicit = app.create_cube("Legacy")
            a = legacy.bevel_vertices([1], .2)
            b = explicit.bevel_vertices([1], .2, boundary=False)
            self.assertEqual(a, {**b, "object_id": int(legacy)})
            self.assertNotIn("effective_width", a)
            self.assertEqual(legacy.inspect()["mesh"], explicit.inspect()["mesh"])
            closed_edges = app.create_cube("Closed edges")
            allowed_edges = app.create_cube("Closed edges")
            a = closed_edges.bevel_edges([{"from": 1, "to": 2}], .2, segments=4)
            b = allowed_edges.bevel_edges([{"from": 2, "to": 1}], .2, segments=4,
                                          allow_open=True)
            self.assertEqual(a["change"], b["change"])
            self.assertWidth(b, .2)
            self.assertEqual(closed_edges.inspect()["mesh"], allowed_edges.inspect()["mesh"])
            modifier_source = app.create_cube("Default modifier")
            modifier_source.add_bevel(.1)
            self.assertEqual(app.last_command, ("modifier.add_bevel", {
                "object_id": int(modifier_source), "name": "Bevel", "width": .1,
                "segments": 1, "profile": .5, "edge_mask": [], "vertex_mask": []}))
            explicit_closed = app.create_cube("Explicit closed modifier")
            explicit_closed.add_bevel(.1, boundary_mode="closed_only")
            self.assertEqual(app.last_command, ("modifier.add_bevel", {
                "object_id": int(explicit_closed), "name": "Bevel", "width": .1,
                "segments": 1, "profile": .5, "edge_mask": [], "vertex_mask": []}))
            plane = app.create_plane("Explicit opt-in")
            state = app.inspect()
            with self.assertRaises(EzeeError):
                plane.bevel_vertices([1], .1)
            self.assertEqual(app.inspect(), state)

    def test_boundary_corner_scalar_custom_curve_canonical_order_and_clamping(self):
        with Client(BINARY) as app:
            panel = app.create_plane("Boundary corners", width=2, length=2)
            reverse = app.create_plane("Boundary corners", width=2, length=2)
            source = panel.inspect()["mesh"]
            result = panel.bevel_vertices([1, 2, 3, 4], .25, segments=4,
                                         boundary=True, profile_curve=CURVE)
            reverse_result = reverse.bevel_vertices([4, 3, 2, 1], .25, segments=4,
                                                    boundary=True, profile_curve=CURVE)
            self.assertWidth(result, .25)
            self.assertEqual(result["change"], reverse_result["change"])
            mesh = panel.inspect()["mesh"]
            self.assertEqual(mesh, reverse.inspect()["mesh"])
            self.assertGreater(len(mesh["vertices"]), len(source["vertices"]))
            self.assertGreater(panel.evaluate()["stats"]["boundary_edges"], 4)
            for vertex in mesh["vertices"]:
                self.assertAlmostEqual(vertex["position"][2], 0)
            self.assertTrue(all(len(mesh["uv0"][str(face["id"])]) == len(face["vertices"])
                                for face in mesh["faces"]))
            chamfer = app.create_plane("Chamfer", width=2, length=2)
            rounded = app.create_plane("Round", width=2, length=2)
            chamfer.bevel_vertices([1], .2, segments=1, boundary=True)
            rounded.bevel_vertices([1], .2, segments=4, profile=.7, boundary=True)
            self.assertGreater(len(rounded.inspect()["mesh"]["vertices"]),
                               len(chamfer.inspect()["mesh"]["vertices"]))
            clamped = app.create_plane("Clamped", width=2, length=2)
            result = clamped.bevel_vertices([1, 2, 3, 4], 2, segments=4,
                                           boundary=True, clamp_overlap=True)
            self.assertWidth(result, 2, clamped=True)

    def test_open_interior_edge_preserves_open_surface_and_rejects_boundary_edges(self):
        with Client(BINARY) as app:
            book, edges = open_book(app)
            reverse, reverse_edges = open_book(app)
            old = {vertex["id"]: vertex["position"] for vertex in book.inspect()["mesh"]["vertices"]}
            result = book.bevel_edges(edges, .2, segments=4, allow_open=True,
                                      profile_curve=CURVE)
            reverse.bevel_edges([{"from": e["to"], "to": e["from"]} for e in reverse_edges],
                                .2, segments=4, allow_open=True, profile_curve=CURVE)
            self.assertWidth(result, .2)
            self.assertEqual(book.inspect()["mesh"], reverse.inspect()["mesh"])
            self.assertGreater(book.evaluate()["stats"]["boundary_edges"], 0)
            for vertex in book.inspect()["mesh"]["vertices"]:
                if vertex["id"] in {3, 4, 5, 6}:
                    self.assertEqual(vertex["position"], old[vertex["id"]])
            invalid, _ = open_book(app)
            boundary = next(entry["edge"] for entry in invalid.edges() if len(entry["faces"]) == 1)
            state, log = app.inspect(), app.command_log()
            with self.assertRaises(EzeeError):
                invalid.bevel_edges([boundary], 2, allow_open=True, clamp_overlap=True)
            self.assertEqual(app.inspect(), state)
            self.assertEqual(app.command_log(), log)
            clamped, clamp_edges = open_book(app, "Clamped open book")
            result = clamped.bevel_edges(clamp_edges, 2, segments=4, allow_open=True,
                                         clamp_overlap=True)
            self.assertWidth(result, 2, clamped=True)

    def test_sheet_rim_with_explicit_thickness_keeps_editable_sheet_and_reopens(self):
        with tempfile.TemporaryDirectory() as folder, Client(BINARY) as app:
            obj = app.create_plane("Rim", width=2, length=2)
            cage = obj.inspect()["mesh"]
            rim = next(r["edge"] for r in obj.edges() if len(r["faces"]) == 1)
            shell = obj.add_solidify(.25)
            plain = obj.evaluate()["mesh"]
            bevel = obj.add_bevel(.04, segments=2, edge_mask=[rim])
            rounded = obj.evaluate()
            self.assertEqual(rounded["stats"]["boundary_edges"], 0)
            self.assertGreater(len(rounded["mesh"]["vertices"]), len(plain["vertices"]))
            self.assertEqual(obj.evaluate("render")["mesh"], rounded["mesh"])
            self.assertEqual(obj.inspect()["mesh"], cage)
            path = Path(folder) / "rim.ezee"
            app.save(path)
            with Client(BINARY, project=path) as reopened:
                self.assertEqual(reopened.object(obj)["mesh"], cage)
                self.assertEqual(reopened.evaluate(obj)["mesh"], rounded["mesh"])
                self.assertEqual(reopened.object(obj)["modifiers"][1]["data"]["edge_mask"], [rim])
            bevel.remove()
            self.assertEqual(obj.evaluate()["mesh"], plain)
            shell.remove()
            self.assertEqual(obj.evaluate()["stats"]["boundary_edges"], 4)

    def test_modifiers_preserve_source_evaluate_match_apply_and_persist_modes(self):
        with tempfile.TemporaryDirectory() as folder, Client(BINARY) as app:
            panel = app.create_plane("Modifier panel", width=2, length=2)
            direct = app.create_plane("Direct panel", width=2, length=2)
            source = panel.inspect()["mesh"]
            modifier = panel.add_bevel(.2, segments=4, vertex_mask=[1, 2, 3, 4],
                                       profile_curve=CURVE, boundary_mode="boundary_vertices")
            direct.bevel_vertices([1, 2, 3, 4], .2, segments=4, boundary=True,
                                   profile_curve=CURVE)
            expected = direct.inspect()["mesh"]
            self.assertEqual(panel.inspect()["mesh"], source)
            self.assertEqual(self.mesh_without_name(panel.evaluate()["mesh"]),
                             self.mesh_without_name(expected))
            settings = modifier.data()
            self.assertEqual(settings["data"]["boundary_mode"], "boundary_vertices")
            settings["data"]["show_viewport"] = False
            modifier.set(settings)
            self.assertEqual(panel.evaluate()["mesh"], source)
            self.assertEqual(self.mesh_without_name(panel.evaluate("render")["mesh"]),
                             self.mesh_without_name(expected))
            modifier.apply(target="render")
            self.assertEqual(self.mesh_without_name(panel.inspect()["mesh"]),
                             self.mesh_without_name(expected))
            app.undo()
            book, edges = open_book(app, "Modifier book")
            direct_book, direct_edges = open_book(app, "Direct book")
            book_source = book.inspect()["mesh"]
            book_modifier = book.add_bevel(.2, segments=4, edge_mask=edges,
                                           profile_curve=CURVE, boundary_mode="open_interior_edges")
            direct_book.bevel_edges(direct_edges, .2, segments=4, allow_open=True,
                                    profile_curve=CURVE)
            self.assertEqual(book.inspect()["mesh"], book_source)
            self.assertEqual(self.mesh_without_name(book.evaluate()["mesh"]),
                             self.mesh_without_name(direct_book.inspect()["mesh"]))
            self.assertEqual(book_modifier.data()["data"]["boundary_mode"], "open_interior_edges")
            path = Path(folder) / "boundary.ezee"
            app.save(path)
            digest = app.inspect()["digest"]
            with Client(BINARY, project=path) as reopened:
                self.assertEqual(reopened.inspect()["schema_version"], 22)
                self.assertEqual(reopened.inspect()["digest"], digest)
                self.assertEqual(reopened.evaluate(panel, "render"), panel.evaluate("render"))
                self.assertEqual(reopened.evaluate(book), book.evaluate())
                settings = reopened.object(book)["modifiers"][0]
                self.assertEqual(settings["data"]["boundary_mode"], "open_interior_edges")

    def test_invalid_targets_masks_and_curves_are_atomic_even_with_clamping(self):
        with Client(BINARY) as app:
            panel = app.create_plane("Invalid boundary", width=2, length=2)
            cube = app.create_cube("Closed target")
            book, edges = open_book(app)
            state, log = app.inspect(), app.command_log()
            calls = [
                lambda: panel.bevel_vertices([], .2, boundary=True),
                lambda: panel.bevel_vertices([1, 1], .2, boundary=True),
                lambda: panel.bevel_vertices([9999], .2, boundary=True, clamp_overlap=True),
                lambda: cube.bevel_vertices([1], .2, boundary=True, clamp_overlap=True),
                lambda: book.bevel_vertices([1], .2, boundary=True, clamp_overlap=True),
                lambda: book.bevel_edges([], .2, allow_open=True),
                lambda: book.bevel_edges(edges * 2, .2, allow_open=True),
                lambda: panel.bevel_vertices([1], .2, segments=17, boundary=True),
                lambda: panel.bevel_vertices([1], .2, segments=2, boundary=True,
                                             clamp_overlap=True, profile_curve=[[1, 0], [.7, .7], [0, 1]]),
                lambda: panel.bevel_vertices([1], .2, segments=1, boundary=True, profile_curve=CURVE),
                lambda: panel.add_bevel(.2, boundary_mode="boundary_vertices"),
                lambda: panel.add_bevel(.2, boundary_mode="open_interior_edges", vertex_mask=[1]),
                lambda: panel.add_bevel(.2, boundary_mode="boundary_vertices", edge_mask=[{"from": 1, "to": 2}]),
                lambda: panel.add_bevel(.2, boundary_mode="boundary_vertices", vertex_mask=[1],
                                        edge_mask=[{"from": 1, "to": 2}]),
                lambda: panel.add_bevel(.2, boundary_mode="unknown", vertex_mask=[1]),
            ]
            for index, call in enumerate(calls):
                with self.subTest(case=index):
                    with self.assertRaises(EzeeError):
                        call()
                    self.assertEqual(app.inspect(), state)
                    self.assertEqual(app.command_log(), log)

    def test_async_handles_forward_boundary_edge_vertex_and_modifier_options(self):
        async def check():
            async with AsyncClient(binary=BINARY) as app:
                panel = await app.create_plane("Async corners", width=2, length=2)
                result = await panel.bevel_vertices([1, 2], .2, segments=4,
                                                    boundary=True, profile_curve=CURVE)
                self.assertWidth(result, .2)
                book = await app.create_cube("Async book")
                await app.delete_faces(book, [10, 12, 13, 14])
                edges = [entry["edge"] for entry in await book.edges() if len(entry["faces"]) == 2]
                result = await book.bevel_edges(edges, .2, segments=2, allow_open=True)
                self.assertWidth(result, .2)
                modified = await app.create_plane("Async modifier", width=2, length=2)
                modifier = await modified.add_bevel(.2, segments=2, vertex_mask=[1],
                                                    boundary_mode="boundary_vertices")
                data = await app.object(modified)
                self.assertEqual(data["modifiers"][0]["data"]["id"], int(modifier))
                self.assertEqual(data["modifiers"][0]["data"]["boundary_mode"], "boundary_vertices")
                self.assertGreater((await modified.evaluate())["stats"]["boundary_edges"], 4)
        asyncio.run(check())

    def test_generated_cli_mcp_dry_run_history_and_journal_replay(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            source, cli = root / "source.ezee", root / "cli.ezee"
            with Client(BINARY) as app:
                panel = app.create_plane("Boundary parity", width=2, length=2)
                book, edges = open_book(app)
                app.save(source)
                state = app.inspect()
                vertex_args = {"object_id": int(panel), "vertex_ids": [1, 2, 3, 4],
                               "width": .2, "segments": 4, "profile": .5,
                               "clamp_overlap": False, "profile_curve": CURVE}
                edge_args = {"object_id": int(book), "edges": edges, "width": .2,
                             "segments": 4, "profile": .5, "miter": "auto",
                             "clamp_overlap": False, "profile_curve": CURVE}
                commands = [{"command": "mesh.bevel_boundary_vertices", "args": vertex_args},
                            {"command": "mesh.bevel_edges_open", "args": edge_args}]
                dry = app.batch(commands, dry_run=True)
                self.assertEqual(app.inspect(), state)
                first = app.commands.mesh_bevel_boundary_vertices(**vertex_args)
                second = app.commands.mesh_bevel_edges_open(**edge_args)
                expected = [first, second]
                self.assertEqual(expected, [row["data"] for row in dry["results"]])
                digest = app.inspect()["digest"]
                app.undo()
                app.undo()
                app.redo()
                app.redo()
                self.assertEqual(app.inspect()["digest"], digest)
                journal = app.command_log()
                base = root / "base.ezee"
                base.write_text(json.dumps(journal["base"]), encoding="utf-8")
                with Client(BINARY, project=base) as replay:
                    replay.replay_command_log(journal)
                    self.assertEqual(replay.inspect()["digest"], digest)
                shutil.copyfile(source, cli)
            result = subprocess.run([BINARY, "run", str(cli), "-"], input=json.dumps(commands),
                                    capture_output=True, text=True, check=True, timeout=30)
            actual = json.loads(result.stdout)
            self.assertEqual(actual["digest"], digest)
            for row, wanted in zip(actual["results"], expected):
                self.assertEqual(row["data"]["change"], wanted["change"])
                self.assertWidth(row["data"], .2)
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
            result = subprocess.run([sys.executable, "-m", "ezee.mcp", "--binary", BINARY,
                                     "--project", str(source)],
                                    input="".join(json.dumps(item) + "\n" for item in requests),
                                    capture_output=True, text=True, check=True, timeout=30)
            responses = [json.loads(line)["result"] for line in result.stdout.splitlines()]
            for payload in responses[1:3]:
                self.assertFalse(payload["isError"], payload)
                self.assertEqual([row["data"] for row in payload["structuredContent"]["results"]], expected)
            self.assertEqual(responses[3]["structuredContent"]["digest"], digest)

    def test_schema17_bevel_migrates_to_closed_only(self):
        with tempfile.TemporaryDirectory() as folder, Client(BINARY) as app:
            cube = app.create_cube("Migration")
            cube.add_bevel(.2, segments=2)
            path = Path(folder) / "schema17.ezee"
            app.save(path)
            old = json.loads(path.read_text(encoding="utf-8"))
            old["schema_version"] = 17
            for obj in old["contents"]["objects"].values():
                for modifier in obj["modifiers"]:
                    modifier["data"].pop("boundary_mode", None)
            path.write_text(json.dumps(old), encoding="utf-8")
            with Client(BINARY, project=path) as reopened:
                self.assertEqual(reopened.inspect()["schema_version"], 22)
                self.assertEqual(reopened.object(cube)["modifiers"][0]["data"]["boundary_mode"], "closed_only")
                self.assertEqual(reopened.evaluate(cube)["mesh"], cube.evaluate()["mesh"])


if __name__ == "__main__":
    unittest.main()
