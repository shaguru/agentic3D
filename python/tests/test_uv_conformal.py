"""Conformal curved-chart authoring through the actual Rust service."""
from __future__ import annotations
import json
import math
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
sys.path.insert(0, str(ROOT / "examples"))
from conformal_uv_model import import_cylinder
BINARY = os.environ.get("EZEE_BINARY", str(ROOT / "target/debug/ezee.exe"))


def assert_developable_isometry(test, mesh):
    positions = {vertex["id"]: vertex["position"] for vertex in mesh["vertices"]}
    scales = []
    signs = []
    for face in mesh["faces"]:
        ids, uv = face["vertices"], mesh["uv0"][str(face["id"])]
        for a, b in [(0, 1), (1, 2), (2, 3), (3, 0), (0, 2)]:
            spatial = math.dist(positions[ids[a]], positions[ids[b]])
            scales.append(math.dist(uv[a], uv[b]) / spatial)
        for a, b, c in [(0, 1, 2), (0, 2, 3)]:
            signed = ((uv[b][0]-uv[a][0])*(uv[c][1]-uv[a][1]) -
                      (uv[b][1]-uv[a][1])*(uv[c][0]-uv[a][0]))
            test.assertGreater(abs(signed), 1e-9)
            signs.append(signed > 0)
    test.assertEqual(len(set(signs)), 1, "flattened triangles must have consistent orientation")
    test.assertLess(max(scales) / min(scales), 1.01,
                    "a developable cylinder chart preserves lengths up to one uniform scale")


class ConformalUvTests(unittest.TestCase):
    def test_curved_chart_isometry_atomic_rejection_history_save_and_replay(self):
        with tempfile.TemporaryDirectory() as folder, Client(BINARY) as app:
            cylinder = import_cylinder(app)
            original = cylinder.inspect()["mesh"]
            before = app.inspect()["digest"]
            command = {"command": "mesh.uv_unwrap_conformal", "args": {"object_id": int(cylinder)}}
            dry = app.batch([command], dry_run=True)
            self.assertEqual(app.inspect()["digest"], before)
            self.assertIs(cylinder.uv_unwrap_conformal(), cylinder)
            self.assertEqual(dry["results"][0]["data"], {"ids": [int(cylinder)]})
            actual = cylinder.inspect()["mesh"]
            self.assertEqual(actual["vertices"], original["vertices"])
            self.assertEqual(actual["faces"], original["faces"])
            assert_developable_isometry(self, actual)
            after = app.inspect()["digest"]
            app.undo()
            self.assertEqual(app.inspect()["digest"], before)
            source, log = app.inspect(), app.command_log()
            face = original["faces"][0]["id"]
            for ids in ([face], [face, face], [999999]):
                with self.assertRaises(EzeeError):
                    app.uv_unwrap_conformal(cylinder, ids)
                self.assertEqual(app.inspect(), source)
                self.assertEqual(app.command_log(), log)
            app.redo()
            self.assertEqual(app.inspect()["digest"], after)
            path = Path(folder) / "curved.ezee"
            app.save(path)
            journal = app.command_log()
            base = Path(folder) / "base.ezee"
            base.write_text(json.dumps(journal["base"]), encoding="utf-8")
            for saved, replay in [(path, False), (base, True)]:
                with Client(BINARY, project=saved) as reopened:
                    if replay:
                        reopened.replay_command_log(journal)
                    self.assertEqual(reopened.inspect()["digest"], after)
                    self.assertEqual(reopened.object(int(cylinder))["mesh"], actual)

    def test_generated_cli_and_mcp_share_conformal_result(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            path = folder / "source.ezee"
            with Client(BINARY) as app:
                cylinder = import_cylinder(app)
                app.save(path)
                args = {"object_id": int(cylinder)}
                entry = app.command_registry("mesh.uv_unwrap_conformal", include_schemas=True)["commands"][0]
                Draft7Validator(entry["input_schema"]).validate(args)
                result = app.commands.mesh_uv_unwrap_conformal(**args)
                Draft7Validator(entry["output_schema"]).validate({"result": "Changed", "data": result})
                expected = cylinder.inspect()["mesh"]
            commands = folder / "commands.json"
            commands.write_text(json.dumps([{"command": "mesh.uv_unwrap_conformal", "args": args}]), encoding="utf-8")
            result = subprocess.run([BINARY, "run", str(path), str(commands), "--dry-run"],
                                    check=True, capture_output=True, text=True, timeout=30)
            self.assertEqual(json.loads(result.stdout)["results"][0]["data"], {"ids": [int(cylinder)]})
            process = subprocess.Popen([sys.executable, "-m", "ezee.mcp", "--binary", BINARY,
                                        "--project", str(path)], stdin=subprocess.PIPE,
                                       stdout=subprocess.PIPE, text=True, encoding="utf-8")
            counter = 0
            try:
                def call(name, arguments=None):
                    nonlocal counter
                    counter += 1
                    process.stdin.write(json.dumps({"jsonrpc": "2.0", "id": counter,
                        "method": "tools/call", "params": {"name": name, "arguments": arguments or {}}}) + "\n")
                    process.stdin.flush()
                    response = json.loads(process.stdout.readline())
                    self.assertNotIn("error", response)
                    result = response["result"]
                    self.assertFalse(result["isError"], result)
                    return result["structuredContent"]
                self.assertEqual(call("ezee_commands", {"name": "mesh.uv_unwrap_conformal", "include_schemas": True})["commands"], [entry])
                state = call("ezee_inspect")
                result = call("ezee_execute", {"project_id": state["project_id"],
                    "expected_revision": state["revision"], "commands": [
                        {"command": "mesh.uv_unwrap_conformal", "args": args}]})
                Draft7Validator(entry["output_schema"]).validate(result["results"][0])
                self.assertEqual(call("ezee_object", {"object_id": int(cylinder)})["mesh"], expected)
            finally:
                process.terminate()
                process.wait(timeout=5)
                process.stdin.close()
                process.stdout.close()


class AsyncConformalTests(unittest.IsolatedAsyncioTestCase):
    async def test_async_client_and_handle_retain_source_topology(self):
        async with AsyncClient(BINARY) as app:
            plane = await app.create_plane("Async conformal", width=6, length=2, segments_x=3)
            source = (await plane.inspect())["mesh"]
            self.assertIs(await plane.uv_unwrap_conformal(), plane)
            self.assertEqual(await app.uv_unwrap_conformal(plane), {"ids": [int(plane)]})
            actual = (await plane.inspect())["mesh"]
            self.assertEqual(actual["faces"], source["faces"])
            self.assertEqual(actual["vertices"], source["vertices"])
        for cls in (Client, ObjectHandle, AsyncClient, AsyncObjectHandle):
            typing.get_type_hints(cls.uv_unwrap_conformal)
