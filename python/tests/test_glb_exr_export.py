"""Real-service GLB export and independently inspected scene-linear EXR output."""
from __future__ import annotations

import asyncio
import base64
import json
import math
import os
from pathlib import Path
import struct
import subprocess
import tempfile
import unittest
import zlib

from jsonschema import Draft7Validator
from ezee import AsyncClient, Client, EzeeError
from ezee.mcp import Server

ROOT = Path(__file__).resolve().parents[2]
BINARY = os.environ.get("EZEE_BINARY", str(ROOT / "target/debug" /
    ("ezee.exe" if os.name == "nt" else "ezee")))


def inspect_glb(path):
    data = Path(path).read_bytes()
    magic, version, length = struct.unpack_from("<4sII", data)
    assert (magic, version, length) == (b"glTF", 2, len(data))
    json_length, kind = struct.unpack_from("<I4s", data, 12)
    assert kind == b"JSON" and json_length % 4 == 0
    json_bytes = data[20:20 + json_length]
    text = json_bytes.decode("utf-8")
    root, end = json.JSONDecoder().raw_decode(text)
    assert set(text[end:]) <= {" "}
    offset = 20 + json_length
    bin_length, kind = struct.unpack_from("<I4s", data, offset)
    assert kind == b"BIN\0" and bin_length % 4 == 0
    assert offset + 8 + bin_length == len(data)
    declared = root["buffers"][0]["byteLength"]
    binary = data[offset + 8:]
    assert "uri" not in root["buffers"][0]
    assert 0 <= bin_length - declared <= 3 and set(binary[declared:]) <= {0}
    for view in root["bufferViews"]:
        assert view["buffer"] == 0 and view.get("byteOffset", 0) % 4 == 0
        assert view.get("byteOffset", 0) + view["byteLength"] <= declared
    return root, binary[:declared]


def inspect_exr(path):
    """Parse OpenEXR headers and lossless ZIP scanlines without an EXR library."""
    data = Path(path).read_bytes()
    magic, version = struct.unpack_from("<II", data)
    assert magic == 20000630 and version & 255 == 2
    assert version & (0x200 | 0x800 | 0x1000) == 0, "single scanline part required"
    offset, attributes = 8, {}
    while data[offset] != 0:
        stop = data.index(0, offset)
        name = data[offset:stop].decode("ascii")
        offset = stop + 1
        stop = data.index(0, offset)
        kind = data[offset:stop].decode("ascii")
        offset = stop + 1
        length = struct.unpack_from("<I", data, offset)[0]
        offset += 4
        attributes[name] = (kind, data[offset:offset + length])
        offset += length
    offset += 1
    kind, channel_bytes = attributes["channels"]
    assert kind == "chlist"
    channels, cursor = [], 0
    while channel_bytes[cursor] != 0:
        stop = channel_bytes.index(0, cursor)
        name = channel_bytes[cursor:stop].decode("ascii")
        pixel_type, linear, x_sampling, y_sampling = struct.unpack_from("<iB3xii", channel_bytes, stop + 1)
        assert pixel_type == 2 and x_sampling == y_sampling == 1, "full-resolution FLOAT channels"
        channels.append(name)
        cursor = stop + 17
    assert sorted(channels) == ["B", "G", "R"]
    assert attributes["dataWindow"][0] == "box2i"
    x_min, y_min, x_max, y_max = struct.unpack("<4i", attributes["dataWindow"][1])
    width, height = x_max - x_min + 1, y_max - y_min + 1
    assert (x_min, y_min) == (0, 0)
    assert attributes["chromaticities"][0] == "chromaticities"
    chromaticities = struct.unpack("<8f", attributes["chromaticities"][1])
    for actual, expected in zip(chromaticities, [.64, .33, .30, .60, .15, .06, .3127, .3290]):
        assert abs(actual - expected) < 1e-6
    text = {name: payload.decode("utf-8") for name, (kind, payload) in attributes.items() if kind == "string"}
    assert text["ezeeColorSpace"] == "scene_linear_srgb"
    assert text["ezeeAlphaPolicy"] == "none_opaque_composited"
    assert text["ezeeDigestEncoding"] == "row_major_rgb_f32_le"
    assert len(text["ezeePixelDigest"]) == 64
    compression = attributes["compression"][1][0]
    assert compression in [0, 2, 3], f"expected no/ZIP compression, got {compression}"
    lines_per_block = 16 if compression == 3 else 1
    block_count = (height + lines_per_block - 1) // lines_per_block
    offsets = struct.unpack_from(f"<{block_count}Q", data, offset)
    samples = [None] * (width * height * 3)
    for block_offset in offsets:
        y, packed_length = struct.unpack_from("<iI", data, block_offset)
        rows = min(lines_per_block, height - y)
        expected_length = rows * width * 3 * 4
        packed = data[block_offset + 8:block_offset + 8 + packed_length]
        if compression == 0 or packed_length == expected_length:
            raw = packed
        else:
            reordered = bytearray(zlib.decompress(packed))
            assert len(reordered) == expected_length
            for index in range(1, len(reordered)):
                reordered[index] = (reordered[index - 1] + reordered[index] - 128) & 255
            first_half = (len(reordered) + 1) // 2
            raw = bytearray(len(reordered))
            raw[0::2], raw[1::2] = reordered[:first_half], reordered[first_half:]
        assert len(raw) == expected_length
        cursor = 0
        for row in range(y, y + rows):
            for channel in channels:
                values = struct.unpack_from(f"<{width}f", raw, cursor)
                cursor += width * 4
                component = "RGB".index(channel)
                for x, value in enumerate(values):
                    assert math.isfinite(value) and value >= 0
                    samples[(row * width + x) * 3 + component] = value
    assert all(value is not None for value in samples)
    return {"width": width, "height": height, "channels": channels,
            "chromaticities": list(chromaticities), "pixel_digest": text["ezeePixelDigest"],
            "max_radiance": max(samples), "pixels": samples}


def settings(width=24, height=16):
    return {"width": width, "height": height, "samples": 1, "max_bounces": 0, "seed": 41}


def create_scene(app):
    cube = app.create_cube("Linear export cube")
    app.create_material({"name": "HDR emission", "base_color": [.1, .2, .4, 1],
                         "metallic": 0, "roughness": .5,
                         "emission_color": [1, 1 / 3, 1 / 12], "emission_strength": 6})
    app.assign_material(cube, "HDR emission")
    return cube


class GlbExrExportTests(unittest.TestCase):
    def assert_linear_metadata(self, path, metadata):
        inspected = inspect_exr(path)
        self.assertEqual(metadata["format"], "exr")
        self.assertEqual(metadata["color_space"], "scene_linear_srgb")
        self.assertEqual(metadata["channels"], "RGB")
        self.assertEqual(metadata["sample_type"], "float32")
        self.assertEqual(metadata["alpha"], "none_opaque_composited")
        self.assertEqual(metadata["digest_encoding"], "row_major_rgb_f32_le")
        self.assertEqual(metadata["digest"], inspected["pixel_digest"])
        self.assertEqual([metadata["width"], metadata["height"]], [inspected["width"], inspected["height"]])
        return inspected

    def test_glb_sync_binary_framing_reimport_and_export_failure_preserve_history(self):
        with tempfile.TemporaryDirectory() as folder, Client(BINARY) as app:
            create_scene(app)
            before, log = app.inspect(), app.command_log()
            glb, gltf = Path(folder) / "model.GLB", Path(folder) / "model.gltf"
            report = app.export_gltf(glb)
            root, binary = inspect_glb(glb)
            self.assertEqual(report["mesh_count"], 1)
            self.assertTrue(binary)
            self.assertEqual(root["asset"]["version"], "2.0")
            app.export_gltf(gltf)
            json_root = json.loads(gltf.read_text())
            self.assertEqual(binary, base64.b64decode(json_root["buffers"][0]["uri"].split(",")[1]))
            with Client(BINARY) as json_app, Client(BINARY) as binary_app:
                json_app.import_gltf(gltf)
                binary_app.import_gltf(glb)
                self.assertEqual(json_app.object(1), binary_app.object(1))
            protected = Path(folder) / "invalid.extension"
            protected.write_bytes(b"keep")
            with self.assertRaises(EzeeError):
                app.export_gltf(protected)
            self.assertEqual(protected.read_bytes(), b"keep")
            self.assertEqual(app.inspect(), before)
            self.assertEqual(app.command_log(), log)

    def test_exr_still_is_unclipped_linear_float_and_keeps_settings_history_and_legacy_png(self):
        with tempfile.TemporaryDirectory() as folder, Client(BINARY) as app:
            create_scene(app)
            before, log = app.inspect(), app.command_log()
            path = Path(folder) / "linear.EXR"
            metadata = app.render(path, settings=settings(), frame=3)
            inspected = self.assert_linear_metadata(path, metadata)
            self.assertGreater(inspected["max_radiance"], 1, "HDR output must not be tone mapped/clamped")
            self.assertEqual(metadata["frame"], 3)
            first_bytes = path.read_bytes()
            with self.assertRaises(EzeeError):
                app.render(path, settings=settings())
            self.assertEqual(path.read_bytes(), first_bytes)
            repeat = app.render(path, settings=settings(), frame=3, overwrite=True)
            self.assertEqual(repeat["digest"], metadata["digest"])
            png = app.render(Path(folder) / "display.png", settings=settings(), frame=3)
            self.assertNotIn("color_space", png)
            self.assertNotIn("format", png)
            self.assertNotEqual(png["digest"], metadata["digest"])
            self.assertEqual(app.inspect(), before)
            self.assertEqual(app.command_log(), log)

    def test_exr_sync_range_jobs_cancel_and_protected_outputs(self):
        with tempfile.TemporaryDirectory() as folder, Client(BINARY) as app:
            create_scene(app)
            before, log = app.inspect(), app.command_log()
            directory = Path(folder) / "range"
            rows = app.render_range(directory, start=1, end=2, settings=settings(), format="exr")["frames"]
            self.assertEqual([row["frame"] for row in rows], [1, 2])
            for index, row in enumerate(rows):
                self.assert_linear_metadata(directory / f"frame_{index:06}.exr", row)
            protected = (directory / "frame_000000.exr").read_bytes()
            with self.assertRaises(EzeeError):
                app.render_range(directory, start=1, end=2, settings=settings(), format="exr")
            self.assertEqual((directory / "frame_000000.exr").read_bytes(), protected)
            started = app.render_start(Path(folder) / "job.exr", settings=settings())
            complete = app.wait_render(started["job_id"], timeout=30, poll_interval=.001)
            self.assertEqual(complete["state"], "completed")
            self.assert_linear_metadata(Path(folder) / "job.exr", complete["result"])
            started = app.render_range_start(Path(folder) / "job-range", start=0, end=1,
                                               settings=settings(), format="exr")
            complete = app.wait_render(started["job_id"], timeout=30, poll_interval=.001)
            self.assertEqual(complete["state"], "completed")
            self.assertEqual(complete["completed_frames"], 2)
            for row in complete["result"]["frames"]:
                self.assert_linear_metadata(row["path"], row)
            cancel_target = Path(folder) / "cancel.exr"
            cancel_target.write_bytes(b"protected existing destination")
            started = app.render_start(cancel_target, overwrite=True, settings={
                "width": 1024, "height": 1024, "samples": 256, "max_bounces": 1})
            app.cancel_render(started["job_id"])
            cancelled = app.wait_render(started["job_id"], timeout=30, poll_interval=.001)
            self.assertEqual(cancelled["state"], "cancelled")
            self.assertEqual(cancel_target.read_bytes(), b"protected existing destination")
            for format in ["jpg", "EXR", ""]:
                with self.assertRaises(EzeeError):
                    app.render_range(Path(folder) / "invalid", start=0, end=0, settings=settings(), format=format)
            self.assertEqual(app.inspect(), before)
            self.assertEqual(app.command_log(), log)

    def test_cli_glb_exr_still_range_and_overwrite_policy(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            project = folder / "scene.ezee"
            with Client(BINARY) as app:
                create_scene(app)
                app.set_render_settings(settings())
                app.save(project)
            saved = project.read_bytes()
            def run(*args):
                return subprocess.run([BINARY, *map(str, args)], capture_output=True, text=True, timeout=30)
            glb = folder / "cli.glb"
            self.assertEqual(run("export-gltf", project, glb).returncode, 0)
            inspect_glb(glb)
            exr = folder / "cli.exr"
            result = run("render", project, exr, "--frame", 2)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assert_linear_metadata(exr, json.loads(result.stdout))
            self.assertNotEqual(run("render", project, exr).returncode, 0)
            frames = folder / "cli-range"
            result = run("render-range", project, frames, "--start", 0, "--end", 1, "--format", "exr")
            self.assertEqual(result.returncode, 0, result.stderr)
            for row in json.loads(result.stdout):
                self.assert_linear_metadata(row["path"], row)
            self.assertEqual(project.read_bytes(), saved)

    def test_async_glb_export_and_exr_still_range_and_job_helpers(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            async def run():
                async with AsyncClient(BINARY) as app:
                    await app.create_cube("Async outputs")
                    before = await app.inspect()
                    await app.export_gltf(folder / "async.glb")
                    inspect_glb(folder / "async.glb")
                    metadata = await app.render(folder / "async.exr", settings=settings())
                    self.assert_linear_metadata(folder / "async.exr", metadata)
                    result = await app.render_range(folder / "async-range", start=0, end=0,
                                                    settings=settings(), format="exr")
                    self.assert_linear_metadata(result["frames"][0]["path"], result["frames"][0])
                    job = await app.render_range_start(folder / "async-job-range", start=0, end=1,
                                                       settings=settings(), format="exr")
                    status = await job.wait(timeout=30, poll_interval=.001)
                    self.assertEqual(status["state"], "completed")
                    for row in status["result"]["frames"]:
                        self.assert_linear_metadata(row["path"], row)
                    self.assertEqual(await app.inspect(), before)
            asyncio.run(run())

    def test_mcp_glb_and_exr_include_image_returns_metadata_and_explicit_omission(self):
        with tempfile.TemporaryDirectory() as folder, Client(BINARY) as app:
            create_scene(app)
            before, log = app.inspect(), app.command_log()
            server = Server(app)
            tools = {tool["name"]: tool for tool in server.tools}
            def call(name, arguments):
                Draft7Validator(tools[name]["inputSchema"]).validate(arguments)
                result = server.handle({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                    "params": {"name": name, "arguments": arguments}})["result"]
                self.assertFalse(result["isError"], result)
                Draft7Validator(tools[name]["outputSchema"]).validate(result["structuredContent"])
                return result
            path = Path(folder) / "mcp.glb"
            call("ezee_export_gltf", {"path": str(path)})
            inspect_glb(path)
            exr = Path(folder) / "mcp.exr"
            result = call("ezee_render", {"path": str(exr), "settings": settings(), "include_image": True})
            self.assert_linear_metadata(exr, result["structuredContent"])
            self.assertFalse(any(block["type"] == "image" for block in result["content"]))
            self.assertTrue(any("inline image omitted" in block.get("text", "") and "EXR" in block["text"]
                                for block in result["content"]))
            result = call("ezee_render_range", {"output_dir": str(Path(folder) / "mcp-range"),
                "start": 0, "end": 0, "settings": settings(), "format": "exr"})
            for row in result["structuredContent"]["frames"]:
                self.assert_linear_metadata(row["path"], row)
            self.assertEqual(app.inspect(), before)
            self.assertEqual(app.command_log(), log)


if __name__ == "__main__":
    unittest.main()
