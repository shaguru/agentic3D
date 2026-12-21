"""Detach and Attach through SDK handles, generated methods, CLI, MCP and replay."""
from __future__ import annotations

import asyncio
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

from ezee import AsyncClient, AsyncObjectHandle, Client, EzeeError, ObjectHandle

ROOT = Path(__file__).resolve().parents[2]
BINARY = os.environ.get("EZEE_BINARY", str(ROOT / "target/debug/ezee.exe"))


def pose(translation=(0, 0, 0), rotation=0, scale=(1, 1, 1)):
    return {"translation": list(translation), "rotation_degrees": [0, 0, rotation],
            "scale": list(scale)}


def world_point(point, transform, *, normal=False):
    sx, sy, sz = transform["scale"]
    x, y, z = point
    x, y, z = (x / sx, y / sy, z / sz) if normal else (x * sx, y * sy, z * sz)
    angle = math.radians(transform["rotation_degrees"][2])
    x, y = x * math.cos(angle) - y * math.sin(angle), x * math.sin(angle) + y * math.cos(angle)
    if normal:
        length = math.sqrt(x * x + y * y + z * z)
        return [x / length, y / length, z / length]
    return [value + offset for value, offset in zip((x, y, z), transform["translation"])]


def resolved_material(obj, face):
    slot = face.get("material_slot")
    return obj["material_slots"][slot] if slot is not None else obj["material"]


class ObjectCombineTests(unittest.TestCase):
    def assertVector(self, actual, expected):
        for a, b in zip(actual, expected):
            self.assertAlmostEqual(a, b, places=5)

    def test_helpers_have_explicit_signatures_and_exact_wire_routing(self):
        class Recorder:
            def command(self, command_name, /, **arguments):
                return {"command": command_name, "args": arguments}

            detach_faces = Client.detach_faces
            attach_objects = Client.attach_objects

        client = Recorder()
        obj = ObjectHandle(1, client)
        self.assertEqual(obj.detach_faces([10], name="Copied cap", copy=True), {
            "command": "mesh.detach_faces", "args": {
                "object_id": 1, "face_ids": [10], "name": "Copied cap", "copy": True}})
        self.assertEqual(obj.attach_objects([2, 3]), {
            "command": "scene.attach_objects", "args": {
                "target_object_id": 1, "object_ids": [2, 3],
                "bake_evaluated": False, "evaluation_target": "viewport"}})
        self.assertEqual(Client.attach_objects(client, 1, [2], bake_evaluated=True,
                                               evaluation_target="render")["args"], {
            "target_object_id": 1, "object_ids": [2], "bake_evaluated": True,
            "evaluation_target": "render"})
        for cls in (Client, ObjectHandle, AsyncClient, AsyncObjectHandle):
            for name in ("detach_faces", "attach_objects"):
                self.assertIn("return", typing.get_type_hints(getattr(cls, name)))

    def test_detach_copy_preserves_scoped_ids_attributes_and_full_object_move(self):
        with Client(BINARY) as app:
            source = app.create_cube("Source")
            source.transform(pose((2, -1, 3), 35, (1.2, .7, 1.5)))
            source.uv_box_project()
            source.add_weighted_normal().apply()
            app.create_material({"name": "Blue", "base_color": [.1, .3, .6, 1],
                                 "metallic": .2, "roughness": .4})
            source.assign_material("Blue")
            before = source.inspect()
            result = source.detach_faces([10], name="Copied cap", copy=True)
            detached = app.object_handle(result["object_id"])
            self.assertTrue(result["copied"])
            self.assertFalse(result["source_removed"])
            self.assertIsNone(result["source_change"])
            self.assertEqual(source.inspect(), before)
            self.assertEqual(result["face_ids"], [10])
            cap = detached.inspect()
            self.assertEqual(cap["transform"], before["transform"])
            self.assertEqual(cap["material"], before["material"])
            old_face = next(face for face in before["mesh"]["faces"] if face["id"] == 10)
            self.assertEqual(cap["mesh"]["faces"], [old_face])
            self.assertEqual(cap["mesh"]["uv0"]["10"], before["mesh"]["uv0"]["10"])
            self.assertEqual(cap["mesh"]["corner_normals"]["10"],
                             before["mesh"]["corner_normals"]["10"])
            self.assertEqual(sorted(result["vertex_ids"]), sorted(old_face["vertices"]))

            moved = source.detach_faces([10], name="Moved cap")
            self.assertFalse(moved["copied"])
            self.assertFalse(moved["source_removed"])
            self.assertEqual(len(source.inspect()["mesh"]["faces"]), 5)
            self.assertEqual(moved["source_change"]["removed_faces"], [10])
            all_faces = [face["id"] for face in source.inspect()["mesh"]["faces"]]
            whole = source.detach_faces(all_faces, name="Whole remainder")
            self.assertTrue(whole["source_removed"])
            with self.assertRaises(EzeeError):
                source.inspect()
            self.assertEqual(len(app.object(whole["object_id"])["mesh"]["faces"]), 5)

    def test_attach_maps_world_vertices_uv_normals_and_resolved_materials(self):
        with Client(BINARY) as app:
            target = app.create_cube("Target")
            source = app.create_cube("Source")
            plain = app.create_cube("Default material")
            target.transform(pose((1, -1, .5), -30, (1.2, .7, 1)))
            source.transform(pose((-2, 1, 2), 90, (.7, 1.3, .9)))
            plain.transform(pose((0, 3, 0)))
            for obj in (target, source, plain):
                obj.uv_box_project()
                obj.add_weighted_normal().apply()
            for name, color in (("Red", [.6, .1, .05, 1]), ("Blue", [.1, .3, .6, 1])):
                app.create_material({"name": name, "base_color": color,
                                     "metallic": .1, "roughness": .4})
            target.assign_material("Red")
            source.assign_material("Blue")
            source.add_material_slot("Red").assign_face_material([10], 0)
            originals = {int(obj): obj.inspect() for obj in (source, plain)}
            target_before = target.inspect()
            result = target.attach_objects([plain, source])
            self.assertFalse(result["baked"])
            self.assertEqual(result["removed_object_ids"], [int(source), int(plain)])
            self.assertEqual([row["source_object_id"] for row in result["remaps"]],
                             [int(source), int(plain)])
            combined = target.inspect()
            mesh = combined["mesh"]
            self.assertEqual(len(mesh["vertices"]), 24)
            self.assertEqual(len(mesh["faces"]), 18)
            self.assertEqual(combined["transform"], target_before["transform"])
            vertices = {vertex["id"]: vertex for vertex in mesh["vertices"]}
            faces = {face["id"]: face for face in mesh["faces"]}
            for mapping in result["remaps"]:
                old = originals[mapping["source_object_id"]]
                old_vertices = {vertex["id"]: vertex for vertex in old["mesh"]["vertices"]}
                old_faces = {face["id"]: face for face in old["mesh"]["faces"]}
                for vertex in mapping["vertices"]:
                    expected = world_point(old_vertices[vertex["source_id"]]["position"], old["transform"])
                    actual = world_point(vertices[vertex["target_id"]]["position"], combined["transform"])
                    self.assertVector(actual, expected)
                for face in mapping["faces"]:
                    source_id, target_id = face["source_id"], face["target_id"]
                    self.assertEqual(mesh["uv0"][str(target_id)], old["mesh"]["uv0"][str(source_id)])
                    expected_material = resolved_material(old, old_faces[source_id])
                    actual_material = resolved_material(combined, faces[target_id])
                    if expected_material is None:
                        material = app.material(actual_material)["material"]
                        self.assertVector(material["base_color"], [.28, .4, .47, 1])
                    else:
                        self.assertEqual(actual_material, expected_material)
                    for expected, actual in zip(old["mesh"]["corner_normals"][str(source_id)],
                                                mesh["corner_normals"][str(target_id)]):
                        self.assertVector(world_point(actual, combined["transform"], normal=True),
                                          world_point(expected, old["transform"], normal=True))

    def test_detach_vertex_touching_regions_exposes_splits_and_copies_shape_positions(self):
        with Client(BINARY) as app:
            source = app.create_plane("Touching regions", segments_x=2, segments_y=2)
            shape = app.add_shape_key(source, "Planar center shift")
            app.set_shape_key_vertices(source, shape, [{"vertex_id": 5, "position": [.2, 0, 0]}])
            app.set_shape_key_keyframe(source, shape, 0, 0)
            app.set_shape_key_keyframe(source, shape, 10, 1)
            result = source.detach_faces([13, 10], name="Diagonal regions")
            self.assertEqual(result["face_ids"], [10, 13])
            for obj, field in ((source, "source_vertex_splits"),
                               (app.object_handle(result["object_id"]), "detached_vertex_splits")):
                splits = result[field]
                self.assertTrue(splits)
                self.assertTrue(all(row["source_id"] == 5 for row in splits))
                data = obj.inspect()
                self.assertEqual(len(data["mesh"]["faces"]), 2)
                self.assertEqual(len(data["mesh"]["vertices"]), 8)
                vertices = {entry["vertex_id"]: entry["position"]
                            for entry in data["shape_keys"][0]["vertices"]}
                for row in splits:
                    self.assertVector(vertices[row["target_id"]], vertices[row["source_id"]])
                self.assertEqual(obj.evaluate()["stats"]["boundary_edges"], 8)

    def test_evaluated_attach_requires_opt_in_and_bakes_current_frame(self):
        with Client(BINARY) as app:
            target = app.create_cube("Animated target")
            source = app.create_cube("Deforming source")
            app.set_transform_keyframe(target, 0, pose((0, 0, 0)))
            app.set_transform_keyframe(target, 10, pose((2, 0, 0)))
            app.set_transform_keyframe(source, 0, pose((0, 3, 0)))
            app.set_transform_keyframe(source, 10, pose((0, 5, 0)))
            shape = app.add_shape_key(source, "Top")
            app.set_shape_key_vertices(source, shape, [{"vertex_id": 5, "position": [-1, -1, 1.5]}])
            app.set_shape_key_keyframe(source, shape, 0, 0)
            app.set_shape_key_keyframe(source, shape, 10, 1)
            source.add_subdivision(levels=0, render_levels=1)
            app.set_frame(5)
            state, journal = app.inspect(), app.command_log()
            with self.assertRaises(EzeeError):
                target.attach_objects([source])
            self.assertEqual(app.inspect(), state)
            self.assertEqual(app.command_log(), journal)
            expected = source.evaluate("render")["mesh"]
            result = target.attach_objects([source], bake_evaluated=True,
                                            evaluation_target="render")
            self.assertTrue(result["baked"])
            combined = target.inspect()
            self.assertEqual(combined["modifiers"], [])
            self.assertEqual(combined["shape_keys"], [])
            self.assertEqual(combined["transform_keyframes"], [])
            self.assertVector(combined["transform"]["translation"], [1, 0, 0])
            self.assertEqual(len(result["remaps"][0]["vertices"]), len(expected["vertices"]))
            self.assertEqual(len(combined["mesh"]["faces"]), 6 + len(expected["faces"]))

    def test_invalid_selections_and_inputs_are_atomic(self):
        with Client(BINARY) as app:
            target = app.create_cube("Target")
            source = app.create_cube("Source")
            state, journal = app.inspect(), app.command_log()
            calls = [
                lambda: target.detach_faces([]),
                lambda: target.detach_faces([10, 10]),
                lambda: target.detach_faces([999]),
                lambda: app.detach_faces(999, [10]),
                lambda: target.attach_objects([]),
                lambda: target.attach_objects([target]),
                lambda: target.attach_objects([source, source]),
                lambda: target.attach_objects([999]),
                lambda: app.attach_objects(999, [source]),
                lambda: target.attach_objects([source], bake_evaluated=True, evaluation_target="invalid"),
            ]
            for index, call in enumerate(calls):
                with self.subTest(case=index):
                    with self.assertRaises(EzeeError):
                        call()
                    self.assertEqual(app.inspect(), state)
                    self.assertEqual(app.command_log(), journal)

    def test_async_clients_and_handles_forward_rich_results(self):
        async def run():
            async with AsyncClient(binary=BINARY) as app:
                source = await app.create_cube("Async source")
                result = await source.detach_faces([10], copy=True, name="Async cap")
                detached = app.object_handle(result["object_id"])
                self.assertIsInstance(detached, AsyncObjectHandle)
                self.assertEqual(len((await detached.inspect())["mesh"]["faces"]), 1)
                target = await app.create_cube("Async target")
                attached = await target.attach_objects([detached], bake_evaluated=True,
                                                        evaluation_target="render")
                self.assertTrue(attached["baked"])
                self.assertEqual(attached["removed_object_ids"], [int(detached)])
        asyncio.run(run())

    def test_generated_cli_mcp_dry_run_history_save_and_journal_replay(self):
        with tempfile.TemporaryDirectory() as folder, Client(BINARY) as app:
            root = Path(folder)
            source = app.create_cube("Source")
            target = app.create_cube("Target")
            original = root / "source.ezee"
            app.save(original)
            state = app.inspect()
            commands = [
                {"command": "mesh.detach_faces", "args": {
                    "object_id": int(source), "face_ids": [10], "name": "Detached", "copy": False}},
                {"command": "scene.attach_objects", "args": {
                    "target_object_id": int(target), "object_ids": [3],
                    "bake_evaluated": False, "evaluation_target": "viewport"}},
            ]
            dry = app.batch(commands, dry_run=True)
            self.assertEqual(app.inspect(), state)
            first = app.commands.mesh_detach_faces(**commands[0]["args"])
            second = app.commands.scene_attach_objects(**commands[1]["args"])
            expected = [first, second]
            self.assertEqual(expected, [row["data"] for row in dry["results"]])
            digest = app.inspect()["digest"]
            app.undo()
            app.undo()
            app.redo()
            app.redo()
            self.assertEqual(app.inspect()["digest"], digest)
            final = root / "final.ezee"
            app.save(final)
            with Client(BINARY, project=final) as reopened:
                self.assertEqual(reopened.inspect()["digest"], digest)
                self.assertEqual(reopened.inspect()["schema_version"], 22)
            log = app.command_log()
            base = root / "base.ezee"
            base.write_text(json.dumps(log["base"]), encoding="utf-8")
            with Client(BINARY, project=base) as replay:
                replay.replay_command_log(log)
                self.assertEqual(replay.inspect()["digest"], digest)
            cli = root / "cli.ezee"
            shutil.copyfile(original, cli)
            completed = subprocess.run([BINARY, "run", str(cli), "-"], input=json.dumps(commands),
                                       capture_output=True, text=True, check=True, timeout=30)
            actual = json.loads(completed.stdout)
            self.assertEqual(actual["digest"], digest)
            self.assertEqual([row["data"] for row in actual["results"]], expected)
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
                                        "--project", str(original)],
                                       input="".join(json.dumps(item) + "\n" for item in requests),
                                       capture_output=True, text=True, check=True, timeout=30)
            responses = [json.loads(line)["result"] for line in completed.stdout.splitlines()]
            for payload in responses[1:3]:
                self.assertFalse(payload["isError"], payload)
                self.assertEqual([row["data"] for row in payload["structuredContent"]["results"]], expected)
            self.assertEqual(responses[3]["structuredContent"]["digest"], digest)


if __name__ == "__main__":
    unittest.main()
