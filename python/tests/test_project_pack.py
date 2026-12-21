from __future__ import annotations

import json
import os
from pathlib import Path
import shutil
import tempfile
import unittest
import zipfile

from ezee import Client, PackError, pack_project, unpack_project


ROOT = Path(__file__).resolve().parents[2]
BINARY = os.environ.get("EZEE_BINARY", str(
    ROOT / "target" / "debug" / ("ezee.exe" if os.name == "nt" else "ezee")))


class ProjectPackTests(unittest.TestCase):
    def test_pack_unpack_preserves_digest_and_texture_resolution(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            source_dir = root / "source"
            source_dir.mkdir()
            texture = source_dir / "textures" / "paint.png"
            texture.parent.mkdir()
            shutil.copyfile(ROOT / "assets" / "textures" / "checker.png", texture)
            normal = source_dir / "textures" / "normal.png"
            height = source_dir / "textures" / "height.png"
            shutil.copyfile(ROOT / "assets" / "textures" / "checker.png", normal)
            shutil.copyfile(ROOT / "assets" / "textures" / "checker.png", height)
            project = source_dir / "scene.ezee"
            with Client(BINARY) as app:
                cube = app.create_cube("Portable")
                app.create_material({
                    "name": "Paint", "base_color": [1.0, 1.0, 1.0, 1.0],
                    "metallic": 0.1, "roughness": 0.4,
                    "base_color_texture": {"path": "textures/paint.png", "color_space": "srgb"},
                    "normal_texture": {"path": "textures/normal.png", "color_space": "linear"},
                    "height_texture": {"path": "textures/height.png", "color_space": "linear"},
                })
                app.assign_material(cube, "Paint")
                app.save(project)
                digest = app.inspect()["digest"]
            pack = root / "handoff.ezee-pack"
            report = pack_project(project, pack)
            self.assertEqual(report["missing"], [])
            self.assertEqual({entry["path"] for entry in report["files"]},
                             {"scene.ezee", "textures/paint.png", "textures/normal.png",
                              "textures/height.png"})
            unpacked_dir = root / "unpacked"
            extracted = unpack_project(pack, unpacked_dir)
            self.assertTrue((unpacked_dir / "textures/paint.png").is_file())
            self.assertEqual(extracted["missing"], [])
            with Client(BINARY, project=unpacked_dir / "scene.ezee") as reopened:
                self.assertEqual(reopened.inspect()["digest"], digest)
                self.assertEqual(reopened.assets()["assets"][0]["status"], "ready")

    def test_missing_assets_are_explicit_and_traversal_is_rejected(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            project = root / "scene.ezee"
            with Client(BINARY) as app:
                cube = app.create_cube("Missing texture")
                app.create_material({
                    "name": "Missing", "base_color": [1.0, 1.0, 1.0, 1.0],
                    "metallic": 0.0, "roughness": 0.5,
                    "base_color_texture": {"path": "textures/missing.png"},
                })
                app.assign_material(cube, "Missing")
                app.save(project)
            with self.assertRaises(PackError):
                pack_project(project, root / "strict.ezee-pack")
            report = pack_project(project, root / "partial.ezee-pack", allow_missing=True)
            self.assertEqual(report["missing"], ["textures/missing.png"])

            malicious = root / "malicious.ezee-pack"
            with zipfile.ZipFile(malicious, "w") as archive:
                manifest = {
                    "format": "ezee-project-pack", "version": 1,
                    "project": "../escape.ezee", "files": [{
                        "path": "../escape.ezee", "size": 1,
                        "sha256": "0" * 64,
                    }],
                }
                archive.writestr("manifest.json", json.dumps(manifest))
                archive.writestr("../escape.ezee", b"x")
            with self.assertRaises(PackError):
                unpack_project(malicious, root / "out")

    def test_unpack_rejects_tampering_and_manifest_mismatch_without_partial_output(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            project = root / "scene.ezee"
            with Client(BINARY) as app:
                app.create_cube("Portable")
                app.save(project)
            pack = root / "scene.ezee-pack"
            pack_project(project, pack)

            tampered = root / "tampered.ezee-pack"
            with zipfile.ZipFile(pack) as source, zipfile.ZipFile(tampered, "w") as target:
                for info in source.infolist():
                    payload = source.read(info.filename)
                    if info.filename == "scene.ezee":
                        payload += b"tamper"
                    target.writestr(info, payload)
            destination = root / "tampered-out"
            with self.assertRaisesRegex(PackError, "(checksum mismatch|declared size)"):
                unpack_project(tampered, destination)
            self.assertFalse((destination / "scene.ezee").exists())

            mismatch = root / "mismatch.ezee-pack"
            with zipfile.ZipFile(pack) as source, zipfile.ZipFile(mismatch, "w") as target:
                manifest = json.loads(source.read("manifest.json"))
                manifest["project_id"] = "wrong-project-id"
                target.writestr("manifest.json", json.dumps(manifest))
                for info in source.infolist():
                    if info.filename != "manifest.json":
                        target.writestr(info, source.read(info.filename))
            with self.assertRaisesRegex(PackError, "project_id"):
                unpack_project(mismatch, root / "mismatch-out")

    def test_unpack_refuses_nonempty_destination_without_overwrite(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            project = root / "scene.ezee"
            with Client(BINARY) as app:
                app.create_cube("Portable")
                app.save(project)
            pack = root / "scene.ezee-pack"
            pack_project(project, pack)
            destination = root / "out"
            destination.mkdir()
            marker = destination / "keep.txt"
            marker.write_text("keep", encoding="utf-8")
            with self.assertRaises(PackError):
                unpack_project(pack, destination)
            self.assertEqual(marker.read_text(encoding="utf-8"), "keep")

    def test_unpack_rejects_declared_archive_size_limits_before_allocation(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            malicious = root / "oversized.ezee-pack"
            with zipfile.ZipFile(malicious, "w") as archive:
                manifest = {
                    "format": "ezee-project-pack", "version": 1,
                    "project": "scene.ezee", "project_id": "project",
                    "schema_version": 22,
                    "files": [{
                        "path": "scene.ezee", "size": 512 * 1024 * 1024,
                        "sha256": "0" * 64,
                    }],
                }
                archive.writestr("manifest.json", json.dumps(manifest))
                archive.writestr("scene.ezee", b"x")
            with self.assertRaisesRegex(PackError, "per-file size limit"):
                unpack_project(malicious, root / "out")


if __name__ == "__main__":
    unittest.main()

