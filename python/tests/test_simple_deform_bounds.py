"""Bounded deformation keeps one geometry and persistence contract for agents."""
from __future__ import annotations

import asyncio
import copy
import inspect
import json
import math
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import typing
import unittest

from jsonschema import Draft7Validator, ValidationError

from ezee import AsyncClient, AsyncObjectHandle, Client, EzeeError, ModifierHandle, ObjectHandle

ROOT = Path(__file__).resolve().parents[2]
BINARY = os.environ.get("EZEE_BINARY", str(ROOT / "target/debug/ezee.exe"))


class RecordingClient(Client):
    def batch(self, commands, *, dry_run=False):
        self.last_commands = copy.deepcopy(commands)
        return super().batch(commands, dry_run=dry_run)


def positions(mesh):
    return {vertex["id"]: vertex["position"] for vertex in mesh["vertices"]}


def rotation_degrees(source, evaluated):
    """Measure signed XY rotation without reproducing deformation evaluation."""
    return math.degrees(math.atan2(source[0] * evaluated[1] - source[1] * evaluated[0],
                                   source[0] * evaluated[0] + source[1] * evaluated[1]))


class SimpleDeformBoundsTests(unittest.TestCase):
    def assertVector(self, actual, expected):
        self.assertEqual(len(actual), len(expected))
        for value, reference in zip(actual, expected):
            self.assertAlmostEqual(value, reference, places=5)

    def test_default_helpers_keep_legacy_wire_journal_and_project_representation(self):
        with tempfile.TemporaryDirectory() as folder, RecordingClient(BINARY) as app:
            meshes = []
            for explicit in (False, True):
                obj = app.create_cube("Legacy defaults")
                options = {"limits": None, "falloff": 0.0} if explicit else {}
                modifier = obj.add_simple_deform(mode="twist", **options)
                request = app.last_commands[0]["args"]
                saved = modifier.data()["data"]
                journal = app.command_log()["entries"][-1]["operation"]["commands"][0]["args"]
                for representation in (request, saved, journal):
                    self.assertNotIn("limits", representation)
                    self.assertNotIn("falloff", representation)
                meshes.append(obj.evaluate()["mesh"])
            self.assertEqual(*meshes)
            project = Path(folder) / "legacy.ezee"
            app.save(project)
            contents = json.loads(project.read_text(encoding="utf-8"))["contents"]
            for obj in contents["objects"].values():
                saved = obj["modifiers"][0]["data"]
                self.assertNotIn("limits", saved)
                self.assertNotIn("falloff", saved)

    def test_sync_async_and_generated_helpers_produce_identical_bounded_modifiers(self):
        async def asynchronous(surface, options):
            async with AsyncClient(BINARY) as app:
                obj = await app.create_cylinder("Bounded parity", radius=.25, depth=4,
                                                segments=8, height_segments=8)
                if surface == "client":
                    modifier_id = await app.add_simple_deform(obj, **options)
                elif surface == "object":
                    modifier_id = await obj.add_simple_deform(**options)
                else:
                    modifier_id = (await app.commands.modifier_add_simple_deform(
                        object_id=int(obj), **options))["modifier_id"]
                self.assertIsInstance(modifier_id, int)
                return (await obj.inspect())["modifiers"][0], (await obj.evaluate())["mesh"]

        for mode, axis in (("bend", "x"), ("twist", "y"), ("taper", "z")):
            options = {"mode": mode, "axis": axis, "angle_degrees": 60, "factor": .2,
                       "length": 3, "origin": [.1, -.2, .3], "limits": [-.5, .75],
                       "falloff": .25, "name": "Bounded parity"}
            results = []
            for surface in ("client", "object", "generated"):
                with self.subTest(mode=mode, surface=surface), Client(BINARY) as app:
                    obj = app.create_cylinder("Bounded parity", radius=.25, depth=4,
                                              segments=8, height_segments=8)
                    if surface == "client":
                        modifier = app.add_simple_deform(obj, **options)
                    elif surface == "object":
                        modifier = obj.add_simple_deform(**options)
                    else:
                        modifier = obj.modifier(app.commands.modifier_add_simple_deform(
                            object_id=int(obj), **options)["modifier_id"])
                    self.assertIsInstance(modifier, ModifierHandle)
                    results.append((modifier.data(), obj.evaluate()["mesh"]))
                with self.subTest(mode=mode, surface="async " + surface):
                    results.append(asyncio.run(asynchronous(surface, options)))
            for result in results[1:]:
                self.assertEqual(result, results[0])
            self.assertEqual(results[0][0]["data"]["limits"], options["limits"])
            self.assertEqual(results[0][0]["data"]["falloff"], .25)
        for cls in (Client, ObjectHandle, AsyncClient, AsyncObjectHandle):
            hints = typing.get_type_hints(cls.add_simple_deform)
            self.assertEqual(hints["limits"], list[float] | None)
            self.assertIs(hints["falloff"], float)
            signature = inspect.signature(cls.add_simple_deform)
            self.assertIsNone(signature.parameters["limits"].default)
            self.assertEqual(signature.parameters["falloff"].default, 0.0)

    def test_bounds_leave_lower_region_fixed_and_terminal_region_continues_without_more_deform(self):
        for mode in ("twist", "bend", "taper"):
            for falloff in (0, .25):
                with self.subTest(mode=mode, falloff=falloff), Client(BINARY) as app:
                    obj = app.create_cylinder("Bounds", radius=.25, depth=4,
                                              segments=8, height_segments=16)
                    source_mesh = obj.inspect()["mesh"]
                    source = positions(source_mesh)
                    obj.add_simple_deform(mode=mode, angle_degrees=90, factor=.4,
                                          length=2, origin=[0, 0, .5],
                                          limits=[-.5, .5], falloff=falloff)
                    evaluated_mesh = obj.evaluate()["mesh"]
                    evaluated = positions(evaluated_mesh)
                    self.assertEqual(obj.inspect()["mesh"], source_mesh)
                    self.assertEqual(evaluated_mesh["faces"], source_mesh["faces"])
                    self.assertEqual(evaluated_mesh["uv0"], source_mesh["uv0"])
                    self.assertEqual(obj.evaluate("render")["mesh"], evaluated_mesh)
                    terminal_angle = 45 if falloff == 0 else 33.75
                    terminal_scale = 1.2 if falloff == 0 else 1.15
                    upper_ids = []
                    for vertex_id, point in source.items():
                        result = evaluated[vertex_id]
                        if point[2] <= 0:
                            self.assertVector(result, point)
                        if point[2] >= 1:
                            upper_ids.append(vertex_id)
                        if mode in ("twist", "taper"):
                            self.assertEqual(result[2], point[2])
                        if mode == "twist":
                            self.assertAlmostEqual(math.hypot(*result[:2]),
                                                   math.hypot(*point[:2]), places=6)
                            if point[2] >= 1:
                                self.assertAlmostEqual(rotation_degrees(point, result),
                                                       terminal_angle, places=5)
                            elif point[2] == .5:
                                self.assertAlmostEqual(rotation_degrees(point, result),
                                                       terminal_angle / 2, places=5)
                        elif mode == "taper" and point[2] >= 1:
                            self.assertVector(result[:2], [v * terminal_scale for v in point[:2]])
                    if mode == "bend":
                        # Every distance in the upper segment survives its rigid continuation.
                        # This detects axial clamping that incorrectly collapses the tail.
                        for first, second in zip(upper_ids, upper_ids[1:] + upper_ids[:1]):
                            self.assertAlmostEqual(math.dist(evaluated[first], evaluated[second]),
                                                   math.dist(source[first], source[second]), places=5)

    def test_invalid_bounds_roll_back_batch_ids_journal_and_preserve_redo(self):
        with Client(BINARY) as app:
            obj = app.create_cube("Original")
            obj.rename("Redo survives")
            app.undo()
            before, log = app.inspect(), app.command_log()
            invalid = ({"limits": [1, -1]}, {"limits": [0, 0]}, {"limits": [0]},
                       {"limits": [0, 1, 2]}, {"falloff": .1},
                       {"limits": [-.5, .5], "falloff": -.1},
                       {"limits": [-.5, .5], "falloff": .6})
            for options in invalid:
                with self.subTest(options=options):
                    with self.assertRaises(EzeeError):
                        obj.add_simple_deform(mode="twist", **options)
                    self.assertEqual(app.inspect(), before)
                    self.assertEqual(app.command_log(), log)
            with self.assertRaises(EzeeError):
                app.batch([
                    {"command": "scene.create_cube", "args": {"name": "Rolled back"}},
                    {"command": "modifier.add_simple_deform", "args": {
                        "object_id": int(obj), "mode": "twist", "limits": [-.5, .5]}},
                    {"command": "modifier.add_simple_deform", "args": {
                        "object_id": int(obj), "limits": [1, -1]}},
                ])
            self.assertEqual(app.inspect(), before)
            self.assertEqual(app.command_log(), log)
            app.redo()
            self.assertEqual(obj.inspect()["name"], "Redo survives")
            modifier = obj.add_simple_deform(mode="twist", limits=[-.5, .5], falloff=.5)
            self.assertEqual(int(modifier), 1, "failed transactions must not consume modifier IDs")
            self.assertEqual(int(app.create_cube("Next")), 2,
                             "failed transactions must not consume object IDs")
            before, log = app.inspect(), app.command_log()
            entry = modifier.data()
            entry["data"]["falloff"] = .75
            with self.assertRaises(EzeeError):
                modifier.set(entry)
            self.assertEqual(app.inspect(), before)
            self.assertEqual(app.command_log(), log)
            self.assertEqual(int(obj.add_simple_deform(mode="twist")), 2)

    def test_animated_bounds_and_edits_survive_undo_redo_save_and_journal_replay(self):
        with tempfile.TemporaryDirectory() as folder, Client(BINARY) as app:
            obj = app.create_cylinder("Animated bounds", radius=.25, depth=4,
                                      segments=8, height_segments=8)
            source = obj.inspect()["mesh"]
            modifier = obj.add_simple_deform(mode="twist", angle_degrees=30,
                                             length=2, limits=[-.5, .5], falloff=.25)
            modifier.set_keyframe("simple_deform_angle", 0, 0)
            modifier.set_keyframe("simple_deform_angle", 24, 90)
            original_data = modifier.data()
            original_midpoint = obj.evaluate(frame=12)["mesh"]
            entry = copy.deepcopy(original_data)
            entry["data"].update(limits=[-1, 1], falloff=.5)
            modifier.set(entry)
            edited_midpoint = obj.evaluate(frame=12)["mesh"]
            self.assertNotEqual(edited_midpoint, original_midpoint)
            app.undo()
            self.assertEqual(modifier.data(), original_data)
            self.assertEqual(obj.evaluate(frame=12)["mesh"], original_midpoint)
            app.redo()
            self.assertEqual(obj.evaluate(frame=12)["mesh"], edited_midpoint)
            self.assertEqual(modifier.data()["data"]["angle_degrees"], 30)
            self.assertEqual(obj.inspect()["mesh"], source)
            expected = {frame: obj.evaluate(frame=frame)["mesh"] for frame in (0, 12, 24)}
            self.assertEqual(expected[0], source)
            self.assertNotEqual(expected[12], expected[24])
            project = Path(folder) / "bounded animation.ezee"
            app.save(project)
            digest, log = app.inspect()["digest"], app.command_log()
            base = Path(folder) / "base.ezee"
            base.write_text(json.dumps(log["base"]), encoding="utf-8")
            for path, replay in ((project, False), (base, True)):
                with self.subTest(replay=replay), Client(BINARY, project=path) as opened:
                    if replay:
                        opened.replay_command_log(log)
                    self.assertEqual(opened.inspect()["digest"], digest)
                    self.assertEqual(opened.object(obj)["modifiers"][0], modifier.data())
                    for frame, mesh in expected.items():
                        self.assertEqual(opened.evaluate(obj, frame=frame)["mesh"], mesh)

    def test_schema_cli_and_mcp_share_bounded_dry_run_and_failure_contract(self):
        with Client(BINARY) as app:
            obj = app.create_cube("MCP bounds")
            catalog = app.command_registry("modifier.add_simple_deform", include_schemas=True)["commands"][0]
            validator = Draft7Validator(catalog["input_schema"])
            args = {"object_id": int(obj), "mode": "twist", "angle_degrees": 90,
                    "length": 2, "limits": [-.5, .5], "falloff": .25}
            validator.validate(args)
            for invalid in ({"limits": [0]}, {"falloff": -.1}):
                with self.assertRaises(ValidationError):
                    validator.validate({**args, **invalid})
            command = {"command": catalog["name"], "args": args}
            before, log = app.inspect(), app.command_log()
            preview = app.batch([command], dry_run=True)
            self.assertEqual(app.inspect(), before)
            self.assertEqual(app.command_log(), log)
            added = app.commands.modifier_add_simple_deform(**args)
            self.assertEqual(preview["results"][0]["data"], added)
            expected = obj.evaluate()["mesh"]
            cli = subprocess.run([BINARY, "commands", "modifier.add_simple_deform", "--json"],
                                 check=True, capture_output=True, text=True, encoding="utf-8")
            self.assertEqual(json.loads(cli.stdout)["commands"], [catalog])
        process = subprocess.Popen([sys.executable, "-m", "ezee.mcp", "--binary", BINARY],
                                   stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, encoding="utf-8")
        try:
            request_id = 0

            def call(name, arguments=None, *, error=False):
                nonlocal request_id
                request_id += 1
                process.stdin.write(json.dumps({"jsonrpc": "2.0", "id": request_id,
                    "method": "tools/call", "params": {"name": name, "arguments": arguments or {}}}) + "\n")
                process.stdin.flush()
                response = json.loads(process.stdout.readline())["result"]
                self.assertEqual(response["isError"], error, response)
                return response if error else response["structuredContent"]

            state, log = call("ezee_inspect"), call("ezee_command_log")
            self.assertEqual(call("ezee_commands", {"name": "modifier.add_simple_deform",
                                                    "include_schemas": True})["commands"], [catalog])
            arguments = {"project_id": state["project_id"], "expected_revision": state["revision"],
                         "commands": [{"command": "scene.create_cube", "args": {
                             "name": "MCP bounds", "size": 2}}, command]}
            preview = call("ezee_execute", {**arguments, "dry_run": True})
            self.assertEqual(call("ezee_inspect"), state)
            self.assertEqual(call("ezee_command_log"), log)
            executed = call("ezee_execute", arguments)
            self.assertEqual(preview["results"], executed["results"])
            Draft7Validator(catalog["output_schema"]).validate(executed["results"][1])
            self.assertEqual(call("ezee_evaluate", {"object_id": 1})["mesh"], expected)
            state, log = call("ezee_inspect"), call("ezee_command_log")
            invalid = {"command": catalog["name"], "args": {**args, "falloff": .75}}
            call("ezee_execute", {"project_id": state["project_id"], "expected_revision": state["revision"],
                                  "commands": [invalid]}, error=True)
            self.assertEqual(call("ezee_inspect"), state)
            self.assertEqual(call("ezee_command_log"), log)
        finally:
            process.terminate()
            process.wait(timeout=5)
            process.stdin.close()
            process.stdout.close()


if __name__ == "__main__":
    unittest.main()
