"""XForm and object Freeze/Reset contracts through Python, CLI and MCP."""
from __future__ import annotations

import asyncio
import copy
import json
import math
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import typing
import unittest

from jsonschema import Draft7Validator

from ezee import AsyncClient, AsyncObjectHandle, Client, EzeeError, ModifierHandle, ObjectHandle

ROOT = Path(__file__).resolve().parents[2]
BINARY = os.environ.get("EZEE_BINARY", str(ROOT / "target/debug/ezee.exe"))


def pose(translation=(0, 0, 0), rotation=0, scale=(1, 1, 1)):
    return {"translation": list(translation), "rotation_degrees": [0, 0, rotation],
            "scale": list(scale)}


def transformed(point, transform, *, normal=False):
    x, y, z = point
    sx, sy, sz = transform["scale"]
    x, y, z = (x / sx, y / sy, z / sz) if normal else (x * sx, y * sy, z * sz)
    angle = math.radians(transform["rotation_degrees"][2])
    x, y = x * math.cos(angle) - y * math.sin(angle), x * math.sin(angle) + y * math.cos(angle)
    if normal:
        length = math.sqrt(x * x + y * y + z * z)
        return [x / length, y / length, z / length]
    return [value + offset for value, offset in zip((x, y, z), transform["translation"])]


class TransformFreezeTests(unittest.TestCase):
    def assertVector(self, actual, expected):
        for a, b in zip(actual, expected):
            self.assertAlmostEqual(a, b, places=4)

    def assertTransformedMesh(self, actual, original, transform):
        self.assertEqual(actual["faces"], original["faces"])
        self.assertEqual(actual.get("uv0"), original.get("uv0"))
        self.assertEqual([v["id"] for v in actual["vertices"]],
                         [v["id"] for v in original["vertices"]])
        for new, old in zip(actual["vertices"], original["vertices"]):
            self.assertVector(new["position"], transformed(old["position"], transform))
        for face_id, normals in original.get("corner_normals", {}).items():
            for new, old in zip(actual["corner_normals"][face_id], normals):
                self.assertVector(new, transformed(old, transform, normal=True))

    def test_helpers_have_explicit_signatures_and_route_rich_results(self):
        class Recorder:
            project_id = None

            def command(self, command_name, /, **arguments):
                self.last = {"command": command_name, "args": arguments}
                return {"object_id": int(arguments["object_id"]), "modifier_id": 7}

            def object_handle(self, object_id):
                return ObjectHandle(object_id, self)

            freeze_transforms = Client.freeze_transforms
            reset_transforms = Client.reset_transforms
            add_transform = Client.add_transform

        app = Recorder()
        obj = ObjectHandle(3, app)
        self.assertEqual(obj.freeze_transforms(bake_animation=True)["modifier_id"], 7)
        self.assertEqual(app.last, {"command": "scene.freeze_transforms", "args": {
            "object_id": 3, "bake_animation": True}})
        obj.reset_transforms()
        self.assertEqual(app.last, {"command": "scene.reset_transforms", "args": {
            "object_id": 3, "clear_animation": False}})
        modifier = obj.add_transform(pose((1, 2, 3)))
        self.assertIsInstance(modifier, ModifierHandle)
        self.assertEqual(modifier.object.id, 3)
        self.assertEqual(app.last["command"], "modifier.add_transform")
        self.assertEqual(app.last["args"]["name"], "XForm")
        for cls in (Client, ObjectHandle, AsyncClient, AsyncObjectHandle):
            for name in ("freeze_transforms", "reset_transforms", "add_transform"):
                self.assertIn("return", typing.get_type_hints(getattr(cls, name)))

    def test_freeze_preserves_source_shape_animation_and_both_evaluated_stacks(self):
        with Client(BINARY) as app:
            obj = app.create_cube("Editable frozen object")
            obj.uv_box_project()
            obj.add_weighted_normal().apply()
            obj.transform_components({"vertices": list(range(1, 9))}, pose((2.5, 0, 0)))
            obj.add_mirror(merge=False)
            obj.add_bevel(.08, segments=2)
            obj.add_weighted_normal()
            # Render-only subdivision checks preservation of two distinct stacks.
            sub = obj.add_subdivision(levels=0, render_levels=1)
            shape = obj.add_shape_key("Stretch")
            app.set_shape_key_vertices(obj, shape, [
                {"vertex_id": v["id"], "position": [v["position"][0], v["position"][1],
                                                       v["position"][2] * 1.2]}
                for v in obj.inspect()["mesh"]["vertices"]])
            app.set_shape_key_keyframe(obj, shape, 0, 0)
            app.set_shape_key_keyframe(obj, shape, 10, 1)
            placement = pose((1, -2, 3), 37, (1.3, .7, 1.1))
            obj.transform(placement)
            app.create_material({"name": "Frozen paint", "base_color": [.1, .3, .5, 1],
                                 "metallic": .3, "roughness": .4})
            obj.assign_material("Frozen paint")
            before = obj.inspect()
            evaluated = {(target, frame): obj.evaluate(target, frame)["mesh"]
                         for target in ("viewport", "render") for frame in (0, 5, 10)}
            app.set_frame(5)
            result = obj.freeze_transforms()
            self.assertFalse(result["animation_baked"])
            self.assertIsNotNone(result["modifier_id"])
            after = obj.inspect()
            self.assertEqual(after["transform"], pose())
            self.assertEqual(after["mesh"], before["mesh"])
            self.assertEqual(after["shape_keys"], before["shape_keys"])
            self.assertEqual(after["modifiers"][:-1], before["modifiers"])
            self.assertEqual(after["material"], before["material"])
            self.assertEqual(after["modifiers"][-1]["type"], "transform")
            self.assertEqual(after["modifiers"][-1]["data"]["transform"], before["transform"])
            self.assertEqual(sub.data()["data"]["render_levels"], 1)
            for (target, frame), mesh in evaluated.items():
                self.assertTransformedMesh(obj.evaluate(target, frame)["mesh"], mesh, placement)

    def test_transform_animation_requires_explicit_current_frame_bake(self):
        with Client(BINARY) as app:
            obj = app.create_cube("Animated object")
            shape = obj.add_shape_key("Animated shape")
            app.set_shape_key_vertices(obj, shape, [{"vertex_id": 7, "position": [1, 1, 1.3]}])
            app.set_shape_key_keyframe(obj, shape, 0, 0)
            app.set_shape_key_keyframe(obj, shape, 10, 1)
            app.set_transform_keyframe(obj, 0, pose((0, 0, 0), 0, (1, 1, 1)))
            app.set_transform_keyframe(obj, 10, pose((4, 2, 0), 60, (1.6, .6, 1.2)))
            app.set_frame(5)
            sampled = pose((2, 1, 0), 30, (1.3, .8, 1.1))
            before, journal = app.inspect(), app.command_log()
            before_mesh = obj.evaluate()["mesh"]
            shape_data = copy.deepcopy(obj.inspect()["shape_keys"])
            for call in (obj.freeze_transforms, obj.reset_transforms):
                with self.assertRaises(EzeeError):
                    call()
                self.assertEqual(app.inspect(), before)
                self.assertEqual(app.command_log(), journal)
            result = obj.freeze_transforms(bake_animation=True)
            self.assertTrue(result["animation_baked"])
            self.assertEqual(obj.inspect()["transform_keyframes"], [])
            self.assertEqual(obj.inspect()["shape_keys"], shape_data)
            self.assertTransformedMesh(obj.evaluate()["mesh"], before_mesh, sampled)
            self.assertNotEqual(obj.evaluate(frame=0)["mesh"]["vertices"],
                                obj.evaluate(frame=10)["mesh"]["vertices"])

    def test_reset_changes_world_placement_and_clears_only_opted_in_transform_keys(self):
        with Client(BINARY) as app:
            obj = app.create_cube("Reset")
            obj.add_transform(pose((0, 0, .5)))
            shape = obj.add_shape_key("Shape")
            obj.transform(pose((5, 2, 1), 45, (2, .5, 1)))
            app.set_transform_keyframe(obj, 0, pose((1, 0, 0)))
            app.set_transform_keyframe(obj, 10, pose((2, 0, 0)))
            before = obj.inspect()
            result = obj.reset_transforms(clear_animation=True)
            self.assertTrue(result["animation_cleared"])
            after = obj.inspect()
            self.assertEqual(after["transform"], pose())
            self.assertEqual(after["transform_keyframes"], [])
            for field in ("mesh", "shape_keys", "modifiers"):
                self.assertEqual(after[field], before[field])
            self.assertEqual(after["shape_keys"][0]["id"], shape)
            app.undo()
            self.assertEqual(obj.inspect(), before)
            app.redo()
            self.assertEqual(obj.inspect(), after)

    def test_xform_visibility_edit_apply_and_invalid_inputs_are_atomic(self):
        with Client(BINARY) as app:
            obj = app.create_cube("XForm")
            obj.uv_box_project()
            obj.add_weighted_normal().apply()
            before = obj.inspect()
            placement = pose((2, -1, .5), 51, (.5, 1.5, 1.1))
            modifier = obj.add_transform(placement, name="Editable XForm")
            self.assertIsInstance(modifier, ModifierHandle)
            evaluated = obj.evaluate()["mesh"]
            self.assertTransformedMesh(evaluated, before["mesh"], placement)
            self.assertEqual(obj.inspect()["mesh"], before["mesh"])
            entry = modifier.data()
            entry["data"]["show_viewport"] = False
            modifier.set(entry)
            self.assertEqual(obj.evaluate()["mesh"], before["mesh"])
            self.assertEqual(obj.evaluate("render")["mesh"], evaluated)
            state, journal = app.inspect(), app.command_log()
            invalid = copy.deepcopy(entry)
            invalid["data"]["transform"]["scale"][0] = 0
            for call in (lambda: modifier.set(invalid),
                         lambda: obj.add_transform(pose(scale=(-1, 1, 1))),
                         lambda: app.freeze_transforms(999),
                         lambda: app.reset_transforms(999)):
                with self.assertRaises(EzeeError):
                    call()
                self.assertEqual(app.inspect(), state)
                self.assertEqual(app.command_log(), journal)
            modifier.apply(target="render")
            self.assertEqual(obj.inspect()["mesh"], evaluated)
            self.assertEqual(obj.inspect()["modifiers"], [])
            app.undo()
            self.assertEqual(modifier.data(), entry)
            modifier.move(0)

    def test_identity_freeze_avoids_new_modifier_and_schema18_migrates_without_writes(self):
        with tempfile.TemporaryDirectory() as folder, Client(BINARY) as app:
            obj = app.create_cube("Identity")
            result = obj.freeze_transforms()
            self.assertIsNone(result["modifier_id"])
            self.assertFalse(result["animation_baked"])
            self.assertEqual(obj.inspect()["modifiers"], [])
            source = Path(folder) / "old.ezee"
            app.save(source)
            document = json.loads(source.read_text(encoding="utf-8"))
            document["schema_version"] = 18
            source.write_text(json.dumps(document), encoding="utf-8")
            original = source.read_bytes()
            with Client(BINARY, project=source) as opened:
                self.assertEqual(opened.inspect()["schema_version"], 22)
                self.assertEqual(source.read_bytes(), original)
                opened.add_transform(1, pose((1, 0, 0)))
                saved = Path(folder) / "new.ezee"
                opened.save(saved)
                self.assertEqual(json.loads(saved.read_text(encoding="utf-8"))["schema_version"], 22)

    def test_async_clients_handles_and_generated_commands(self):
        async def check():
            async with AsyncClient(binary=BINARY) as app:
                obj = await app.create_cube("Async XForm")
                self.assertIsInstance(obj, AsyncObjectHandle)
                modifier = await obj.add_transform(pose((1, 0, 0)))
                self.assertIsInstance(modifier, int)
                await app.command("scene.transform", object_id=obj, transform=pose((2, 0, 0)))
                frozen = await obj.freeze_transforms()
                self.assertIsNotNone(frozen["modifier_id"])
                reset = await obj.reset_transforms()
                self.assertFalse(reset["animation_cleared"])
                generated = await app.commands.modifier_add_transform(
                    object_id=int(obj), name="Generated async", transform=pose((0, 1, 0)))
                self.assertGreater(generated["modifier_id"], modifier)
        asyncio.run(check())

    def test_generated_cli_mcp_dry_run_history_save_and_replay(self):
        with tempfile.TemporaryDirectory() as folder, Client(BINARY) as app:
            root = Path(folder)
            first = app.create_cube("Freeze")
            second = app.create_cube("Reset")
            first.transform(pose((-2, 0, .5), 30, (1.2, .8, 1)))
            second.transform(pose((2, 0, .5), -30, (.8, 1.2, 1)))
            source = root / "source.ezee"
            app.save(source)
            state = app.inspect()
            commands = [
                {"command": "scene.freeze_transforms", "args": {"object_id": int(first)}},
                {"command": "scene.reset_transforms", "args": {"object_id": int(second)}},
                {"command": "modifier.add_transform", "args": {
                    "object_id": int(second), "name": "Offset", "transform": pose((2, 0, 0))}},
            ]
            for command in commands:
                entry = app.registry(command["command"], include_schemas=True)["entries"][0]
                Draft7Validator(entry["input_schema"]).validate(command["args"])
            dry = app.batch(commands, dry_run=True)
            self.assertEqual(app.inspect(), state)
            expected = [app.commands.scene_freeze_transforms(object_id=int(first)),
                        app.commands.scene_reset_transforms(object_id=int(second)),
                        app.commands.modifier_add_transform(**commands[2]["args"])]
            self.assertEqual(expected, [row["data"] for row in dry["results"]])
            digest = app.inspect()["digest"]
            for _ in commands:
                app.undo()
            self.assertEqual(app.inspect()["digest"], state["digest"])
            for _ in commands:
                app.redo()
            self.assertEqual(app.inspect()["digest"], digest)
            saved = root / "finished.ezee"
            app.save(saved)
            with Client(BINARY, project=saved) as reopened:
                self.assertEqual(reopened.inspect()["schema_version"], 22)
                self.assertEqual(reopened.inspect()["digest"], digest)
            journal = app.command_log()
            base = root / "base.ezee"
            base.write_text(json.dumps(journal["base"]), encoding="utf-8")
            with Client(BINARY, project=base) as replay:
                replay.replay_command_log(journal)
                self.assertEqual(replay.inspect()["digest"], digest)
            cli = root / "cli.ezee"
            shutil.copyfile(source, cli)
            completed = subprocess.run([BINARY, "run", str(cli), "-"], input=json.dumps(commands),
                                       capture_output=True, text=True, check=True, timeout=30)
            output = json.loads(completed.stdout)
            self.assertEqual(output["digest"], digest)
            self.assertEqual([row["data"] for row in output["results"]], expected)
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
            completed = subprocess.run([sys.executable, "-m", "ezee.mcp", "--binary", BINARY,
                                        "--project", str(source)],
                                       input="".join(json.dumps(request) + "\n" for request in requests),
                                       capture_output=True, text=True, check=True, timeout=30)
            responses = [json.loads(line)["result"] for line in completed.stdout.splitlines()]
            for result in responses[1:3]:
                self.assertFalse(result["isError"], result)
                self.assertEqual([row["data"] for row in result["structuredContent"]["results"]], expected)
            self.assertEqual(responses[3]["structuredContent"]["digest"], digest)


if __name__ == "__main__":
    unittest.main()
