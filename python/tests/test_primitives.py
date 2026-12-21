"""Deterministic primitive creation through the synchronous/async SDKs."""
from __future__ import annotations

import asyncio
import os
from pathlib import Path
import tempfile
import unittest

from ezee import AsyncClient, Client, EzeeError

ROOT = Path(__file__).resolve().parents[2]
BINARY = os.environ.get("EZEE_BINARY", str(ROOT / "target/debug/ezee.exe"))


class PrimitiveTests(unittest.TestCase):
    def test_primitives_have_expected_topology_uv_and_undo(self):
        with tempfile.TemporaryDirectory() as folder, Client(BINARY) as app:
            plane = app.create_plane("Grid", width=4, length=2,
                                     segments_x=2, segments_y=1)
            cylinder = app.create_cylinder("Cylinder", radius=1, depth=2,
                                           segments=12, height_segments=2)
            sphere = app.create_uv_sphere("Sphere", radius=1, segments=12, rings=6)
            self.assertEqual((plane.id, cylinder.id, sphere.id), (1, 2, 3))
            for handle in (plane, cylinder, sphere):
                data = handle.inspect()
                self.assertTrue(data["mesh"]["uv0"])
                self.assertGreater(len(data["mesh"]["faces"]), 0)
            self.assertEqual(len(app.inspect()["objects"]), 3)
            app.undo()
            self.assertEqual(len(app.inspect()["objects"]), 2)
            app.redo()
            path = Path(folder) / "primitives.ezee"
            app.save(path)
            with Client(BINARY, project=path) as reopened:
                self.assertEqual(reopened.inspect()["digest"], app.inspect()["digest"])

    def test_invalid_dimensions_leave_revision_unchanged(self):
        with Client(BINARY) as app:
            before = app.inspect()
            for callback in (
                lambda: app.create_plane(width=0),
                lambda: app.create_cylinder(segments=2),
                lambda: app.create_uv_sphere(rings=1),
            ):
                with self.assertRaises(EzeeError):
                    callback()
                self.assertEqual(app.inspect(), before)

    def test_async_helpers(self):
        async def run() -> None:
            async with AsyncClient(binary=BINARY) as app:
                plane = await app.create_plane("Async plane")
                cylinder = await app.create_cylinder("Async cylinder", segments=8)
                sphere = await app.create_uv_sphere("Async sphere", segments=8, rings=4)
                self.assertEqual([plane.id, cylinder.id, sphere.id], [1, 2, 3])

        asyncio.run(run())


if __name__ == "__main__":
    unittest.main()
