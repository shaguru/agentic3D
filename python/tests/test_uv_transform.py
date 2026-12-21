"""Source UV0 transforms preserve geometry, seam corners, and agent parity."""
from __future__ import annotations

import asyncio
import copy
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import typing
import unittest
import runpy

from jsonschema import Draft7Validator

from ezee import AsyncClient, AsyncObjectHandle, Client, EzeeError, ObjectHandle

ROOT = Path(__file__).resolve().parents[2]
BINARY = os.environ.get("EZEE_BINARY", str(ROOT / "target/debug/ezee.exe"))
QUAD = [[0, 0], [2, 0], [2, 1], [0, 1]]


def mapped_cube(app):
    cube = app.create_cube("UV corners")
    app.uv_set(cube, [{"face_id": 9, "corners": QUAD},
                      {"face_id": 10, "corners": [[4, 5], [5, 5], [5, 7], [4, 7]]}])
    return cube


class UvTransformTests(unittest.TestCase):
    def assertUvs(self, actual, expected):
        self.assertEqual(len(actual), len(expected))
        for uv, reference in zip(actual, expected):
            for value, correct in zip(uv, reference):
                self.assertAlmostEqual(value, correct, places=5)

    def test_selected_corners_use_scale_rotate_translate_order_and_preserve_seams(self):
        with Client(BINARY) as app:
            cube = mapped_cube(app)
            app.add_shape_key(cube, "Editable shape")
            before = copy.deepcopy(cube.inspect())
            result = app.uv_transform(cube, [9], translation=[.25, -.125],
                                      rotation_degrees=90, scale=[-2, .5], pivot=[1, .5])
            self.assertEqual(result, {"ids": [int(cube)]})
            after = cube.inspect()
            self.assertUvs(after["mesh"]["uv0"]["9"],
                           [[1.5, 2.375], [1.5, -1.625], [1, -1.625], [1, 2.375]])
            self.assertEqual(after["mesh"]["uv0"]["10"], before["mesh"]["uv0"]["10"])
            self.assertEqual(set(after["mesh"]["uv0"]), {"9", "10"})
            self.assertEqual(after["mesh"]["vertices"], before["mesh"]["vertices"])
            self.assertEqual(after["mesh"]["faces"], before["mesh"]["faces"])
            self.assertEqual(after["shape_keys"], before["shape_keys"])

    def test_empty_face_list_targets_all_mapped_faces_and_keeps_partial_coverage(self):
        with Client(BINARY) as app:
            cube = mapped_cube(app)
            before = cube.inspect()["mesh"]
            self.assertIs(cube.uv_transform(translation=[2, -3]), cube)
            app.uv_transform(cube, [], scale=[2, 2])
            after = cube.inspect()["mesh"]
            self.assertEqual(set(after["uv0"]), {"9", "10"})
            for face_id, corners in before["uv0"].items():
                self.assertUvs(after["uv0"][face_id], [[(u + 2) * 2, (v - 3) * 2] for u, v in corners])
            self.assertEqual(after["vertices"], before["vertices"])
            self.assertEqual(after["faces"], before["faces"])

    def test_invalid_targets_parameters_and_output_overflow_roll_back_history(self):
        with Client(BINARY) as app:
            cube = mapped_cube(app)
            missing = app.create_cube("No UV0")
            before, log = app.inspect(), app.command_log()
            bad = [{"face_ids": [9, 9]}, {"face_ids": [11]}, {"face_ids": [99999]},
                   {"scale": [0, 1]}, {"scale": [1e-7, 1]}, {"scale": [1e5, 1]},
                   {"translation": [1000001, 0]}, {"pivot": [0, -1000001]},
                   {"rotation_degrees": 36001}, {"scale": [1, 1, 1]},
                   {"translation": [0]}, {"pivot": []}]
            for arguments in bad:
                with self.subTest(arguments=arguments):
                    with self.assertRaises(EzeeError):
                        app.uv_transform(cube, **arguments)
                    self.assertEqual(app.inspect(), before)
                    self.assertEqual(app.command_log(), log)
            with self.assertRaises(EzeeError):
                app.uv_transform(missing)
            with self.assertRaises(ValueError):
                app.uv_transform(cube, rotation_degrees=float("nan"))
            self.assertEqual(app.inspect(), before)
            app.uv_set(cube, [{"face_id": 9, "corners": [[999999, 0]] * 4}])
            before, log = app.inspect(), app.command_log()
            with self.assertRaises(EzeeError):
                app.uv_transform(cube, [9], scale=[2, 1])
            self.assertEqual(app.inspect(), before)
            self.assertEqual(app.command_log(), log)

    def test_dry_run_history_modifier_cache_save_reopen_and_replay_match(self):
        with tempfile.TemporaryDirectory() as folder, Client(BINARY) as app:
            cube = app.create_cube("Textured stack")
            cube.uv_box_project()
            cube.add_bevel(.1, segments=2)
            before_mesh = cube.evaluate()["mesh"]
            before = app.inspect()
            command = {"command": "mesh.uv_transform", "args": {
                "object_id": int(cube), "translation": [.25, -.125], "rotation_degrees": 30,
                "scale": [.7, 1.3], "pivot": [.5, .5]}}
            dry = app.batch([command], dry_run=True)
            self.assertEqual(app.inspect(), before)
            result = app.batch([command])
            self.assertEqual(dry["results"], result["results"])
            evaluated = cube.evaluate()["mesh"]
            self.assertEqual(evaluated["vertices"], before_mesh["vertices"])
            self.assertEqual(evaluated["faces"], before_mesh["faces"])
            self.assertNotEqual(evaluated["uv0"], before_mesh["uv0"])
            source = cube.inspect()["mesh"]
            digest = app.inspect()["digest"]
            app.undo()
            self.assertEqual(app.inspect()["digest"], before["digest"])
            self.assertEqual(cube.evaluate()["mesh"], before_mesh)
            app.redo()
            self.assertEqual(cube.evaluate()["mesh"], evaluated)
            path = Path(folder) / "UV edits.ezee"
            app.save(path)
            log = app.command_log()
            base = Path(folder) / "base.ezee"
            base.write_text(json.dumps(log["base"]), encoding="utf-8")
            for filename, replay in ((path, False), (base, True)):
                with Client(BINARY, project=filename) as opened:
                    if replay:
                        opened.replay_command_log(log)
                    self.assertEqual(opened.inspect()["schema_version"], 22)
                    self.assertEqual(opened.inspect()["digest"], digest)
                    self.assertEqual(opened.object(cube)["mesh"], source)
                    self.assertEqual(opened.evaluate(cube)["mesh"], evaluated)

    def test_generated_cli_and_mcp_schema_execute_the_same_uv_transform(self):
        args = {"object_id": 1, "face_ids": [9], "translation": [.25, -.125],
                "rotation_degrees": 90, "scale": [-2, .5], "pivot": [1, .5]}
        with Client(BINARY) as app:
            cube = mapped_cube(app)
            entry = app.command_registry("mesh.uv_transform", include_schemas=True)["commands"][0]
            Draft7Validator(entry["input_schema"]).validate(args)
            result = app.commands.mesh_uv_transform(**args)
            self.assertEqual(result, {"ids": [int(cube)]})
            expected = cube.inspect()["mesh"]
            cli = subprocess.run([BINARY, "commands", "mesh.uv_transform", "--json"],
                                 check=True, capture_output=True, text=True, encoding="utf-8")
            self.assertEqual(json.loads(cli.stdout)["commands"], [entry])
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
                value = json.loads(process.stdout.readline())["result"]
                self.assertFalse(value["isError"], value)
                return value["structuredContent"]

            state = call("ezee_inspect")
            self.assertEqual(call("ezee_commands", {"name": "mesh.uv_transform", "include_schemas": True})["commands"], [entry])
            result = call("ezee_execute", {"project_id": state["project_id"], "expected_revision": state["revision"],
                "commands": [{"command": "scene.create_cube", "args": {"name": "UV corners", "size": 2}},
                    {"command": "mesh.uv_set", "args": {"object_id": 1, "faces": [
                        {"face_id": 9, "corners": QUAD},
                        {"face_id": 10, "corners": [[4, 5], [5, 5], [5, 7], [4, 7]]}]}},
                    {"command": "mesh.uv_transform", "args": args}]})
            Draft7Validator(entry["output_schema"]).validate(result["results"][2])
            self.assertEqual(call("ezee_object", {"object_id": 1})["mesh"], expected)
        finally:
            process.terminate()
            process.wait(timeout=5)
            process.stdin.close()
            process.stdout.close()

    def test_async_helpers_transform_explicit_and_all_mapped_faces(self):
        async def run():
            async with AsyncClient(BINARY) as app:
                cube = await app.create_cube("Async UVs")
                await app.uv_set(cube, [{"face_id": 9, "corners": QUAD}])
                self.assertIs(await cube.uv_transform([9], translation=[.5, -.5]), cube)
                result = await app.uv_transform(cube, scale=[-1, 1])
                self.assertEqual(result, {"ids": [int(cube)]})
                self.assertUvs((await cube.inspect())["mesh"]["uv0"]["9"],
                               [[-.5, -.5], [-2.5, -.5], [-2.5, .5], [-.5, .5]])
        asyncio.run(run())
        for cls in (Client, ObjectHandle, AsyncClient, AsyncObjectHandle):
            typing.get_type_hints(cls.uv_transform)

    def test_textured_render_changes_without_changing_geometry_or_texture_asset(self):
        with tempfile.TemporaryDirectory() as folder, Client(BINARY) as app:
            folder = Path(folder)
            texture = folder / "textures" / "checker.png"
            texture.parent.mkdir()
            shutil.copyfile(ROOT / "assets/textures/checker.png", texture)
            cube = app.create_cube("UV render")
            cube.uv_box_project()
            app.create_material({"name": "Checker", "base_color": [1, 1, 1, 1],
                                 "metallic": .05, "roughness": .5,
                                 "base_color_texture": {"path": "textures/checker.png", "color_space": "srgb"}})
            cube.assign_material("Checker")
            app.save(folder / "scene.ezee")
            asset = app.assets()["assets"][0]["content_digest"]
            settings = app.inspect()["render_settings"]
            settings.update(width=48, height=32, samples=2, seed=42)
            settings["camera"].update(position=[4, -6, 4], target=[0, 0, 0], fov_degrees=40)
            before_mesh = cube.evaluate()["mesh"]
            before_image, after_image = folder / "before.png", folder / "after.png"
            app.render(before_image, settings=settings)
            cube.uv_transform(translation=[.125, .25], rotation_degrees=30, scale=[.65, 1.1], pivot=[.5, .5])
            app.render(after_image, settings=settings)
            self.assertNotEqual(before_image.read_bytes(), after_image.read_bytes())
            self.assertEqual(cube.evaluate()["mesh"]["vertices"], before_mesh["vertices"])
            self.assertEqual(app.assets()["assets"][0]["content_digest"], asset)

    def test_portable_uv_transform_example_writes_replayable_endpoints(self):
        run_example = runpy.run_path(str(ROOT / "examples/uv_transform_model.py"))["run_example"]
        with tempfile.TemporaryDirectory() as folder:
            summary = run_example(BINARY, Path(folder) / "uv.ezee", width=64, height=48, samples=1)
            self.assertEqual(summary["mapped_face_count"], 6)
            self.assertEqual(summary["scoped_face_id"], 9)
            self.assertNotEqual(*summary["render_sha256"])
            for key in ("project", "source", "base", "command_log"):
                self.assertTrue(Path(summary[key]).is_file())


if __name__ == "__main__":
    unittest.main()
