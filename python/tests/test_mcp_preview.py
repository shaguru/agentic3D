import base64
import copy
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from jsonschema import Draft7Validator

from ezee import Client
from ezee.mcp import Server

ROOT = Path(__file__).resolve().parents[2]
BINARY = os.environ.get("EZEE_BINARY", str(ROOT / "target" / "debug" /
                       ("ezee.exe" if os.name == "nt" else "ezee")))


class MCPPreviewTests(unittest.TestCase):
    def test_opt_in_png_matches_artifact_and_preserves_metadata(self):
        with tempfile.TemporaryDirectory() as directory, Client(BINARY) as app:
            app.create_cube("Inline preview")
            server = Server(app)
            tool = next(tool for tool in server.tools if tool["name"] == "ezee_render")
            before = app.inspect()
            for index, include in enumerate((None, False, True)):
                path = Path(directory) / f"preview-{index}.png"
                arguments = {"path": str(path), "settings": {
                    "width": 24, "height": 16, "samples": 1, "max_bounces": 0,
                }}
                if include is not None:
                    arguments["include_image"] = include
                original = copy.deepcopy(arguments)
                response = server.handle({"jsonrpc": "2.0", "id": index,
                    "method": "tools/call", "params": {
                        "name": "ezee_render", "arguments": arguments,
                    }})["result"]
                self.assertFalse(response["isError"], response)
                self.assertEqual(arguments, original)
                metadata = response["structuredContent"]
                Draft7Validator(tool["outputSchema"]).validate(metadata)
                self.assertEqual(metadata["path"], str(path))
                images = [item for item in response["content"] if item["type"] == "image"]
                self.assertEqual(len(images), 1 if include else 0)
                if images:
                    self.assertEqual(images[0]["mimeType"], "image/png")
                    self.assertEqual(base64.b64decode(images[0]["data"]), path.read_bytes())
            self.assertEqual(app.inspect(), before)

    def test_invalid_flag_does_not_render_or_write(self):
        with tempfile.TemporaryDirectory() as directory, Client(BINARY) as app:
            server = Server(app)
            path = Path(directory) / "invalid.png"
            response = server.handle({"jsonrpc": "2.0", "id": 1,
                "method": "tools/call", "params": {"name": "ezee_render", "arguments": {
                    "path": str(path), "include_image": "true",
                }}})["result"]
            self.assertTrue(response["isError"])
            self.assertIn("must be a boolean", response["content"][0]["text"])
            self.assertFalse(path.exists())

    def test_preview_failure_retains_successful_render_metadata(self):
        with tempfile.TemporaryDirectory() as directory, Client(BINARY) as app:
            server = Server(app)
            path = Path(directory) / "bounded.png"
            with patch("ezee.mcp.MAX_PREVIEW_BYTES", 1):
                response = server.handle({"jsonrpc": "2.0", "id": 1,
                    "method": "tools/call", "params": {"name": "ezee_render", "arguments": {
                        "path": str(path), "include_image": True,
                        "settings": {"width": 8, "height": 8, "samples": 1},
                    }}})["result"]
            self.assertFalse(response["isError"])
            self.assertEqual(response["structuredContent"]["width"], 8)
            self.assertEqual(response["content"][1]["type"], "text")
            self.assertIn("inline image omitted", response["content"][1]["text"])
            self.assertTrue(path.exists())
            metadata = response["structuredContent"]
            self.assertEqual(Server.render_preview(metadata, str(path) + "other")["type"], "text")
            metadata["width"] = 99
            self.assertEqual(Server.render_preview(metadata, str(path))["type"], "text")

    def test_tool_descriptions_have_a_bounded_context_budget(self):
        with Client(BINARY) as app:
            tools = Server(app).tools
            for tool in tools:
                self.assertLessEqual(len(tool["description"]), 700, tool["name"])
            self.assertLessEqual(sum(len(tool["description"]) for tool in tools), 10_000)
            execute = next(tool for tool in tools if tool["name"] == "ezee_execute")
            self.assertIn("ezee_commands(name)", execute["description"])
            self.assertIn("outputSchema", execute)


if __name__ == "__main__":
    unittest.main()
