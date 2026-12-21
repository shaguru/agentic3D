"""Cross-transport checks of editable standard additive morph imports."""
from __future__ import annotations

import asyncio
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

from jsonschema import Draft7Validator
from ezee import AsyncClient, Client, EzeeError
from ezee.mcp import Server
from examples.gltf_morph_import_demo import write_morph_fixture

ROOT = Path(__file__).resolve().parents[2]
BINARY = os.environ.get("EZEE_BINARY", str(ROOT / "target/debug/ezee.exe"))


def position(app, object_id, frame):
    return next(vertex["position"] for vertex in app.evaluate(object_id, frame=frame)["mesh"]["vertices"]
                if vertex["id"] == 3)


class MorphImportTests(unittest.TestCase):
    def assert_position(self, actual, lift, lean):
        for value, expected in zip(actual, [2 + .5 * lean, 2, lift + .5 * lean]):
            self.assertAlmostEqual(value, expected, places=5)

    def test_glb_and_gltf_overlap_signed_weights_and_independent_trs(self):
        for suffix in [".gltf", ".glb"]:
            for interpolation in ["LINEAR", "STEP"]:
                with self.subTest(suffix=suffix, interpolation=interpolation), tempfile.TemporaryDirectory() as folder:
                    source = Path(folder) / ("asset" + suffix)
                    write_morph_fixture(source, interpolation=interpolation)
                    with Client(BINARY) as app:
                        result = app.import_gltf(source)
                        object_id = result["report"]["object_ids"][0]
                        shape_keys = app.object(object_id)["shape_keys"]
                        self.assertEqual([shape["name"] for shape in shape_keys], ["Lift", "Lean"])
                        self.assertTrue(all(shape["blend_mode"] == "additive" for shape in shape_keys))
                        self.assertEqual([shape["default_weight"] for shape in shape_keys], [.25, .5])
                        self.assertTrue(app.object(object_id)["transform_keyframes"])
                        self.assert_position(position(app, object_id, 0), 0, 0)
                        self.assert_position(position(app, object_id, 6), *([.25, .25] if interpolation == "LINEAR" else [0, 0]))
                        self.assert_position(position(app, object_id, 12), .5, .5)
                        self.assert_position(position(app, object_id, 18), *([.875, 0] if interpolation == "LINEAR" else [.5, .5]))
                        self.assert_position(position(app, object_id, 24), 1.25, -.5)

    def test_node_defaults_override_mesh_and_missing_node_defaults_use_mesh(self):
        with tempfile.TemporaryDirectory() as folder:
            source = Path(folder) / "defaults.gltf"
            root = write_morph_fixture(source, animated=False)
            for use_node in [True, False]:
                if not use_node:
                    del root["nodes"][0]["weights"]
                    source.write_text(json.dumps(root), encoding="utf-8")
                with Client(BINARY) as app:
                    object_id = app.import_gltf(source)["report"]["object_ids"][0]
                    self.assert_position(position(app, object_id, 7), *([.25, .5] if use_node else [.2, .8]))

    def test_undo_save_reopen_and_source_independent_journal_replay(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            source, project, base = folder / "source.glb", folder / "scene.ezee", folder / "base.ezee"
            write_morph_fixture(source)
            with Client(BINARY) as app:
                app.save(base)
                before = app.inspect()
                object_id = app.import_gltf(source)["report"]["object_ids"][0]
                imported_digest = app.inspect()["digest"]
                samples = {frame: position(app, object_id, frame) for frame in [0, 6, 12, 18, 24]}
                app.undo()
                self.assertEqual(app.inspect()["digest"], before["digest"])
                app.redo()
                self.assertEqual(app.inspect()["digest"], imported_digest)
                app.save(project)
                log = app.command_log()
                source.unlink()
            with Client(BINARY, project=project) as app:
                self.assertEqual(app.inspect()["digest"], imported_digest)
                for frame, expected in samples.items():
                    self.assertEqual(position(app, object_id, frame), expected)
            with Client(BINARY, project=base) as app:
                app.replay_command_log(log)
                self.assertEqual(app.inspect()["digest"], imported_digest)
                self.assertEqual(position(app, object_id, 18), samples[18])

    def test_unsupported_morphs_and_cubic_animation_reject_atomically(self):
        with tempfile.TemporaryDirectory() as folder, Client(BINARY) as app:
            source = Path(folder) / "invalid.gltf"
            app.create_cube("Existing scene must survive")
            for feature in ["NORMAL", "TANGENT", "CUBICSPLINE"]:
                root = write_morph_fixture(source)
                if feature == "CUBICSPLINE":
                    root["animations"][0]["samplers"][0]["interpolation"] = feature
                else:
                    target = root["meshes"][0]["primitives"][0]["targets"][0]
                    target[feature] = target["POSITION"]
                source.write_text(json.dumps(root), encoding="utf-8")
                before, log = app.inspect(), app.command_log()
                with self.assertRaises(EzeeError):
                    app.import_gltf(source)
                self.assertEqual(app.inspect(), before)
                self.assertEqual(app.command_log(), log)

    def test_imported_weights_remain_editable_and_legacy_range_is_preserved(self):
        with tempfile.TemporaryDirectory() as folder, Client(BINARY) as app:
            source = Path(folder) / "edit.glb"
            write_morph_fixture(source, animated=False)
            object_id = app.import_gltf(source)["report"]["object_ids"][0]
            shapes = app.object(object_id)["shape_keys"]
            before = app.inspect()["digest"]
            app.set_shape_key_keyframe(object_id, shapes[0]["id"], 0, 1.5)
            app.set_shape_key_keyframe(object_id, shapes[1]["id"], 0, -.75)
            self.assert_position(position(app, object_id, 0), 1.5, -.75)
            app.undo()
            app.undo()
            self.assertEqual(app.inspect()["digest"], before)
            cube = app.create_cube("Legacy shape")
            shape = app.add_shape_key(cube, "Legacy weight")
            with self.assertRaises(EzeeError):
                app.set_shape_key_keyframe(cube, shape, 0, 1.5)

    def test_cli_import_and_additive_export_remain_editable(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            source, project = folder / "source.glb", folder / "cli.ezee"
            write_morph_fixture(source)
            result = subprocess.run([BINARY, "import-gltf", str(source), str(project)],
                                    capture_output=True, text=True, timeout=30)
            self.assertEqual(result.returncode, 0, result.stderr)
            with Client(BINARY, project=project) as app:
                self.assert_position(position(app, 1, 24), 1.25, -.5)
                original = app.object(1)
                samples = {frame: position(app, 1, frame) for frame in [0, 6, 12, 18, 24]}
                exported = folder / "roundtrip.glb"
                report = app.export_gltf(exported)
                self.assertFalse(any("overlapping authored vertices" in warning.lower() for warning in report["warnings"]))
            with Client(BINARY) as app:
                object_id = app.import_gltf(exported)["report"]["object_ids"][0]
                self.assertEqual(len(app.object(object_id)["shape_keys"]), 2)
                self.assertTrue(all(shape["keyframes"] for shape in app.object(object_id)["shape_keys"]))
                self.assertEqual([shape.get("default_weight", 0) for shape in app.object(object_id)["shape_keys"]],
                                 [shape.get("default_weight", 0) for shape in original["shape_keys"]])
                for frame, expected in samples.items():
                    for actual, value in zip(position(app, object_id, frame), expected):
                        self.assertAlmostEqual(actual, value, places=5)
                for actual, expected in zip(app.object(object_id)["transform_keyframes"], original["transform_keyframes"]):
                    self.assertAlmostEqual(actual["frame"], expected["frame"], places=5)
                    for key in ["translation", "rotation_degrees", "scale"]:
                        for value, wanted in zip(actual["transform"][key], expected["transform"][key]):
                            self.assertAlmostEqual(value, wanted, places=4)

    def test_async_and_mcp_import_publish_schema_valid_editable_targets(self):
        with tempfile.TemporaryDirectory() as folder:
            source = Path(folder) / "transports.glb"
            write_morph_fixture(source)

            async def run():
                async with AsyncClient(BINARY) as app:
                    object_id = (await app.import_gltf(source))["report"]["object_ids"][0]
                    self.assertEqual(len((await app.object(object_id))["shape_keys"]), 2)
                    evaluated = await app.evaluate(object_id, frame=24)
                    actual = next(v["position"] for v in evaluated["mesh"]["vertices"] if v["id"] == 3)
                    self.assert_position(actual, 1.25, -.5)
            asyncio.run(run())
            with Client(BINARY) as app:
                server = Server(app)
                tool = next(tool for tool in server.tools if tool["name"] == "ezee_import_gltf")
                arguments = {"path": str(source)}
                Draft7Validator(tool["inputSchema"]).validate(arguments)
                result = server.handle({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                    "params": {"name": tool["name"], "arguments": arguments}})["result"]
                self.assertFalse(result["isError"], result)
                Draft7Validator(tool["outputSchema"]).validate(result["structuredContent"])
                object_id = result["structuredContent"]["report"]["object_ids"][0]
                self.assert_position(position(app, object_id, 12), .5, .5)


if __name__ == "__main__":
    unittest.main()
