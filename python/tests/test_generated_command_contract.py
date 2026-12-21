"""Generated MCP command-tool contract stays aligned with Rust wire schemas."""

import json
import os
from pathlib import Path
import subprocess
import unittest

from jsonschema import Draft7Validator

from ezee import Client
from ezee.command_contract import COMMAND_TOOL_CONTRACT
from ezee.mcp import Server


ROOT = Path(__file__).resolve().parents[2]
BINARY = os.environ.get(
    "EZEE_BINARY",
    str(ROOT / "target/debug" / ("ezee.exe" if os.name == "nt" else "ezee")),
)


class GeneratedCommandContractTests(unittest.TestCase):
    def test_generated_contract_is_a_valid_complete_batch_schema(self):
        Draft7Validator.check_schema(COMMAND_TOOL_CONTRACT["inputSchema"])
        Draft7Validator.check_schema(COMMAND_TOOL_CONTRACT["outputSchema"])
        self.assertEqual(COMMAND_TOOL_CONTRACT["name"], "ezee_execute")
        self.assertGreater(
            len(COMMAND_TOOL_CONTRACT["inputSchema"]["properties"]["commands"]["items"]["oneOf"]),
            0,
        )
        self.assertGreater(len(COMMAND_TOOL_CONTRACT["inputSchema"]["definitions"]), 0)

    def test_generated_contract_matches_runtime_protocol_and_mcp_tool(self):
        response = subprocess.run(
            [BINARY, "schema"], check=True, capture_output=True, text=True, encoding="utf-8"
        )
        protocol = json.loads(response.stdout)["result"]
        runtime_command = dict(protocol["command_schema"])
        definitions = runtime_command.pop("definitions")
        runtime_command.pop("$schema", None)
        generated_input = COMMAND_TOOL_CONTRACT["inputSchema"]
        self.assertEqual(
            generated_input["properties"]["commands"]["items"], runtime_command
        )
        self.assertEqual(generated_input["definitions"], definitions)
        self.assertEqual(COMMAND_TOOL_CONTRACT["outputSchema"], protocol["execution_schema"])

        with Client(BINARY) as app:
            tool = next(tool for tool in Server(app).tools if tool["name"] == "ezee_execute")
        self.assertEqual(tool["inputSchema"], generated_input)
        self.assertEqual(tool["outputSchema"], COMMAND_TOOL_CONTRACT["outputSchema"])


if __name__ == "__main__":
    unittest.main()
