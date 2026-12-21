from __future__ import annotations

import json
import os
from pathlib import Path
import shutil
import tempfile
import unittest

from ezee import Client, PackError, pack_project, unpack_project


ROOT = Path(__file__).resolve().parents[2]
BINARY = os.environ.get("EZEE_BINARY", str(ROOT / "target" / "debug" /
    ("ezee.exe" if os.name == "nt" else "ezee")))


class GltfImageImportTests(unittest.TestCase):
    def test_imported_images_survive_source_removal_save_as_and_project_pack(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            source = root / "source"
            source.mkdir()
            texture = source / "checker.png"
            shutil.copyfile(ROOT / "assets" / "textures" / "checker.png", texture)
            gltf = source / "source.gltf"
            with Client(BINARY) as app:
                cube = app.create_cube("Portable glTF image")
                app.create_material({
                    "name": "Checker", "base_color": [1, 1, 1, 1],
                    "metallic": 0.1, "roughness": 0.4,
                    "base_color_texture": {"path": "checker.png", "color_space": "srgb"},
                })
                app.assign_material(cube, "Checker")
                app.uv_box_project(cube)
                app.save(source / "source.ezee")
                app.export_gltf(gltf)

            destination = root / "different folder"
            destination.mkdir()
            project = destination / "portable.ezee"
            with Client(BINARY) as app:
                empty = app.inspect()["digest"]
                imported = app.import_gltf(gltf)
                self.assertEqual(imported["report"]["warnings"], [])
                asset = app.assets()["assets"][0]
                self.assertEqual(asset["status"], "ready")
                self.assertEqual(asset["dimensions"], [128, 128])
                self.assertTrue(asset["path"].startswith("ezee-managed://"))
                self.assertEqual(asset["objects_without_complete_uv0"], [])
                digest = app.inspect()["digest"]
                app.undo()
                self.assertEqual(app.inspect()["digest"], empty)
                self.assertEqual(app.assets()["assets"], [])
                app.redo()
                self.assertEqual(app.inspect()["digest"], digest)
                # Neither saved projects nor replay can read the interchange input now.
                gltf.unlink()
                texture.unlink()
                app.save(project)
                settings = {**app.inspect()["render_settings"], "width": 32, "height": 24,
                            "samples": 1, "max_bounces": 0}
                rendered_digest = app.render(root / "before-pack.png", settings=settings)["digest"]
                journal = app.command_log()
                imported_commands = [
                    command
                    for entry in journal["entries"]
                    if entry["operation"]["type"] == "execute"
                    for command in entry["operation"]["commands"]
                    if command["command"] == "scene.import_data"
                ]
                self.assertEqual(len(imported_commands), 1)
                self.assertIn("managed_images", imported_commands[0]["args"]["data"])

            document = json.loads(project.read_text(encoding="utf-8"))
            self.assertEqual(document["schema_version"], 22)
            self.assertEqual(len(document["contents"]["managed_images"]), 1)
            packed = root / "portable.ezee-pack"
            packed_report = pack_project(project, packed)
            self.assertEqual(packed_report["missing"], [])
            self.assertEqual([item["path"] for item in packed_report["files"]], ["portable.ezee"])
            unpacked = root / "unpacked"
            unpack_project(packed, unpacked)
            with Client(BINARY, project=unpacked / "portable.ezee") as app:
                self.assertEqual(app.inspect()["digest"], digest)
                self.assertEqual(app.assets()["assets"][0]["content_digest"], asset["content_digest"])
                self.assertEqual(app.render(root / "after-pack.png", settings=settings)["digest"], rendered_digest)
                exported = root / "exported-again.gltf"
                self.assertEqual(app.export_gltf(exported)["warnings"], [])
                self.assertTrue(json.loads(exported.read_text())["images"][0]["uri"].startswith("data:image/png;base64,"))

    def test_pack_rejects_dangling_managed_reference(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            project = root / "broken.ezee"
            project.write_text(json.dumps({
                "project_id": "not-opened-by-this-test", "schema_version": 15,
                "contents": {"materials": {"Broken": {"base_color_texture": {
                    "path": "ezee-managed://" + "a" * 64 + ".png",
                }}}},
            }), encoding="utf-8")
            with self.assertRaisesRegex(PackError, "missing managed PNG"):
                pack_project(project, root / "broken.ezee-pack")


if __name__ == "__main__":
    unittest.main()
