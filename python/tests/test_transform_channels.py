"""Selective Freeze/Reset contracts through SDK handles, CLI, MCP and journals."""
from __future__ import annotations

import asyncio
import copy
import json
import math
import os
from pathlib import Path
import random
import shutil
import subprocess
import sys
import tempfile
import typing
import unittest

from jsonschema import Draft7Validator

from ezee import AsyncClient, AsyncObjectHandle, Client, EzeeError, ObjectHandle

ROOT = Path(__file__).resolve().parents[2]
BINARY = os.environ.get("EZEE_BINARY", str(ROOT / "target/debug/ezee.exe"))


def pose(translation=(0, 0, 0), rotation=(0, 0, 0), scale=(1, 1, 1)):
    return {"translation": list(translation), "rotation_degrees": list(rotation),
            "scale": list(scale)}


def channels(mask):
    return {"translation": bool(mask & 1), "rotation": bool(mask & 2),
            "scale": bool(mask & 4)}


def retained(transform, selected):
    result = copy.deepcopy(transform)
    for name, identity in (("translation", [0, 0, 0]),
                           ("rotation", [0, 0, 0]), ("scale", [1, 1, 1])):
        if selected[name]:
            result["rotation_degrees" if name == "rotation" else name] = identity
    return result


def transformed(point, transform, *, normal=False):
    """Independent intrinsic XYZ calculation: Rx Ry Rz S, or R / S for normals."""
    x, y, z = [(value / scale if normal else value * scale)
               for value, scale in zip(point, transform["scale"])]
    rx, ry, rz = map(math.radians, transform["rotation_degrees"])
    x, y = x * math.cos(rz) - y * math.sin(rz), x * math.sin(rz) + y * math.cos(rz)
    x, z = x * math.cos(ry) + z * math.sin(ry), -x * math.sin(ry) + z * math.cos(ry)
    y, z = y * math.cos(rx) - z * math.sin(rx), y * math.sin(rx) + z * math.cos(rx)
    if normal:
        length = math.sqrt(x * x + y * y + z * z)
        return [x / length, y / length, z / length]
    return [value + offset for value, offset in zip((x, y, z), transform["translation"])]


class TransformChannelsTests(unittest.TestCase):
    def assertVector(self, actual, expected):
        tolerance = 5e-5 * max(1, math.sqrt(sum(value * value for value in expected)))
        self.assertLessEqual(math.dist(actual, expected), tolerance)

    def assertObjectContent(self, actual, expected):
        # Undo retains allocator high-water marks, which can change derived
        # evaluation keys while restoring all user-authored content.
        for field in ("id", "name", "mesh", "transform", "transform_keyframes",
                      "shape_keys", "modifiers", "modifier_property_tracks",
                      "material", "material_slots"):
            self.assertEqual(actual.get(field), expected.get(field), field)

    def assertWorldMesh(self, before, before_transform, after, after_transform):
        self.assertEqual(before["faces"], after["faces"])
        self.assertEqual(before.get("uv0"), after.get("uv0"))
        self.assertEqual([vertex["id"] for vertex in before["vertices"]],
                         [vertex["id"] for vertex in after["vertices"]])
        for old, new in zip(before["vertices"], after["vertices"]):
            self.assertVector(transformed(new["position"], after_transform),
                              transformed(old["position"], before_transform))
        self.assertTrue(before.get("corner_normals"))
        for face, normals in before["corner_normals"].items():
            for old, new in zip(normals, after["corner_normals"][face]):
                self.assertVector(transformed(new, after_transform, normal=True),
                                  transformed(old, before_transform, normal=True))

    def fixture(self, app, name="Selective fixture"):
        obj = app.create_cube(name)
        obj.uv_box_project()
        obj.add_weighted_normal().apply()
        xform = obj.add_transform(pose((.2, -.1, .3), (7, -11, 19), (1.1, .8, 1.2)))
        settings = xform.data()
        settings["data"]["show_viewport"] = False
        xform.set(settings)
        return obj

    def test_sync_helpers_have_explicit_signatures_and_preserve_rich_result(self):
        class Recorder:
            project_id = None

            def command(self, command_name, /, **arguments):
                self.last = {"command": command_name, "args": arguments}
                return {"object_id": int(arguments["object_id"]), "modifier_ids": [7, 8]}

            freeze_transform_channels = Client.freeze_transform_channels
            reset_transform_channels = Client.reset_transform_channels

        recorder = Recorder()
        obj = ObjectHandle(3, recorder)
        result = obj.freeze_transform_channels(translation=False, scale=False,
                                               bake_animation=True)
        self.assertEqual(result["modifier_ids"], [7, 8])
        self.assertEqual(recorder.last, {"command": "scene.freeze_transform_channels", "args": {
            "object_id": 3, "channels": channels(2), "bake_animation": True}})
        obj.reset_transform_channels(translation=False, rotation=False)
        self.assertEqual(recorder.last, {"command": "scene.reset_transform_channels", "args": {
            "object_id": 3, "channels": channels(4), "clear_animation": False}})
        for cls in (Client, ObjectHandle, AsyncClient, AsyncObjectHandle):
            for name in ("freeze_transform_channels", "reset_transform_channels"):
                hints = typing.get_type_hints(getattr(cls, name))
                self.assertIn("return", hints)
                self.assertEqual(hints["translation"], bool)
                self.assertEqual(hints["rotation"], bool)
                self.assertEqual(hints["scale"], bool)

    def test_all_seven_masks_and_seeded_positive_trs_preserve_both_world_meshes(self):
        rng = random.Random(391075)
        poses = [pose((3, -2, 1.5), (17, 31, -23), (1.8, .7, 1.2))]
        poses += [pose([rng.uniform(-5, 5) for _ in range(3)],
                       [rng.uniform(-160, 160) for _ in range(3)],
                       [rng.uniform(.35, 3) for _ in range(3)]) for _ in range(3)]
        with Client(BINARY) as app:
            obj = self.fixture(app)
            for placement in poses:
                for mask in range(1, 8):
                    with self.subTest(mask=mask, placement=placement):
                        obj.transform(placement)
                        before = obj.inspect()
                        meshes = {target: obj.evaluate(target)["mesh"]
                                  for target in ("viewport", "render")}
                        selected = channels(mask)
                        result = obj.freeze_transform_channels(**selected)
                        after = obj.inspect()
                        self.assertEqual(result["channels"], selected)
                        self.assertFalse(result["animation_baked"])
                        self.assertEqual(after["transform"], retained(before["transform"], selected))
                        self.assertEqual(after["mesh"], before["mesh"])
                        count = 2 if mask in (2, 3) else 1
                        self.assertEqual(len(result["modifier_ids"]), count)
                        self.assertEqual(after["modifiers"][:-count], before["modifiers"])
                        self.assertEqual(result["modifier_ids"],
                                         [row["data"]["id"] for row in after["modifiers"][-count:]])
                        for target, mesh in meshes.items():
                            self.assertWorldMesh(mesh, before["transform"],
                                                 obj.evaluate(target)["mesh"], after["transform"])
                        app.undo()
                        self.assertObjectContent(obj.inspect(), before)

    def test_selective_reset_retains_unselected_fields_source_and_entire_stack(self):
        with Client(BINARY) as app:
            obj = self.fixture(app)
            placement = pose((3, 2, 1), (11, -25, 47), (2, .6, 1.3))
            for mask in range(1, 8):
                obj.transform(placement)
                before = obj.inspect()
                meshes = {target: obj.evaluate(target)["mesh"] for target in ("viewport", "render")}
                result = obj.reset_transform_channels(**channels(mask))
                self.assertEqual(result["channels"], channels(mask))
                self.assertFalse(result["animation_cleared"])
                after = obj.inspect()
                self.assertEqual(after["transform"], retained(before["transform"], channels(mask)))
                for field in ("mesh", "shape_keys", "modifiers", "material", "material_slots"):
                    self.assertEqual(after[field], before[field])
                for target, mesh in meshes.items():
                    self.assertEqual(obj.evaluate(target)["mesh"], mesh)
                app.undo()
                self.assertObjectContent(obj.inspect(), before)

    def test_animation_gates_snapshot_unselected_sampled_channels_and_keep_shape_track(self):
        with Client(BINARY) as app:
            obj = self.fixture(app)
            shape = obj.add_shape_key("Preserved animated shape")
            app.set_shape_key_vertices(obj, shape, [{"vertex_id": 7, "position": [1, 1, 1.4]}])
            app.set_shape_key_keyframe(obj, shape, 0, 0)
            app.set_shape_key_keyframe(obj, shape, 10, 1)
            app.set_transform_keyframe(obj, 0, pose())
            app.set_transform_keyframe(obj, 10, pose((4, 2, 0), (0, 0, 60), (1.6, .6, 1.2)))
            app.set_frame(5)
            sampled = pose((2, 1, 0), (0, 0, 30), (1.3, .8, 1.1))
            selected = channels(2)
            state, log, before = app.inspect(), app.command_log(), obj.inspect()
            before_meshes = {target: obj.evaluate(target)["mesh"] for target in ("viewport", "render")}
            for call in (obj.freeze_transform_channels, obj.reset_transform_channels):
                with self.assertRaises(EzeeError):
                    call(**selected)
                self.assertEqual(app.inspect(), state)
                self.assertEqual(app.command_log(), log)
            frozen = obj.freeze_transform_channels(**selected, bake_animation=True)
            self.assertTrue(frozen["animation_baked"])
            self.assertEqual(len(frozen["modifier_ids"]), 2)
            after = obj.inspect()
            self.assertEqual(after["transform_keyframes"], [])
            self.assertEqual(after["shape_keys"], before["shape_keys"])
            for field, expected in retained(sampled, selected).items():
                self.assertVector(after["transform"][field], expected)
            for target, mesh in before_meshes.items():
                self.assertWorldMesh(mesh, sampled, obj.evaluate(target)["mesh"], after["transform"])
            self.assertNotEqual(obj.evaluate(frame=0)["mesh"]["vertices"],
                                obj.evaluate(frame=10)["mesh"]["vertices"])
            app.undo()
            reset = obj.reset_transform_channels(**channels(5), clear_animation=True)
            self.assertTrue(reset["animation_cleared"])
            reset_data = obj.inspect()
            self.assertEqual(reset_data["transform_keyframes"], [])
            self.assertEqual(reset_data["modifiers"], before["modifiers"])
            self.assertEqual(reset_data["shape_keys"], before["shape_keys"])
            for field, expected in retained(sampled, channels(5)).items():
                self.assertVector(reset_data["transform"][field], expected)

    def test_empty_masks_unknown_fields_and_failing_batches_are_atomic(self):
        with Client(BINARY) as app:
            obj = self.fixture(app)
            obj.transform(pose((2, 3, 4), (17, 20, 30), (2, .5, 1)))
            state, log = app.inspect(), app.command_log()
            for call in (obj.freeze_transform_channels, obj.reset_transform_channels):
                with self.assertRaises(EzeeError):
                    call(**channels(0))
                self.assertEqual(app.inspect(), state)
                self.assertEqual(app.command_log(), log)
            with self.assertRaises(EzeeError):
                app.command("scene.freeze_transform_channels", object_id=obj,
                            channels={**channels(2), "shear": True})
            self.assertEqual(app.inspect(), state)
            commands = [
                {"command": "scene.freeze_transform_channels", "args": {
                    "object_id": int(obj), "channels": channels(2)}},
                {"command": "scene.reset_transform_channels", "args": {
                    "object_id": int(obj), "channels": channels(0)}},
            ]
            with self.assertRaises(EzeeError):
                app.batch(commands)
            self.assertEqual(app.inspect(), state)
            self.assertEqual(app.command_log(), log)

    def test_async_clients_handles_and_generated_commands(self):
        async def check():
            async with AsyncClient(binary=BINARY) as app:
                obj = await app.create_cube("Async selective")
                self.assertIsInstance(obj, AsyncObjectHandle)
                await app.command("scene.transform", object_id=obj,
                                  transform=pose((1, 2, 3), (17, 31, -23), (2, .5, 1)))
                frozen = await obj.freeze_transform_channels(**channels(2))
                self.assertEqual(len(frozen["modifier_ids"]), 2)
                self.assertEqual(frozen["channels"], channels(2))
                reset = await obj.reset_transform_channels(**channels(1))
                self.assertFalse(reset["animation_cleared"])
                generated = await app.commands.scene_reset_transform_channels(
                    object_id=int(obj), channels=channels(4))
                self.assertEqual(generated["channels"], channels(4))
                await app.command("scene.transform", object_id=obj,
                                  transform=pose((2, 1, 0), (0, 0, 30), (1.5, .7, 1)))
                generated_freeze = await app.commands.scene_freeze_transform_channels(
                    object_id=int(obj), channels=channels(3))
                self.assertEqual(len(generated_freeze["modifier_ids"]), 2)
        asyncio.run(check())

    def test_generated_discovery_dry_run_history_save_cli_mcp_and_replay(self):
        with tempfile.TemporaryDirectory() as folder, Client(BINARY) as app:
            root = Path(folder)
            first = self.fixture(app, "Selective freeze")
            second = app.create_cube("Selective reset")
            first.transform(pose((-2, 0, .5), (17, 31, -23), (1.8, .7, 1.2)))
            second.transform(pose((2, 1, .5), (-20, 8, 30), (.8, 1.2, 1)))
            source = root / "source.ezee"
            app.save(source)
            state = app.inspect()
            commands = [
                {"command": "scene.freeze_transform_channels", "args": {
                    "object_id": int(first), "channels": channels(2)}},
                {"command": "scene.reset_transform_channels", "args": {
                    "object_id": int(second), "channels": channels(4)}},
            ]
            for command in commands:
                entry = app.registry(command["command"], include_schemas=True)["entries"][0]
                Draft7Validator(entry["input_schema"]).validate(command["args"])
            dry = app.batch(commands, dry_run=True)
            self.assertEqual(app.inspect(), state)
            expected = [app.commands.scene_freeze_transform_channels(**commands[0]["args"]),
                        app.commands.scene_reset_transform_channels(**commands[1]["args"])]
            self.assertEqual(expected, [row["data"] for row in dry["results"]])
            self.assertEqual(len(expected[0]["modifier_ids"]), 2)
            digest = app.inspect()["digest"]
            for _ in commands:
                app.undo()
            self.assertEqual(app.inspect()["digest"], state["digest"])
            for _ in commands:
                app.redo()
            self.assertEqual(app.inspect()["digest"], digest)
            saved = root / "selective.ezee"
            app.save(saved)
            with Client(BINARY, project=saved) as reopened:
                self.assertEqual(reopened.inspect()["digest"], digest)
            journal = app.command_log()
            base = root / "base.ezee"
            base.write_text(json.dumps(journal["base"]), encoding="utf-8")
            with Client(BINARY, project=base) as replay:
                replay.replay_command_log(journal)
                self.assertEqual(replay.inspect()["digest"], digest)
            cli = root / "cli.ezee"
            shutil.copyfile(source, cli)
            completed = subprocess.run([BINARY, "run", str(cli), "-"],
                                       input=json.dumps(commands), capture_output=True,
                                       text=True, check=True, timeout=30)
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
