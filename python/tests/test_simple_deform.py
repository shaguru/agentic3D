"""Simple Deform is non-destructive, keyable, and identical across agent surfaces."""
from __future__ import annotations

import asyncio
import copy
import json
import math
import os
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile
import typing
import unittest

from jsonschema import Draft7Validator

from ezee import AsyncClient, AsyncObjectHandle, Client, EzeeError, ModifierHandle, ObjectHandle

ROOT = Path(__file__).resolve().parents[2]
BINARY = os.environ.get("EZEE_BINARY", str(ROOT / "target/debug/ezee.exe"))


def reference(position, mode, axis, angle, factor, length, origin):
    """Analytic object-local contract, independent of Rust mesh extraction."""
    order = {"x": (1, 2, 0), "y": (2, 0, 1), "z": (0, 1, 2)}[axis]
    centered = [a - b for a, b in zip(position, origin)]
    u, v, w = [centered[index] for index in order]
    if mode == "bend":
        k = math.radians(angle) / length
        if k:
            theta = k * w
            u, w = u * math.cos(theta) + (1 - math.cos(theta)) / k, (1 / k - u) * math.sin(theta)
    elif mode == "twist":
        theta = math.radians(angle) * w / length
        u, v = u * math.cos(theta) - v * math.sin(theta), u * math.sin(theta) + v * math.cos(theta)
    else:
        scale = 1 + factor * w / length
        u, v = u * scale, v * scale
    result = list(origin)
    for index, value in zip(order, (u, v, w)):
        result[index] += value
    return result


def modifier_args(object_id, **options):
    return {"object_id": int(object_id), "name": "Deform", "mode": "twist", "axis": "z",
            "angle_degrees": 50, "factor": .3, "length": 4, "origin": [0, 0, 0], **options}


class SimpleDeformTests(unittest.TestCase):
    def assertVector(self, actual, expected):
        self.assertEqual(len(actual), len(expected))
        for a, b in zip(actual, expected):
            self.assertAlmostEqual(a, b, places=5)

    def test_all_modes_and_axes_match_object_local_reference_without_editing_source(self):
        with Client(BINARY) as app:
            for mode in ("bend", "twist", "taper"):
                for axis in ("x", "y", "z"):
                    with self.subTest(mode=mode, axis=axis):
                        cube = app.create_cube(f"{mode} {axis}")
                        cube.uv_box_project()
                        source = copy.deepcopy(cube.inspect()["mesh"])
                        origin = [.2, -.3, .1]
                        modifier = cube.add_simple_deform(mode=mode, axis=axis, angle_degrees=40,
                                                           factor=.3, length=3.5, origin=origin)
                        self.assertIsInstance(modifier, ModifierHandle)
                        self.assertEqual(modifier.data()["type"], "simple_deform")
                        actual = {v["id"]: v["position"] for v in cube.evaluate()["mesh"]["vertices"]}
                        for vertex in source["vertices"]:
                            self.assertVector(actual[vertex["id"]], reference(
                                vertex["position"], mode, axis, 40, .3, 3.5, origin))
                        self.assertEqual(cube.inspect()["mesh"], source)
                        self.assertEqual(cube.evaluate("viewport")["mesh"], cube.evaluate("render")["mesh"])
                        hidden = modifier.data()
                        hidden["data"]["show_viewport"] = False
                        modifier.set(hidden)
                        self.assertEqual(cube.evaluate()["mesh"]["vertices"], source["vertices"])
                        self.assertEqual(cube.evaluate("render")["mesh"]["vertices"],
                                         [{"id": vertex["id"], "position": actual[vertex["id"]]}
                                          for vertex in source["vertices"]])

    def test_zero_amount_is_identity_and_nonuniform_object_transform_does_not_change_local_deform(self):
        with Client(BINARY) as app:
            for mode in ("bend", "twist", "taper"):
                cube = app.create_cube(mode)
                source = cube.inspect()["mesh"]
                deform = cube.add_simple_deform(mode=mode, angle_degrees=0, factor=0)
                self.assertEqual(cube.evaluate()["mesh"], source)
                entry = deform.data()
                entry["data"].update(angle_degrees=45, factor=.4)
                deform.set(entry)
                before = cube.evaluate()["mesh"]
                cube.transform({"translation": [3, -2, 4], "rotation_degrees": [15, 20, 35],
                                "scale": [2, .5, 1.2]})
                self.assertEqual(cube.evaluate()["mesh"], before)

    def test_angle_and_factor_keys_preserve_base_and_replay_after_save(self):
        with tempfile.TemporaryDirectory() as folder, Client(BINARY) as app:
            twist = app.create_cylinder("Animated twist", segments=8, height_segments=4)
            deform = twist.add_simple_deform(mode="twist", angle_degrees=30, length=2)
            app.set_modifier_keyframe(twist, deform, "simple_deform_angle", 0, 0)
            app.set_modifier_keyframe(twist, deform, "simple_deform_angle", 12, 90)
            taper = app.create_cube("Animated taper")
            taper_modifier = taper.add_simple_deform(mode="taper", factor=.2, length=2)
            taper_modifier.set_keyframe("simple_deform_factor", 0, 0)
            taper_modifier.set_keyframe("simple_deform_factor", 12, .6)
            app.set_frame(6)
            self.assertAlmostEqual(deform.data()["data"]["angle_degrees"], 30)
            self.assertAlmostEqual(taper_modifier.data()["data"]["factor"], .2)
            source = twist.inspect()["mesh"]
            for frame, angle in ((0, 0), (6, 45), (12, 90)):
                points = {vertex["id"]: vertex["position"] for vertex in twist.evaluate(frame=frame)["mesh"]["vertices"]}
                for vertex in source["vertices"]:
                    self.assertVector(points[vertex["id"]], reference(vertex["position"], "twist", "z", angle, 0, 2, [0, 0, 0]))
            before = twist.evaluate(frame=6)
            self.assertEqual(app.insert_modifier_keyframe(twist, deform, "simple_deform_angle", 6)["keyframe_count"], 3)
            app.remove_modifier_keyframe(twist, deform, "simple_deform_angle", 6)
            app.clear_modifier_track(twist, deform, "simple_deform_angle")
            app.undo()
            self.assertEqual(twist.evaluate(frame=6), before)
            path = Path(folder) / "simple deform.ezee"
            app.save(path)
            digest = app.inspect()["digest"]
            log = app.command_log()
            base = Path(folder) / "base.ezee"
            base.write_text(json.dumps(log["base"]), encoding="utf-8")
            for filename, replay in ((path, False), (base, True)):
                with Client(BINARY, project=filename) as opened:
                    if replay:
                        opened.replay_command_log(log)
                    self.assertEqual(opened.inspect()["schema_version"], 22)
                    self.assertEqual(opened.inspect()["digest"], digest)
                    self.assertEqual(opened.evaluate(twist), twist.evaluate())
                    self.assertEqual(opened.evaluate(taper), taper.evaluate())

    def test_invalid_parameters_folds_and_stale_targets_reject_atomically(self):
        with Client(BINARY) as app:
            cube = app.create_cube("Validation")
            before, log = app.inspect(), app.command_log()
            invalid = [{"length": 0}, {"length": -1}, {"angle_degrees": 3601},
                       {"factor": 1001}, {"origin": [0, 0]}, {"mode": "noise"}, {"axis": "w"},
                       {"mode": "taper", "factor": -2, "length": 2},
                       {"mode": "bend", "angle_degrees": 180, "length": 2}]
            for options in invalid:
                with self.subTest(options=options):
                    with self.assertRaises(EzeeError):
                        app.command("modifier.add_simple_deform", **modifier_args(cube, **options))
                    self.assertEqual(app.inspect(), before)
                    self.assertEqual(app.command_log(), log)
            for options in ({"mode": "noise"}, {"axis": "w"}, {"angle_degrees": float("nan")}):
                with self.assertRaises(ValueError):
                    cube.add_simple_deform(**options)
                self.assertEqual(app.inspect(), before)
            modifier = cube.add_simple_deform(mode="twist", angle_degrees=0)
            before, log = app.inspect(), app.command_log()
            with self.assertRaises(EzeeError):
                app.set_modifier_keyframe(cube, modifier, "simple_deform_angle", 0, 3601)
            self.assertEqual(app.inspect(), before)
            self.assertEqual(app.command_log(), log)

    def test_generated_cli_mcp_dry_run_and_native_schema_share_one_contract(self):
        with Client(BINARY) as app:
            cube = app.create_cube("Schema")
            catalog = app.command_registry("modifier.add_simple_deform", include_schemas=True)["commands"][0]
            args = modifier_args(cube)
            Draft7Validator(catalog["input_schema"]).validate(args)
            command = {"command": catalog["name"], "args": args}
            before = app.inspect()
            preview = app.batch([command], dry_run=True)
            self.assertEqual(app.inspect(), before)
            modifier = app.commands.modifier_add_simple_deform(**args)
            self.assertEqual(preview["results"][0]["data"], modifier)
            app.undo()
            self.assertEqual(app.inspect()["digest"], before["digest"])
            app.redo()
            expected = app.evaluate(cube)["mesh"]
            cli = subprocess.run([BINARY, "commands", "modifier.add_simple_deform", "--json"],
                                 check=True, capture_output=True, text=True, encoding="utf-8")
            self.assertEqual(json.loads(cli.stdout)["commands"], [catalog])
        process = subprocess.Popen([sys.executable, "-m", "ezee.mcp", "--binary", BINARY],
                                   stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, encoding="utf-8")
        try:
            request_id = 0

            def call(name, arguments=None):
                nonlocal request_id
                request_id += 1
                process.stdin.write(json.dumps({"jsonrpc": "2.0", "id": request_id,
                    "method": "tools/call", "params": {"name": name, "arguments": arguments or {}}}) + "\n")
                process.stdin.flush()
                response = json.loads(process.stdout.readline())["result"]
                self.assertFalse(response["isError"], response)
                return response["structuredContent"]

            state = call("ezee_inspect")
            self.assertEqual(call("ezee_commands", {"name": "modifier.add_simple_deform", "include_schemas": True})["commands"], [catalog])
            executed = call("ezee_execute", {"project_id": state["project_id"], "expected_revision": state["revision"],
                "commands": [{"command": "scene.create_cube", "args": {"name": "Schema", "size": 2}}, command]})
            Draft7Validator(catalog["output_schema"]).validate(executed["results"][1])
            self.assertEqual(call("ezee_evaluate", {"object_id": 1})["mesh"], expected)
        finally:
            process.terminate()
            process.wait(timeout=5)
            process.stdin.close()
            process.stdout.close()

    def test_async_helpers_add_and_key_simple_deform(self):
        async def run():
            async with AsyncClient(BINARY) as app:
                cube = await app.create_cube("Async taper")
                deform = await cube.add_simple_deform(mode="taper", factor=.1)
                await app.set_modifier_keyframe(cube, deform, "simple_deform_factor", 0, 0)
                await cube.set_modifier_keyframe(deform, "simple_deform_factor", 10, .4)
                points = {v["id"]: v["position"] for v in (await cube.evaluate(frame=5))["mesh"]["vertices"]}
                for vertex in (await cube.inspect())["mesh"]["vertices"]:
                    self.assertVector(points[vertex["id"]], reference(vertex["position"], "taper", "z", 0, .2, 2, [0, 0, 0]))
        asyncio.run(run())
        for cls in (Client, ObjectHandle, AsyncClient, AsyncObjectHandle):
            typing.get_type_hints(cls.add_simple_deform)

    def test_example_saves_replays_and_renders_distinct_endpoints(self):
        run_example = runpy.run_path(str(ROOT / "examples/simple_deform_model.py"))["run_example"]
        with tempfile.TemporaryDirectory() as folder:
            summary = run_example(BINARY, Path(folder) / "deform.ezee",
                                  width=64, height=48, samples=1)
            self.assertEqual([entry["mode"] for entry in summary["modifiers"]], ["bend", "twist", "taper"])
            self.assertNotEqual(*summary["render_sha256"])
            for name in ("project", "source", "base", "command_log"):
                self.assertTrue(Path(summary[name]).is_file())
            for filename in summary["renders"]:
                self.assertTrue(Path(filename).read_bytes().startswith(b"\x89PNG\r\n\x1a\n"))


if __name__ == "__main__":
    unittest.main()
