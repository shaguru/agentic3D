"""Light presets preserve scene/camera state and share one agent contract."""
from __future__ import annotations

import asyncio
import copy
import json
import os
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile
import typing
import unittest

from jsonschema import Draft7Validator

from ezee import AsyncClient, Client, EzeeError, LightPreset

ROOT = Path(__file__).resolve().parents[2]
BINARY = os.environ.get("EZEE_BINARY", str(ROOT / "target/debug/ezee.exe"))
PRESETS = ("studio", "three_point", "product", "overcast")


def nonlighting(settings):
    return {key: value for key, value in settings.items() if key not in {"lights", "environment"}}


def custom_settings(app):
    settings = app.inspect()["render_settings"]
    settings.update(width=80, height=50, samples=3, max_bounces=3, seed=1001,
                    environment=[.1, .2, .3], lights=[{"name": "Custom original", "position": [-7, 2, 9],
                    "color": [.7, .5, .2], "intensity": 90}])
    settings["camera"].update(position=[8, -9, 6], target=[1, 0, .5], fov_degrees=51)
    return settings


class LightPresetTests(unittest.TestCase):
    def test_presets_only_replace_lighting_and_repeat_deterministically(self):
        with Client(BINARY) as app:
            cube = app.create_cube("Preserved content")
            cube.uv_box_project()
            cube.add_bevel(.1, segments=2)
            cube.add_shape_key("Editable target")
            app.create_material({"name": "Paint", "base_color": [.1, .2, .4, 1],
                                 "metallic": .3, "roughness": .4})
            cube.assign_material("Paint")
            app.set_frame(7)
            app.set_animation_settings({"frame_start": 2, "frame_end": 30, "frame_rate": 30})
            app.set_render_settings(custom_settings(app))
            original = app.inspect()
            object_data = copy.deepcopy(cube.inspect())
            expected_nonlighting = nonlighting(original["render_settings"])
            expected_scene = {key: value for key, value in original.items()
                              if key not in {"render_settings", "revision", "digest"}}
            results = {}
            for preset in PRESETS:
                with self.subTest(preset=preset):
                    self.assertEqual(app.apply_light_preset(preset), {"ids": []})
                    actual = app.inspect()
                    self.assertEqual(nonlighting(actual["render_settings"]), expected_nonlighting)
                    self.assertEqual({key: value for key, value in actual.items()
                                      if key not in {"render_settings", "revision", "digest"}}, expected_scene)
                    self.assertEqual(cube.inspect(), object_data)
                    settings = actual["render_settings"]
                    self.assertNotIn("Custom original", [light["name"] for light in settings["lights"]])
                    self.assertGreater(len(settings["lights"]), 0)
                    results[preset] = (settings["lights"], settings["environment"])
                    digest = actual["digest"]
                    app.apply_light_preset(preset)
                    self.assertEqual(app.inspect()["digest"], digest)
            self.assertEqual(len({json.dumps(value) for value in results.values()}), 4)
            # Presets use the world frame, so a different render camera must
            # not move their saved light positions.
            moved = app.inspect()["render_settings"]
            moved["camera"].update(position=[-6, 5, 8], target=[2, 1, -1])
            app.set_render_settings(moved)
            app.apply_light_preset("studio")
            after = app.inspect()["render_settings"]
            self.assertEqual((after["lights"], after["environment"]), results["studio"])
            self.assertEqual(after["camera"], moved["camera"])

    def test_dry_run_undo_redo_save_reopen_and_replay_preserve_preset_results(self):
        with tempfile.TemporaryDirectory() as folder, Client(BINARY) as app:
            app.create_cube("Portable lighting")
            app.set_render_settings(custom_settings(app))
            before = app.inspect()
            command = {"command": "render.apply_light_preset", "args": {"preset": "three_point"}}
            dry = app.batch([command], dry_run=True)
            self.assertEqual(app.inspect(), before)
            applied = app.batch([command])
            self.assertEqual(dry["results"], applied["results"])
            expected = app.inspect()["render_settings"]
            digest = app.inspect()["digest"]
            app.undo()
            self.assertEqual(app.inspect()["digest"], before["digest"])
            self.assertEqual(app.inspect()["render_settings"], before["render_settings"])
            app.redo()
            self.assertEqual(app.inspect()["digest"], digest)
            path = Path(folder) / "lighting.ezee"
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
                    self.assertEqual(opened.inspect()["render_settings"], expected)

    def test_invalid_or_missing_preset_rejects_without_state_or_history_changes(self):
        with Client(BINARY) as app:
            app.create_cube("Validation")
            app.set_render_settings(custom_settings(app))
            before, log = app.inspect(), app.command_log()
            for arguments in ({}, {"preset": "unknown"}, {"preset": "STUDIO"},
                              {"preset": "studio", "camera": {}}):
                with self.subTest(arguments=arguments):
                    with self.assertRaises(EzeeError):
                        app.command("render.apply_light_preset", **arguments)
                    self.assertEqual(app.inspect(), before)
                    self.assertEqual(app.command_log(), log)
            with self.assertRaises(ValueError):
                app.apply_light_preset("unknown")
            self.assertEqual(app.inspect(), before)
            self.assertEqual(app.command_log(), log)
            app.apply_light_preset("STUDIO")
            self.assertNotEqual(app.inspect()["render_settings"]["lights"], before["render_settings"]["lights"])

    def test_generated_cli_and_mcp_use_the_same_required_enum_and_result_schema(self):
        with Client(BINARY) as app:
            app.create_cube("MCP lighting")
            entry = app.command_registry("render.apply_light_preset", include_schemas=True)["commands"][0]
            self.assertEqual(entry["input_schema"]["required"], ["preset"])
            Draft7Validator(entry["input_schema"]).validate({"preset": "product"})
            self.assertEqual(app.commands.render_apply_light_preset(preset="product"), {"ids": []})
            expected = app.inspect()["render_settings"]
            cli = subprocess.run([BINARY, "commands", "render.apply_light_preset", "--json"],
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
                response = json.loads(process.stdout.readline())["result"]
                self.assertFalse(response["isError"], response)
                return response["structuredContent"]

            state = call("ezee_inspect")
            self.assertEqual(call("ezee_commands", {"name": "render.apply_light_preset", "include_schemas": True})["commands"], [entry])
            result = call("ezee_execute", {"project_id": state["project_id"], "expected_revision": state["revision"],
                "commands": [{"command": "scene.create_cube", "args": {"name": "MCP lighting", "size": 2}},
                             {"command": "render.apply_light_preset", "args": {"preset": "product"}}]})
            Draft7Validator(entry["output_schema"]).validate(result["results"][1])
            self.assertEqual(result["results"][1]["data"], {"ids": []})
            self.assertEqual(call("ezee_inspect")["render_settings"], expected)
        finally:
            process.terminate()
            process.wait(timeout=5)
            process.stdin.close()
            process.stdout.close()

    def test_async_helper_applies_presets_without_changing_camera_or_output(self):
        async def run():
            async with AsyncClient(BINARY) as app:
                await app.create_cube("Async presets")
                settings = (await app.inspect())["render_settings"]
                settings.update(width=80, height=50, samples=3, max_bounces=3, seed=1001)
                await app.set_render_settings(settings)
                before = (await app.inspect())["render_settings"]
                self.assertEqual(await app.apply_light_preset("product"), {"ids": []})
                self.assertEqual(await app.commands.render_apply_light_preset(preset="overcast"), {"ids": []})
                after = (await app.inspect())["render_settings"]
                self.assertEqual(nonlighting(after), nonlighting(before))
                self.assertNotEqual(after["environment"], before["environment"])
        asyncio.run(run())
        self.assertEqual(set(typing.get_args(LightPreset)), set(PRESETS))
        typing.get_type_hints(Client.apply_light_preset)
        typing.get_type_hints(AsyncClient.apply_light_preset)

    def test_example_saves_four_distinct_renders_and_replays_the_final_scene(self):
        run_example = runpy.run_path(str(ROOT / "examples/light_presets_model.py"))["run_example"]
        with tempfile.TemporaryDirectory() as folder:
            summary = run_example(BINARY, Path(folder) / "light presets.ezee", width=64, height=48, samples=1)
            self.assertEqual([entry["preset"] for entry in summary["presets"]], list(PRESETS))
            self.assertEqual(len(set(summary["render_sha256"])), 4)
            self.assertEqual(summary["preset"], "studio")
            for key in ("project", "source", "base", "command_log"):
                self.assertTrue(Path(summary[key]).is_file())
            for filename in summary["renders"]:
                self.assertTrue(Path(filename).read_bytes().startswith(b"\x89PNG\r\n\x1a\n"))


if __name__ == "__main__":
    unittest.main()
