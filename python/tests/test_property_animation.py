"""Property animation remains editable, deterministic, and shared across clients."""
from __future__ import annotations

import asyncio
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

from ezee import AsyncClient, AsyncObjectHandle, Client, EzeeError, ModifierHandle, ObjectHandle

ROOT = Path(__file__).resolve().parents[2]
BINARY = os.environ.get("EZEE_BINARY", str(ROOT / "target/debug/ezee.exe"))


def pose(translation=(0, 0, 0)):
    return {"translation": list(translation), "rotation_degrees": [0, 0, 0], "scale": [1, 1, 1]}


def material_target(name="Paint", property="roughness"):
    return {"type": "material", "material": name, "property": property}


def x_bounds(mesh):
    values = [vertex["position"][0] for vertex in mesh["vertices"]]
    return [min(values), max(values)]


class PropertyAnimationTests(unittest.TestCase):
    def assertVector(self, actual, expected):
        self.assertEqual(len(actual), len(expected))
        for a, b in zip(actual, expected):
            self.assertAlmostEqual(a, b, places=5)

    def test_linear_modifier_keys_sample_explicit_frames_and_preserve_editable_base(self):
        with Client(BINARY) as app:
            cube = app.create_cube("Property animation")
            cube.uv_box_project()
            xform = cube.add_transform(pose((.25, 0, 0)))
            source = copy.deepcopy(cube.inspect()["mesh"])
            result = xform.set_keyframe("transform_translation_x", 0, 0)
            self.assertEqual(result["keyframe_count"], 1)
            cube.set_modifier_keyframe(xform, "transform_translation_x", 10, 4)
            app.set_frame(3)
            digest = app.inspect()["digest"]
            for target in ("viewport", "render"):
                for frame, bounds in ((0, [-1, 1]), (5, [1, 3]), (10, [3, 5]), (20, [3, 5])):
                    self.assertVector(x_bounds(cube.evaluate(target, frame)["mesh"]), bounds)
            self.assertEqual(app.inspect()["digest"], digest, "explicit sampling is read-only")
            self.assertEqual(cube.inspect()["mesh"], source)
            self.assertVector(xform.data()["data"]["transform"]["translation"], [.25, 0, 0])
            inserted = cube.insert_modifier_keyframe(xform, "transform_translation_x", 5)
            self.assertEqual(inserted["keyframe_count"], 3)
            cube.remove_modifier_keyframe(xform, "transform_translation_x", 5)
            cube.clear_modifier_track(xform, "transform_translation_x")
            self.assertVector(x_bounds(cube.evaluate()["mesh"]), [-.75, 1.25])
            app.undo()
            self.assertVector(x_bounds(cube.evaluate(frame=5)["mesh"]), [1, 3])
            app.redo()
            self.assertVector(x_bounds(cube.evaluate()["mesh"]), [-.75, 1.25])

    def test_integer_and_boolean_tracks_require_step_interpolation(self):
        with Client(BINARY) as app:
            cube = app.create_cube("Stepped array")
            array = cube.add_array(count=2, offset=[3, 0, 0])
            array.set_keyframe("array_count", 0, 1, "step")
            array.set_keyframe("array_count", 10, 3, "step")
            self.assertEqual(cube.evaluate(frame=5)["stats"]["vertices"], 8)
            self.assertEqual(cube.evaluate(frame=10)["stats"]["vertices"], 24)
            bevel_cube = app.create_cube("Stepped clamp")
            bevel = bevel_cube.add_bevel(.1, segments=2)
            bevel.set_keyframe("bevel_clamp_overlap", 0, False, "step")
            bevel.set_keyframe("bevel_clamp_overlap", 10, True, "step")
            before, log = app.inspect(), app.command_log()
            for modifier, property, value in ((array, "array_count", 2),
                                               (bevel, "bevel_clamp_overlap", True)):
                with self.assertRaises(EzeeError):
                    modifier.set_keyframe(property, 5, value)
                self.assertEqual(app.inspect(), before)
                self.assertEqual(app.command_log(), log)

    def test_shared_material_color_and_scalar_keys_leave_source_material_editable(self):
        with Client(BINARY) as app:
            app.create_material({"name": "Paint", "base_color": [.1, .2, .3, 1],
                                 "metallic": .2, "roughness": .4})
            cube, other = app.create_cube("Left"), app.create_cube("Right")
            cube.assign_material("Paint")
            other.add_material_slot("Paint").assign_face_material([9], 0)
            cube.set_material_keyframe("Paint", "base_color", 0, [.05, .2, .6])
            app.set_material_keyframe("Paint", "base_color", 10, [.65, .1, .02])
            app.set_material_keyframe("Paint", "roughness", 0, .2)
            app.set_material_keyframe("Paint", "roughness", 10, .8)
            app.set_frame(5)
            data = app.material("Paint")
            self.assertEqual(data["object_ids"], [int(cube), int(other)])
            self.assertVector(data["material"]["base_color"], [.1, .2, .3, 1])
            self.assertAlmostEqual(data["material"]["roughness"], .4)
            self.assertVector(data["evaluated_material"]["base_color"], [.35, .15, .31, 1])
            self.assertAlmostEqual(data["evaluated_material"]["roughness"], .5)
            before = app.inspect()
            self.assertAlmostEqual(app.material("Paint", frame=10)["evaluated_material"]["roughness"], .8)
            self.assertEqual(app.inspect(), before)
            self.assertEqual(app.insert_material_keyframe("Paint", "roughness", 5)["keyframe_count"], 3)
            app.remove_material_keyframe("Paint", "roughness", 5)
            app.clear_material_track("Paint", "roughness")
            self.assertAlmostEqual(app.material("Paint")["evaluated_material"]["roughness"], .4)

    def test_bad_property_values_and_stale_targets_reject_without_history_changes(self):
        with Client(BINARY) as app:
            cube = app.create_cube("Validation")
            xform = cube.add_transform(pose())
            app.create_material({"name": "Paint", "base_color": [.1, .2, .3, 1],
                                 "metallic": .2, "roughness": .4})
            before, log = app.inspect(), app.command_log()
            bad = [
                (material_target(), -.1),
                (material_target(property="base_color"), [1, 0]),
                (material_target(property="metallic"), True),
                (material_target("Missing"), .5),
                ({**xform.property_target("transform_scale_x")}, 0),
                ({**xform.property_target("bevel_width")}, .1),
                ({**xform.property_target("transform_translation_x"), "modifier_id": 99999}, 1),
                ({**xform.property_target("transform_translation_x"), "surprise": True}, 1),
            ]
            for target, value in bad:
                with self.subTest(target=target, value=value):
                    with self.assertRaises(EzeeError):
                        app.set_property_keyframe(target, 0, value)
                    self.assertEqual(app.inspect(), before)
                    self.assertEqual(app.command_log(), log)
            with self.assertRaises(ValueError):
                app.set_property_keyframe(xform.property_target("transform_translation_x"), 0, float("nan"))
            self.assertEqual(app.inspect(), before)

    def test_save_reopen_replay_and_dry_run_preserve_property_tracks(self):
        with tempfile.TemporaryDirectory() as folder, Client(BINARY) as app:
            cube = app.create_cube("Portable animation")
            xform = cube.add_transform(pose())
            target = xform.property_target("transform_translation_x")
            app.create_material({"name": "Paint", "base_color": [.1, .2, .3, 1],
                                 "metallic": .2, "roughness": .4})
            commands = [{"command": "animation.set_property_keyframe", "args": {
                "target": target, "keyframe": {"frame": 0, "value": 0}}},
                {"command": "animation.set_property_keyframe", "args": {
                    "target": target, "keyframe": {"frame": 10, "value": 4}}}]
            before = app.inspect()
            dry = app.batch(commands, dry_run=True)
            self.assertEqual(app.inspect(), before)
            applied = app.batch(commands)
            self.assertEqual(dry["results"], applied["results"])
            app.set_material_keyframe("Paint", "emission_color", 0, [0, .2, .3])
            app.set_material_keyframe("Paint", "emission_color", 10, [.5, .1, 0])
            app.set_frame(5)
            expected_mesh = cube.evaluate()["mesh"]
            expected_material = app.material("Paint")
            path = Path(folder) / "property tracks.ezee"
            app.save(path)
            digest = app.inspect()["digest"]
            journal = app.command_log()
            base_path = Path(folder) / "base.ezee"
            base_path.write_text(json.dumps(journal["base"]), encoding="utf-8")
            for source, replay in ((path, False), (base_path, True)):
                with Client(BINARY, project=source) as opened:
                    if replay:
                        opened.replay_command_log(journal)
                    self.assertEqual(opened.inspect()["schema_version"], 22)
                    self.assertEqual(opened.inspect()["digest"], digest)
                    self.assertEqual(opened.evaluate(cube)["mesh"], expected_mesh)
                    self.assertEqual(opened.material("Paint"), expected_material)

    def test_async_helpers_edit_and_clear_the_same_evaluated_track(self):
        async def run():
            async with AsyncClient(BINARY) as app:
                cube = await app.create_cube("Async properties")
                xform = await cube.add_transform(pose())
                await cube.set_modifier_keyframe(xform, "transform_translation_x", 0, 0)
                await cube.set_modifier_keyframe(xform, "transform_translation_x", 10, 4)
                await cube.insert_modifier_keyframe(xform, "transform_translation_x", 5)
                self.assertVector(x_bounds((await cube.evaluate(frame=5))["mesh"]), [1, 3])
                await cube.remove_modifier_keyframe(xform, "transform_translation_x", 5)
                await cube.clear_modifier_track(xform, "transform_translation_x")
                self.assertVector(x_bounds((await cube.evaluate(frame=5))["mesh"]), [-1, 1])
        asyncio.run(run())
        for cls, names in ((Client, ("set_property_keyframe", "insert_property_keyframe",
                                     "remove_property_keyframe", "clear_property_track")),
                           (AsyncClient, ("set_property_keyframe", "insert_property_keyframe",
                                          "remove_property_keyframe", "clear_property_track")),
                           (ObjectHandle, ("set_modifier_keyframe",)),
                           (AsyncObjectHandle, ("set_modifier_keyframe",)),
                           (ModifierHandle, ("set_keyframe",))):
            for name in names:
                typing.get_type_hints(getattr(cls, name))

    def test_mcp_discovers_property_contracts_and_evaluates_the_same_commands(self):
        process = subprocess.Popen([sys.executable, "-m", "ezee.mcp", "--binary", BINARY],
                                   stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                   text=True, encoding="utf-8")
        try:
            counter = 0

            def call(name, arguments=None):
                nonlocal counter
                counter += 1
                process.stdin.write(json.dumps({"jsonrpc": "2.0", "id": counter,
                    "method": "tools/call", "params": {"name": name, "arguments": arguments or {}}}) + "\n")
                process.stdin.flush()
                response = json.loads(process.stdout.readline())["result"]
                self.assertFalse(response["isError"], response)
                return response["structuredContent"]

            state = call("ezee_inspect")
            registry = call("ezee_commands", {"name": "animation.set_property_keyframe", "include_schemas": True})
            entry = registry["commands"][0]
            args = {"target": material_target(), "keyframe": {"frame": 0, "value": .2}}
            Draft7Validator(entry["input_schema"]).validate(args)
            execution = call("ezee_execute", {"project_id": state["project_id"],
                "expected_revision": state["revision"], "commands": [
                    {"command": "material.create", "args": {"material": {"name": "Paint",
                        "base_color": [.1, .2, .3, 1], "metallic": .2, "roughness": .4}}},
                    {"command": "animation.set_property_keyframe", "args": args},
                    {"command": "animation.set_property_keyframe", "args": {
                        "target": material_target(), "keyframe": {"frame": 10, "value": .8}}},
                    {"command": "animation.set_frame", "args": {"frame": 5}}]})
            result = execution["results"][1]
            Draft7Validator(entry["output_schema"]).validate(result)
            self.assertEqual(result["data"]["keyframe_count"], 1)
            self.assertAlmostEqual(call("ezee_material", {"name": "Paint"})["evaluated_material"]["roughness"], .5)
        finally:
            process.terminate()
            process.wait(timeout=5)
            process.stdin.close()
            process.stdout.close()


if __name__ == "__main__":
    unittest.main()
