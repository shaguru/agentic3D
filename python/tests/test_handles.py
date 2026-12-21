from __future__ import annotations

import json
from pathlib import Path
import os
import tempfile
import unittest

from ezee import Client, EzeeError, ModifierHandle, ObjectHandle


class HandleTests(unittest.TestCase):
    @property
    def binary(self) -> str:
        return os.environ.get(
            "EZEE_BINARY",
            str(Path(__file__).resolve().parents[2] / "target" / "debug" / "ezee.exe"),
        )

    def test_object_handle_is_live_integer_compatible_and_fluent(self):
        with Client(self.binary) as app:
            cube = app.create_cube("Fluent handle")
            self.assertIsInstance(cube, ObjectHandle)
            self.assertIsInstance(cube, int)
            self.assertEqual(cube.id, 1)
            self.assertEqual(json.loads(json.dumps({"object_id": cube}))["object_id"], 1)
            self.assertEqual(cube.inspect()["id"], cube.id)

            inset = cube.inset([10], 0.15)
            self.assertEqual([face.id for face in inset], [int(face) for face in inset])
            extruded = cube.extrude(inset, 0.2)
            self.assertTrue(extruded)
            self.assertEqual(cube.evaluate()["object_id"], cube.id)

            duplicate = cube.duplicate()
            self.assertIsInstance(duplicate, ObjectHandle)
            self.assertEqual(duplicate.id, 2)
            modifier_cube = app.create_cube("Modifier handle")
            modifier = modifier_cube.add_bevel(0.05, segments=2)
            self.assertIsInstance(modifier, ModifierHandle)
            self.assertEqual(modifier.data()["data"]["id"], modifier.id)
            modifier.move(0)

    def test_handle_rediscovery_and_project_guard(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "handles.ezee"
            other = Path(folder) / "other.ezee"
            with Client(self.binary) as app:
                cube = app.create_cube("Persisted handle")
                app.save(path)
                rediscovered = app.handle(cube.id)
                app.request("project.open", {
                    "project_id": app.project_id,
                    "expected_revision": app.revision,
                    "path": str(path),
                })
                self.assertEqual(rediscovered.inspect()["name"], "Persisted handle")
                with Client(self.binary) as other_app:
                    other_app.create_cube("Other scene", 1.0)
                    other_app.save(other)
                app.request("project.open", {
                    "project_id": app.project_id,
                    "expected_revision": app.revision,
                    "path": str(other),
                })
                with self.assertRaises(EzeeError) as raised:
                    app.object(rediscovered)
                self.assertEqual(raised.exception.code, "stale_handle")
            with Client(self.binary, project=path) as reopened:
                self.assertEqual(reopened.handle(1).inspect()["id"], 1)

    def test_handles_reject_cross_client_writes_before_the_wire(self):
        with Client(self.binary) as first, Client(self.binary) as second:
            cube = first.create_cube("Owner")
            with self.assertRaises(EzeeError) as raised:
                second.object(cube)
            self.assertEqual(raised.exception.code, "handle_owner_mismatch")


if __name__ == "__main__":
    unittest.main()
