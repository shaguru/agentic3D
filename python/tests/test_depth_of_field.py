"""Authored lens settings and override metadata through the real render API."""
from __future__ import annotations
import copy
import json
import os
from pathlib import Path
import tempfile
import unittest
from ezee import Client, EzeeError

ROOT = Path(__file__).resolve().parents[2]
BINARY = os.environ.get("EZEE_BINARY", str(ROOT / "target/debug/ezee.exe"))


class DepthOfFieldTests(unittest.TestCase):
    def test_saved_lens_settings_override_metadata_atomic_errors_and_history(self):
        with tempfile.TemporaryDirectory() as folder, Client(BINARY) as app:
            app.create_cube("Lens target")
            settings = app.inspect()["render_settings"]
            settings.update(width=32, height=24, samples=2, max_bounces=1, seed=42)
            settings["camera"].update(aperture_radius=0.25, focus_distance=8)
            app.set_render_settings(settings)
            source = app.inspect()
            report = app.render(Path(folder) / "focused.png")
            self.assertEqual(report["camera"], source["render_settings"]["camera"])
            pinhole = copy.deepcopy(settings)
            pinhole["camera"]["aperture_radius"] = 0
            override = app.render(Path(folder) / "pinhole.png", settings=pinhole)
            self.assertEqual(override["camera"]["aperture_radius"], 0)
            self.assertEqual(app.inspect(), source)
            for field, value in [("aperture_radius", -1), ("focus_distance", 0)]:
                invalid = copy.deepcopy(settings)
                invalid["camera"][field] = value
                with self.assertRaises(EzeeError):
                    app.set_render_settings(invalid)
                self.assertEqual(app.inspect(), source)
            path = Path(folder) / "lens.ezee"
            app.save(path)
            with Client(BINARY, project=path) as reopened:
                self.assertEqual(reopened.inspect()["render_settings"], source["render_settings"])
                self.assertEqual(reopened.inspect()["schema_version"], 22)
            app.undo()
            self.assertEqual(app.inspect()["render_settings"]["camera"]["aperture_radius"], 0)
            app.redo()
            self.assertEqual(app.inspect()["digest"], source["digest"])

    def test_schema_twenty_one_opens_as_pinhole_without_rewriting_source(self):
        with tempfile.TemporaryDirectory() as folder, Client(BINARY) as app:
            app.create_cube("Legacy camera")
            path = Path(folder) / "legacy.ezee"
            app.save(path)
            value = json.loads(path.read_text(encoding="utf-8"))
            value["schema_version"] = 21
            camera = value["render_settings"]["camera"]
            camera.pop("aperture_radius")
            camera.pop("focus_distance")
            payload = json.dumps(value).encode()
            path.write_bytes(payload)
            with Client(BINARY, project=path) as reopened:
                camera = reopened.inspect()["render_settings"]["camera"]
                self.assertEqual(camera["aperture_radius"], 0)
                self.assertEqual(camera["focus_distance"], 10)
                self.assertEqual(reopened.inspect()["schema_version"], 22)
            self.assertEqual(path.read_bytes(), payload)
