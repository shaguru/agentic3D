"""Intact UV-island packing through real sync/async, CLI, and MCP sessions."""
from __future__ import annotations

import copy
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import typing
import unittest

from jsonschema import Draft7Validator
from ezee import AsyncClient, AsyncObjectHandle, Client, EzeeError, ObjectHandle


ROOT = Path(__file__).resolve().parents[2]
BINARY = os.environ.get("EZEE_BINARY", str(ROOT / "target/debug/ezee.exe"))


def mapped_strip(app):
    strip = app.create_plane("Two UV islands", width=6, length=2, segments_x=3)
    mesh = strip.inspect()["mesh"]
    faces = [face["id"] for face in mesh["faces"]]
    last = faces[-1]
    # The first two quads retain their common UV edge. Separate only the third.
    app.uv_set(strip, [{"face_id": last, "corners": [
        [uv[0] + 3, uv[1] + 2] for uv in mesh["uv0"][str(last)]]}])
    return strip, faces


class UvIslandPackingTests(unittest.TestCase):
    def assertAffineIsland(self, before, after, face_ids):
        source = [uv for face in face_ids for uv in before[str(face)]]
        result = [uv for face in face_ids for uv in after[str(face)]]
        anchor, moved = source[0], result[0]
        scale = next((q[axis] - moved[axis]) / (p[axis] - anchor[axis])
                     for p, q in zip(source, result) for axis in (0, 1)
                     if abs(p[axis] - anchor[axis]) > 1e-5)
        self.assertGreater(scale, 0)
        for p, q in zip(source, result):
            for axis in (0, 1):
                self.assertAlmostEqual(q[axis], moved[axis] + (p[axis] - anchor[axis]) * scale, places=5)
                self.assertGreaterEqual(q[axis], 0)
                self.assertLessEqual(q[axis], 1)

    def test_intact_islands_history_atomic_rejection_save_and_replay(self):
        with tempfile.TemporaryDirectory() as folder, Client(BINARY) as app:
            strip, faces = mapped_strip(app)
            source = copy.deepcopy(strip.inspect()["mesh"])
            before = app.inspect()["digest"]
            command = {"command": "mesh.uv_pack_islands", "args": {
                "object_id": int(strip), "padding": 0.1}}
            prediction = app.batch([command], dry_run=True)
            self.assertEqual(app.inspect()["digest"], before)
            self.assertIs(strip.uv_pack_islands(padding=0.1), strip)
            packed = strip.inspect()["mesh"]
            self.assertEqual({k: v for k, v in packed.items() if k != "uv0"},
                             {k: v for k, v in source.items() if k != "uv0"})
            self.assertAffineIsland(source["uv0"], packed["uv0"], faces[:2])
            self.assertAffineIsland(source["uv0"], packed["uv0"], faces[2:])
            self.assertEqual(prediction["results"][0]["data"], {"ids": [int(strip)]})
            after = app.inspect()["digest"]
            app.undo()
            self.assertEqual(app.inspect()["digest"], before)
            untouched, journal = app.inspect(), app.command_log()
            for scope, padding in ((faces[:1], 0.04), (faces[:1] * 2, 0.04),
                                   ([99999], 0.04), ([], -0.1), ([], 0.5)):
                with self.assertRaises(EzeeError):
                    app.uv_pack_islands(strip, scope, padding=padding)
                self.assertEqual(app.inspect(), untouched)
                self.assertEqual(app.command_log(), journal)
            app.redo()
            self.assertEqual(app.inspect()["digest"], after)
            path = Path(folder) / "islands.ezee"
            app.save(path)
            log = app.command_log()
            base = Path(folder) / "base.ezee"
            base.write_text(json.dumps(log["base"]), encoding="utf-8")
            for saved, replay in ((path, False), (base, True)):
                with Client(BINARY, project=saved) as reopened:
                    if replay:
                        reopened.replay_command_log(log)
                    self.assertEqual(reopened.inspect()["digest"], after)
                    self.assertEqual(reopened.object(int(strip))["mesh"], packed)

    def test_generated_cli_and_mcp_pack_complete_islands_with_default_scope(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            path = folder / "source.ezee"
            with Client(BINARY) as app:
                strip, faces = mapped_strip(app)
                app.save(path)
                entry = app.command_registry("mesh.uv_pack_islands", include_schemas=True)["commands"][0]
                args = {"object_id": int(strip)}
                Draft7Validator(entry["input_schema"]).validate(args)
                self.assertEqual(app.commands.mesh_uv_pack_islands(**args), {"ids": [int(strip)]})
                expected = strip.inspect()["mesh"]
            commands = folder / "commands.json"
            commands.write_text(json.dumps([{"command": "mesh.uv_pack_islands", "args": args}]), encoding="utf-8")
            result = subprocess.run([BINARY, "run", str(path), str(commands), "--dry-run"],
                                    check=True, capture_output=True, text=True, timeout=30)
            self.assertEqual(json.loads(result.stdout)["results"][0]["data"], {"ids": [int(strip)]})
            process = subprocess.Popen([sys.executable, "-m", "ezee.mcp", "--binary", BINARY,
                                        "--project", str(path)], stdin=subprocess.PIPE,
                                       stdout=subprocess.PIPE, text=True, encoding="utf-8")
            request_id = 0
            try:
                def call(name, arguments=None):
                    nonlocal request_id
                    request_id += 1
                    process.stdin.write(json.dumps({"jsonrpc": "2.0", "id": request_id,
                        "method": "tools/call", "params": {"name": name, "arguments": arguments or {}}}) + "\n")
                    process.stdin.flush()
                    response = json.loads(process.stdout.readline())
                    self.assertNotIn("error", response)
                    result = response["result"]
                    self.assertFalse(result["isError"], result)
                    return result["structuredContent"]
                self.assertEqual(call("ezee_commands", {"name": "mesh.uv_pack_islands", "include_schemas": True})["commands"], [entry])
                state = call("ezee_inspect")
                result = call("ezee_execute", {"project_id": state["project_id"],
                    "expected_revision": state["revision"], "commands": [
                        {"command": "mesh.uv_pack_islands", "args": args}]})
                Draft7Validator(entry["output_schema"]).validate(result["results"][0])
                self.assertEqual(call("ezee_object", {"object_id": int(strip)})["mesh"], expected)
            finally:
                process.terminate()
                process.wait(timeout=5)
                process.stdin.close()
                process.stdout.close()

    def test_explicit_island_scope_keeps_other_islands_unchanged(self):
        with Client(BINARY) as app:
            strip, faces = mapped_strip(app)
            source = copy.deepcopy(strip.inspect()["mesh"]["uv0"])
            app.uv_pack_islands(strip, list(reversed(faces[:2])), padding=0.08)
            actual = strip.inspect()["mesh"]["uv0"]
            self.assertEqual(actual[str(faces[-1])], source[str(faces[-1])])
            self.assertAffineIsland(source, actual, faces[:2])


class AsyncUvIslandPackingTests(unittest.IsolatedAsyncioTestCase):
    async def test_async_client_and_handle_share_the_command_and_types(self):
        async with AsyncClient(BINARY) as app:
            plane = await app.create_plane("Async intact chart", width=6, length=2, segments_x=2)
            before = (await plane.inspect())["mesh"]
            self.assertIs(await plane.uv_pack_islands(padding=0.12), plane)
            after = (await plane.inspect())["mesh"]
            self.assertEqual(after["vertices"], before["vertices"])
            self.assertEqual(after["faces"], before["faces"])
            self.assertEqual(await app.uv_pack_islands(plane), {"ids": [int(plane)]})
        for cls in (Client, ObjectHandle, AsyncClient, AsyncObjectHandle):
            typing.get_type_hints(cls.uv_pack_islands)
