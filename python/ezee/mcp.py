"""Minimal MCP stdio adapter for a headless or explicitly connected native document.

Usage: python -m ezee.mcp --binary /absolute/path/to/ezee [--project model.ezee]
       python -m ezee.mcp --bridge /absolute/path/to/agent.json
No output except JSON-RPC is written to stdout.
"""
from __future__ import annotations

import argparse
import base64
import copy
import json
from pathlib import Path
import struct
import sys
from typing import Any

from . import Client, EzeeError
from .action_contract import ACTION_TOOL_CONTRACT
from .command_contract import COMMAND_TOOL_CONTRACT
from .agent_parity_contract import (
    general_boolean_modifier_contract,
    parity_contract_schemas,
    plan_interaction_dispatch,
)
from .qualification_contract import (
    general_boolean_qualification_evidence_contract,
    qualification_evidence_schemas,
)
from .propagation_contract import (
    general_boolean_propagation_envelope_contract,
    propagation_envelope_schemas,
)
from .proof_scope_contract import (
    general_boolean_proof_scope_contract,
    proof_scope_schemas,
)

LATEST_PROTOCOL = "2025-06-18"
PROTOCOLS = {LATEST_PROTOCOL, "2025-03-26", "2024-11-05"}
MAX_PREVIEW_BYTES = 8 * 1024 * 1024
PNG_SIGNATURE = b"\x89PNG\r\n\x1a\n"


class Server:
    def __init__(self, client: Client):
        self.client = client
        description = client.request("protocol.describe")
        self.shared_editor = description.get("editor", {}).get("shared_document", False)
        command_schema = copy.deepcopy(description["command_schema"])
        command_schema.pop("definitions", None)
        command_schema.pop("$schema", None)
        log_schema = copy.deepcopy(description["command_log_schema"])
        guard = {
            "project_id": {"type": "string", "format": "uuid"},
            "expected_revision": {"type": "integer", "minimum": 0},
        }
        self.tools = [
            self.tool("ezee_compatibility", "Read the explicit EZEE application, project-schema, command-registry, command-log, and transport compatibility contract. This is read-only and should be checked before a workflow or journal replay.", {}, [], read_only=True),
            self.tool("ezee_inspect", "Inspect the connected document: project ID, revision, "
                      "objects, mesh statistics, transforms, selection, materials, and digest. "
                      "A native connection also reports editor dirty/draft/dialog state.",
                      {}, [], read_only=True),
            self.tool("ezee_selection_sets", "Read persistent named source-component selections. "
                      "Sets contain stable object-local vertex, edge, or face IDs and are removed "
                      "when topology retires one of their IDs.", {}, [], read_only=True),
            self.tool("ezee_object", "Read full polygon loops, vertex positions, transform, and "
                      "material and typed modifier stack for an object. Component IDs are scoped to this object. "
                      "Use ezee_edges to discover canonical endpoint references.",
                      {"object_id": {"type": "integer", "minimum": 1}}, ["object_id"], read_only=True),
            self.tool("ezee_execute", "Execute typed commands atomically as one undo step. "
                      "Inspect first for project_id/revision; discover a command's contract with "
                      "ezee_commands(name). Use stable source IDs and returned topology mappings. "
                      "Distances are meters, rotations XYZ degrees. dry_run validates without "
                      "committing. Failed commands and stale revisions leave the scene unchanged. "
                      "Bevel supports width, segments 1-16, profile .05-.95, and either an "
                      "edge_mask or vertex_mask; modifier.add_bevel stores the mask on its input "
                      "mesh. Use ezee_evaluate for evaluated geometry and ezee_render for a preview.",
                      {**guard, "commands": {"type": "array", "minItems": 1, "items": command_schema},
                       "dry_run": {"type": "boolean", "default": False}},
                      ["project_id", "expected_revision", "commands"]),
            self.tool("ezee_undo", "Undo one transaction; requires current project ID and revision.",
                      guard, list(guard)),
            self.tool("ezee_redo", "Redo one transaction; requires current project ID and revision.",
                      guard, list(guard)),
            self.tool("ezee_save", "Save the connected document to an absolute local .ezee path. "
                      "An existing project gets a .bak backup. An attached native editor follows the saved path. "
                      "Native pending drafts/dialogs reject writes with ui_busy.",
                      {**guard, "path": {"type": "string", "minLength": 1}}, [*guard, "path"]),
            self.tool("ezee_open", "Replace the connected document with a local .ezee project. "
                      "Save unsaved work first; a dirty native document rejects with document_dirty. "
                      "Returns the new project ID and revision.",
                      {**guard, "path": {"type": "string", "minLength": 1}}, [*guard, "path"]),
        ]
        # The command batch input and execution result are generated from the
        # Rust protocol schema.  Keep the runtime protocol call below for
        # compatibility with older binaries, but publish the checked-in
        # contract so MCP clients see the same shape as generated Python and
        # CLI discovery before a command is executed.
        execute_tool = next(tool for tool in self.tools if tool["name"] == "ezee_execute")
        execute_tool["inputSchema"] = copy.deepcopy(COMMAND_TOOL_CONTRACT["inputSchema"])

        # Result contracts come from the same Rust schemas as the command
        # registry.  MCP clients can validate structuredContent without
        # reverse-engineering the prose description or a particular command.
        def output_schema(name: str, schema: dict[str, Any]) -> None:
            next(tool for tool in self.tools if tool["name"] == name)["outputSchema"] = copy.deepcopy(schema)

        output_schema("ezee_execute", COMMAND_TOOL_CONTRACT["outputSchema"])
        output_schema("ezee_undo", {
            "type": "object",
            "properties": {
                "label": {"type": ["string", "null"]},
                "revision": {"type": "integer", "minimum": 0},
                "digest": {"type": "string", "pattern": "^[0-9a-f]{64}$"},
            },
            "required": ["label", "revision", "digest"],
            "additionalProperties": False,
        })
        output_schema("ezee_redo", {
            "type": "object",
            "properties": {
                "label": {"type": ["string", "null"]},
                "revision": {"type": "integer", "minimum": 0},
                "digest": {"type": "string", "pattern": "^[0-9a-f]{64}$"},
            },
            "required": ["label", "revision", "digest"],
            "additionalProperties": False,
        })
        document_result_schema = {
            "type": "object",
            "properties": {
                "project_id": {"type": "string", "format": "uuid"},
                "revision": {"type": "integer", "minimum": 0},
                "path": {"type": "string"},
                "digest": {"type": "string", "pattern": "^[0-9a-f]{64}$"},
            },
            "required": ["project_id", "revision", "path", "digest"],
            "additionalProperties": False,
        }
        output_schema("ezee_save", document_result_schema)
        output_schema("ezee_open", document_result_schema)
        output_schema("ezee_inspect", description["scene_inspect_schema"])
        output_schema("ezee_selection_sets", description["selection_sets_schema"])
        output_schema("ezee_object", description["scene_object_schema"])
        self.tools.append(self.tool(
            "ezee_summary", "Read a compact scene summary with world bounds, mesh totals, "
            "selection counts, and bounded per-object details. Filters accept object IDs, "
            "the active object, hidden objects, source/viewport/render geometry, and an "
            "optional frame. Aggregate bounds and totals cover all matching objects even "
            "when max_objects truncates details. This never moves the playhead or changes history.",
            {}, [], read_only=True,
        ))
        self.tools[-1]["inputSchema"] = copy.deepcopy(description["scene_summary_input_schema"])
        output_schema("ezee_summary", description["scene_summary_schema"])
        self.tools.append(self.tool(
            "ezee_snapshot", "Read a deterministic compact summary plus bounded world-space "
            "wireframes. Vertex tuples are [id,[x,y,z]]; edge tuples reference those IDs. "
            "max_objects/max_vertices/max_edges are global budgets; returned and omitted "
            "counts make truncation explicit. id_space distinguishes editable source IDs "
            "from derived evaluated IDs. Use source geometry for editing handles and "
            "ezee_render for shaded review. This never writes files or changes the document.",
            {}, [], read_only=True,
        ))
        self.tools[-1]["inputSchema"] = copy.deepcopy(description["scene_snapshot_input_schema"])
        output_schema("ezee_snapshot", description["scene_snapshot_schema"])
        self.tools.append(self.tool(
            "ezee_commands", "Discover versioned scene commands, permissions, context, and docs. "
            "Default output is compact; provide name for one command's input/output schemas "
            "or include_schemas=true for generators. Discovery does not edit the document.",
            {"name": {"type": "string"}, "include_schemas": {"type": "boolean", "default": False}},
            [], read_only=True,
        ))
        self.tools.append(self.tool(
            "ezee_actions", "Discover the shared native human-action registry: stable names, labels, "
            "contexts, side-effect classification, result labels, and documentation paths. "
            "Native actions are read-only metadata and execute in the focused editor.",
            {"name": {"type": "string"}}, [], read_only=True,
        ))
        action_tool = copy.deepcopy(ACTION_TOOL_CONTRACT)
        action_tool["inputSchema"]["properties"].update(guard)
        self.tools.append(action_tool)
        self.tools.append(self.tool(
            "ezee_registry", "Discover one combined inventory of scene commands and native editor "
            "actions. Each entry has a stable name, kind, context, side-effect classification, "
            "execution method, and documentation path. Use name for one complete contract or "
            "include_schemas=true when a generator needs every command schema. This is read-only.",
            {"name": {"type": "string"},
             "include_schemas": {"type": "boolean", "default": False}}, [], read_only=True,
        ))
        self.tools.append(self.tool(
            "ezee_command_log", "Read the versioned session command journal. It includes the exact "
            "base snapshot, origin/action metadata, revisions, content digests, allocation-state "
            "digests, undo/redo events, and final state. Use it to explain or reproduce agent work.",
            {}, [], read_only=True,
        ))
        self.tools.append(self.tool(
            "ezee_command_log_save", "Export the connected session journal as an atomic JSON artifact. "
            "The file is refused if it already exists unless overwrite is explicit.",
            {"project_id": {"type": "string", "format": "uuid"},
             "expected_revision": {"type": "integer", "minimum": 0},
             "path": {"type": "string", "minLength": 1},
             "overwrite": {"type": "boolean", "default": False}},
            ["project_id", "expected_revision", "path"], read_only=False,
        ))
        self.tools.append(self.tool(
            "ezee_command_log_replay", "Replay a command journal against an exact fresh base "
            "session. dry_run verifies every event without changing the live document; a mismatch "
            "in versions, revisions, digests, allocation state, or final result fails atomically.",
            {"project_id": {"type": "string", "format": "uuid"},
             "expected_revision": {"type": "integer", "minimum": 0},
             "log": log_schema,
             "dry_run": {"type": "boolean", "default": False}},
            ["project_id", "expected_revision", "log"], read_only=False,
        ))
        self.tools[-1]["inputSchema"] = copy.deepcopy(description["command_log_replay_schema"])
        origin_schema = {"type": "object", "properties": {"client": {"type": "string"},
                         "action": {"type": "string"}}, "required": ["client", "action"],
                         "additionalProperties": False}
        for tool in self.tools:
            if tool["name"] in {"ezee_execute", "ezee_undo", "ezee_redo"}:
                tool["inputSchema"]["properties"]["origin"] = copy.deepcopy(origin_schema)
        self.tools.append(self.tool(
            "ezee_edges", "Read canonical endpoint references and incident face IDs for an "
            "object. Unsplit edges retain their references; rediscover after topology edits.",
            {"object_id": {"type": "integer", "minimum": 1}}, ["object_id"], read_only=True,
        ))
        self.tools.append(self.tool(
            "ezee_diagnostics", "Read-only topology diagnostics with affected component IDs "
            "and repair suggestions. Supply exactly one of object_id or raw mesh. Objects "
            "support source/viewport/render targets; raw meshes require source and no frame. "
            "Distinguishes planar-tool validity from renderable validity. Boundaries, loose "
            "vertices, and non-planar renderable faces are warnings. Evaluated IDs cannot "
            "be used to edit the source cage. Global surface intersections are not checked.",
            {}, [], read_only=True,
        ))
        self.tools[-1]["inputSchema"] = copy.deepcopy(description["mesh_diagnostics_input_schema"])
        self.tools[-1]["outputSchema"] = copy.deepcopy(description["mesh_diagnostics_output_schema"])
        self.tools.append(self.tool(
            "ezee_boolean_preview",
            "Read-only generalized Boolean preflight for two objects. It validates each "
            "source/evaluated mesh through the existing diagnostics path and returns a "
            "revision/digest guard. It never constructs a result, allocates IDs, adds a "
            "modifier, or changes scene history; qualification flags remain false until "
            "the numerical and scene-publication gates are complete.",
            {
                "left_object_id": {"type": "integer", "minimum": 1},
                "right_object_id": {"type": "integer", "minimum": 1},
                "operation": {"type": "string", "enum": ["union", "intersection", "difference"], "default": "union"},
                "target": {"type": "string", "enum": ["source", "viewport", "render"], "default": "source"},
                "frame": {"type": "number", "minimum": 0},
            },
            ["left_object_id", "right_object_id"], read_only=True,
        ))
        self.tools[-1]["outputSchema"] = {
            "type": "object",
            "properties": {
                "operation": {"type": "string", "enum": ["union", "intersection", "difference"]},
                "target_object_id": {"type": "integer", "minimum": 1},
                "operand_object_id": {"type": "integer", "minimum": 1},
                "target": {"type": "string", "enum": ["source", "viewport", "render"]},
                "frame": {"type": ["number", "null"], "minimum": 0},
                "status": {"const": "diagnostic_only"},
                "stable": {"type": "boolean"},
                "scene": {"type": "object", "additionalProperties": True},
                "qualified": {"const": False},
                "output_geometry_qualified": {"const": False},
                "propagated_error_certified": {"const": False},
                "sources": {"type": "object", "required": ["left", "right"], "additionalProperties": True},
                "limitations": {"type": "array", "items": {"type": "string"}, "minItems": 1},
            },
            "required": ["operation", "target_object_id", "operand_object_id", "target", "frame", "status", "stable", "scene", "qualified", "output_geometry_qualified", "propagated_error_certified", "sources", "limitations"],
            "additionalProperties": False,
        }
        self.tools.append(self.tool(
            "ezee_boolean_contract",
            "Read the generalized Boolean preview contract before selecting scene objects. "
            "This metadata-only tool lists supported operations, targets, scene guards, "
            "false qualification flags, and side-effect guarantees without reading or "
            "changing the connected document.",
            {}, [], read_only=True,
        ))
        self.tools[-1]["outputSchema"] = {
            "type": "object",
            "properties": {
                "name": {"const": "general_boolean_preview"},
                "contract_version": {"const": 2},
                "status": {"const": "diagnostic_only"},
                "read_only": {"const": True},
                "operations": {"type": "array", "items": {"type": "string"}, "minItems": 3},
                "targets": {"type": "array", "items": {"type": "string"}, "minItems": 3},
                "required_inputs": {"type": "array", "items": {"type": "string"}},
                "optional_inputs": {"type": "array", "items": {"type": "string"}},
                "scene_guards": {"type": "array", "items": {"type": "string"}, "minItems": 3},
                "qualification": {"type": "object", "additionalProperties": {"const": False}},
                "required_gates": {
                    "type": "array",
                    "items": {"type": "string", "minLength": 1},
                    "minItems": 1,
                },
                "dependency_identity": {
                    "type": "object",
                    "properties": {
                        "kind": {"const": "canonical_transitive_closure"},
                        "cache_key_fields": {
                            "type": "array",
                            "items": {"type": "string", "minLength": 1},
                            "minItems": 1,
                        },
                        "read_only": {"const": True},
                    },
                    "required": ["kind", "cache_key_fields", "read_only"],
                    "additionalProperties": False,
                },
                "modifier_schema": {
                    "type": "object",
                    "properties": {
                        "version": {"const": 1},
                        "available": {"const": False},
                        "request_fields": {
                            "type": "array",
                            "items": {"type": "string", "minLength": 1},
                            "minItems": 1,
                        },
                        "required_gates": {
                            "type": "array",
                            "items": {"type": "string", "minLength": 1},
                            "minItems": 1,
                        },
                    },
                    "required": ["version", "available", "request_fields", "required_gates"],
                    "additionalProperties": False,
                },
                "apply_plan": {
                    "type": "object",
                    "properties": {
                        "version": {"const": 1},
                        "available": {"const": False},
                        "guard_fields": {
                            "type": "array",
                            "items": {"type": "string", "minLength": 1},
                            "minItems": 1,
                        },
                        "required_gates": {
                            "type": "array",
                            "items": {"type": "string", "minLength": 1},
                            "minItems": 1,
                        },
                    },
                    "required": ["version", "available", "guard_fields", "required_gates"],
                    "additionalProperties": False,
                },
                "capabilities": {
                    "type": "object",
                    "properties": {
                        "preview": {
                            "type": "object",
                            "properties": {
                                "available": {"const": True},
                                "read_only": {"const": True},
                                "status": {"const": "diagnostic_only"},
                            },
                            "required": ["available", "read_only", "status"],
                            "additionalProperties": False,
                        },
                        "modifier": {
                            "type": "object",
                            "properties": {
                                "available": {"const": False},
                                "reason": {"type": "string", "minLength": 1},
                            },
                            "required": ["available", "reason"],
                            "additionalProperties": False,
                        },
                        "apply": {
                            "type": "object",
                            "properties": {
                                "available": {"const": False},
                                "reason": {"type": "string", "minLength": 1},
                            },
                            "required": ["available", "reason"],
                            "additionalProperties": False,
                        },
                    },
                    "required": ["preview", "modifier", "apply"],
                    "additionalProperties": False,
                },
                "effects": {"type": "object", "additionalProperties": {"const": False}},
                "limitations": {"type": "array", "items": {"type": "string"}, "minItems": 1},
            },
            "required": [
                "name", "contract_version", "status", "read_only", "operations", "targets",
                "required_inputs", "optional_inputs", "scene_guards",
                "qualification", "required_gates", "dependency_identity",
                "modifier_schema", "apply_plan", "capabilities", "effects",
                "limitations",
            ],
            "additionalProperties": False,
        }
        self.tools.append(self.tool(
            "ezee_boolean_apply_preflight",
            "Read-only, dry-run-only generalized Boolean Apply gate report. It validates the "
            "requested preview and revision guard, then reports why transactional Apply is "
            "currently unavailable. It never constructs writable geometry, allocates IDs, "
            "adds a modifier, changes history, or commits the document.",
            {
                "left_object_id": {"type": "integer", "minimum": 1},
                "right_object_id": {"type": "integer", "minimum": 1},
                "operation": {"type": "string", "enum": ["union", "intersection", "difference"], "default": "union"},
                "target": {"type": "string", "enum": ["source", "viewport", "render"], "default": "source"},
                "frame": {"type": "number", "minimum": 0},
                "expected_revision": {"type": "integer", "minimum": 0},
                "expected_digest": {"type": "string", "minLength": 1},
                "dry_run": {"const": True, "default": True},
            },
            ["left_object_id", "right_object_id"], read_only=True,
        ))
        self.tools[-1]["outputSchema"] = {
            "type": "object",
            "properties": {
                "name": {"const": "general_boolean_apply_preflight"},
                "status": {"const": "unavailable"},
                "diagnostic_only": {"const": True},
                "dry_run": {"const": True},
                "can_apply": {"const": False},
                "reason": {"type": "string", "minLength": 1},
                "operation": {"type": "string", "enum": ["union", "intersection", "difference"]},
                "target_object_id": {"type": "integer", "minimum": 1},
                "operand_object_id": {"type": "integer", "minimum": 1},
                "target": {"type": "string", "enum": ["source", "viewport", "render"]},
                "frame": {"type": ["number", "null"], "minimum": 0},
                "expected_revision": {"type": ["integer", "null"], "minimum": 0},
                "expected_digest": {"type": ["string", "null"], "minLength": 1},
                "stable": {"type": "boolean"},
                "scene": {"type": "object", "additionalProperties": True},
                "preview": {"type": ["object", "null"], "additionalProperties": True},
                "required_gates": {"type": "array", "items": {"type": "string", "minLength": 1}, "minItems": 1},
                "gates": {
                    "type": "object",
                    "minProperties": 1,
                    "additionalProperties": {
                        "type": "object",
                        "properties": {
                            "satisfied": {"const": False},
                            "reason": {"type": "string", "minLength": 1},
                        },
                        "required": ["satisfied", "reason"],
                        "additionalProperties": False,
                    },
                },
                "mutation_guards": {
                    "type": "object",
                    "properties": {
                        guard: {
                            "type": "object",
                            "properties": {
                                "satisfied": {"type": "boolean"},
                                "reason": {"type": "string", "minLength": 1},
                            },
                            "required": ["satisfied", "reason"],
                            "additionalProperties": False,
                        }
                        for guard in [
                            "project_identity", "revision", "digest",
                            "allocator_watermark", "history",
                        ]
                    },
                    "required": [
                        "project_identity", "revision", "digest",
                        "allocator_watermark", "history",
                    ],
                    "additionalProperties": False,
                },
                "candidate_guards": {
                    "type": "object",
                    "properties": {
                        guard: {
                            "type": "object",
                            "properties": {
                                "satisfied": {"const": False},
                                "reason": {"type": "string", "minLength": 1},
                            },
                            "required": ["satisfied", "reason"],
                            "additionalProperties": False,
                        }
                        for guard in [
                            "source_digests", "candidate_mesh_digest", "result_digest",
                            "output_audit_digest", "represented_solid_digest",
                            "allocator_range", "geometry_budget",
                        ]
                    },
                    "required": [
                        "source_digests", "candidate_mesh_digest", "result_digest",
                        "output_audit_digest", "represented_solid_digest",
                        "allocator_range", "geometry_budget",
                    ],
                    "additionalProperties": False,
                },
                "effects": {
                    "type": "object",
                    "properties": {
                        "constructs_geometry": {"const": False},
                        "allocates_ids": {"const": False},
                        "adds_modifier": {"const": False},
                        "changes_history": {"const": False},
                    },
                    "required": ["constructs_geometry", "allocates_ids", "adds_modifier", "changes_history"],
                    "additionalProperties": False,
                },
                "limitations": {"type": "array", "items": {"type": "string"}, "minItems": 1},
            },
            "required": [
                "name", "status", "diagnostic_only", "dry_run", "can_apply", "reason",
                "operation", "target_object_id", "operand_object_id", "target", "frame",
                "expected_revision", "expected_digest", "stable", "scene", "preview", "required_gates", "gates", "mutation_guards",
                "candidate_guards", "effects", "limitations",
            ],
            "additionalProperties": False,
        }
        # Agent parity is a metadata-only discovery surface.  Keep its input
        # and output schemas in the same module used by synchronous and async
        # Python callers so MCP clients cannot drift from the public contract.
        parity_schemas = parity_contract_schemas()
        modifier_schema = copy.deepcopy(parity_schemas["general_boolean_modifier"])
        dispatch_schema = copy.deepcopy(parity_schemas["interaction_dispatch"])
        self.tools.append(self.tool(
            "ezee_boolean_modifier_contract",
            "Canonicalize a persisted generalized Boolean modifier for agents. "
            "This validates schema aliases and reports unavailable qualification "
            "gates without evaluating, publishing, or mutating scene geometry.",
            {"modifier": modifier_schema}, ["modifier"], read_only=True,
        ))
        self.tools[-1]["outputSchema"] = {
            "type": "object",
            "properties": {
                "version": {"const": 1},
                "status": {"const": "diagnostic_only"},
                "modifier": {"type": "object", "additionalProperties": True},
                "binding": {"type": "object", "additionalProperties": True},
                "diagnostic_only": {"const": True},
                "evaluation_available": {"const": False},
                "publication_available": {"const": False},
                "mutation_available": {"const": False},
                "unavailable_gates": {
                    "type": "array", "items": {"type": "string"}, "minItems": 1,
                },
            },
            "required": [
                "version", "status", "modifier", "binding", "diagnostic_only",
                "evaluation_available", "publication_available", "mutation_available",
                "unavailable_gates",
            ],
            "additionalProperties": False,
        }
        self.tools.append(self.tool(
            "ezee_interaction_dispatch",
            "Resolve a familiar 3ds Max, Blender, or Maya command alias or hotkey "
            "to a deterministic agent plan. The result is descriptive only; it "
            "never dispatches commands or changes the document.",
            dispatch_schema["properties"], ["profile", "intent"], read_only=True,
        ))
        self.tools[-1]["outputSchema"] = {
            "type": "object",
            "properties": {
                "version": {"const": 1},
                "profile": {"type": "string", "enum": ["3ds_max", "blender", "maya"]},
                "intent": {"type": "string", "enum": ["preview", "apply", "reset", "cancel"]},
                "command": {"type": "string", "minLength": 1},
                "agent_invocation": {"type": "string", "minLength": 1},
                "input_kind": {"type": "string", "minLength": 1},
                "input_value": {"type": "string", "minLength": 1},
                "descriptor_kind": {"type": "string", "minLength": 1},
                "read_only": {"type": "boolean"},
                "execution_available": {"const": False},
                "mutation_available": {"const": False},
                "unavailable_reasons": {
                    "type": "array", "items": {"type": "string"}, "minItems": 1,
                },
            },
            "required": [
                "version", "profile", "intent", "command", "agent_invocation",
                "input_kind", "input_value", "descriptor_kind", "read_only",
                "execution_available", "mutation_available", "unavailable_reasons",
            ],
            "additionalProperties": False,
        }
        self.tools.append(self.tool(
            "ezee_agent_parity_schemas",
            "Read the MCP-compatible schemas for Boolean modifier and interaction "
            "parity contracts. This is static metadata and has no scene side effects.",
            {}, [], read_only=True,
        ))
        self.tools[-1]["outputSchema"] = {
            "type": "object", "additionalProperties": True,
        }
        qualification_schemas = qualification_evidence_schemas()
        self.tools.append(self.tool(
            "ezee_boolean_qualification_evidence",
            "Canonicalize a generalized Boolean predicate, construction, contact, and "
            "represented-output evidence matrix. This is diagnostic metadata only: it "
            "never evaluates geometry, publishes a modifier, or mutates a scene.",
            {"evidence": copy.deepcopy(qualification_schemas["input"])},
            ["evidence"], read_only=True,
        ))
        self.tools[-1]["outputSchema"] = copy.deepcopy(qualification_schemas["output"])
        propagation_schemas = propagation_envelope_schemas()
        self.tools.append(self.tool(
            "ezee_boolean_propagation_envelope",
            "Canonicalize a generalized Boolean classification, construction, "
            "stitching, volume, and represented-output propagation envelope. "
            "This is diagnostic metadata only: certification, publication, and "
            "mutation remain unavailable.",
            {"envelope": copy.deepcopy(propagation_schemas["input"])},
            ["envelope"], read_only=True,
        ))
        self.tools[-1]["outputSchema"] = copy.deepcopy(propagation_schemas["output"])
        proof_scope_schemas_value = proof_scope_schemas()
        self.tools.append(self.tool(
            "ezee_boolean_proof_scope",
            "Canonicalize bounded exact-fixture proof scope metadata. This is diagnostic "
            "metadata only: general propagated-error certification, publication, and "
            "mutation remain unavailable.",
            {"proof_scope": copy.deepcopy(proof_scope_schemas_value["input"])},
            ["proof_scope"], read_only=True,
        ))
        self.tools[-1]["outputSchema"] = copy.deepcopy(proof_scope_schemas_value["output"])
        self.tools.append(self.tool(
            "ezee_material", "Read base and evaluated scene-linear PBR material values, "
                      "property animation tracks, and object users, including face-material slots. "
                      "Optional frame samples animation without moving the playhead. Use material.set "
                      "or animation.*_property_keyframe through ezee_execute to edit atomically.",
            {"name": {"type": "string", "minLength": 1},
             "frame": {"type": "number", "minimum": 0}}, ["name"], read_only=True,
        ))
        self.tools.append(self.tool(
            "ezee_evaluate", "Read the evaluated mesh, statistics, and geometry dependency key. "
            "Source component selections use ezee_object/ezee_edges; evaluated IDs are derived "
            "and are not source editing handles. No scene mutation is performed.",
            {"object_id": {"type": "integer", "minimum": 1},
             "target": {"type": "string", "enum": ["viewport", "render"], "default": "viewport"},
             "frame": {"type": "number", "minimum": 0}},
            ["object_id"], read_only=True,
        ))

        self.tools.append(self.tool(
            "ezee_assets", "Resolve project-relative base-color textures and return readiness, dimensions, digests, and missing UV0 diagnostics.",
            {}, [], read_only=True,
        ))
        self.tools.append(self.tool(
            "ezee_render", "Render a committed snapshot to local PNG or scene-linear RGB float32 EXR, inferred from the path extension, and return metadata. "
            "For PNG, include_image=true also returns an inline image (up to 8 MiB); metadata remains "
            "available if the preview is omitted. Use small settings, such as 512x512, for visual review.",
            {"path": {"type": "string", "minLength": 1}, "settings": {"type": "object"}, "overwrite": {"type": "boolean", "default": False}, "frame": {"type": "number", "minimum": 0}, "include_image": {"type": "boolean", "default": False}},
            ["path"], read_only=False,
        ))
        self.tools.append(self.tool(
            "ezee_render_range", "Render a deterministic inclusive frame range to numbered PNG or scene-linear EXR files in a local directory.",
            {"output_dir": {"type": "string", "minLength": 1},
             "settings": {"type": "object"},
             "start": {"type": "number", "minimum": 0},
             "end": {"type": "number", "minimum": 0},
             "step": {"type": "number", "exclusiveMinimum": 0, "default": 1},
             "format": {"type": "string", "enum": ["png", "exr"], "default": "png"},
             "overwrite": {"type": "boolean", "default": False}},
            ["output_dir"], read_only=False,
        ))
        self.tools.append(self.tool(
            "ezee_render_start", "Start a non-blocking PNG or scene-linear EXR render, inferred from the path extension, against an immutable committed snapshot. Returns a job_id immediately; poll ezee_render_job for progress/result or call ezee_render_cancel.",
            {"path": {"type": "string", "minLength": 1}, "settings": {"type": "object"},
             "overwrite": {"type": "boolean", "default": False},
             "frame": {"type": "number", "minimum": 0}},
            ["path"], read_only=False,
        ))
        self.tools.append(self.tool(
            "ezee_render_range_start", "Start a non-blocking numbered PNG or scene-linear EXR frame-range render. Returns a job_id immediately; poll ezee_render_job for frame progress and metadata.",
            {"output_dir": {"type": "string", "minLength": 1}, "settings": {"type": "object"},
             "start": {"type": "number", "minimum": 0}, "end": {"type": "number", "minimum": 0},
             "step": {"type": "number", "exclusiveMinimum": 0, "default": 1},
             "format": {"type": "string", "enum": ["png", "exr"], "default": "png"},
             "overwrite": {"type": "boolean", "default": False}},
            ["output_dir"], read_only=False,
        ))
        self.tools.append(self.tool(
            "ezee_render_job", "Read asynchronous render job state, row/frame progress, cancellation state, final metadata, or a structured error.",
            {"job_id": {"type": "string", "format": "uuid"}}, ["job_id"], read_only=True,
        ))
        self.tools.append(self.tool(
            "ezee_render_cancel", "Request cancellation of an asynchronous still or frame-range render job.",
            {"job_id": {"type": "string", "format": "uuid"}}, ["job_id"], read_only=False,
        ))
        self.tools.append(self.tool(
            "ezee_export_gltf", "Export the committed document's render-visible geometry, scalar PBR materials, camera, lights, and transform animation as self-contained glTF 2.0 JSON (.gltf) or binary (.glb), inferred from the output extension.",
            {"path": {"type": "string", "minLength": 1}}, ["path"], read_only=False,
        ))
        self.tools.append(self.tool(
            "ezee_import_gltf", "Import supported glTF 2.0 meshes, PBR materials and embedded images, node transforms, cameras, point lights, and basic animation from .gltf or .glb into the committed document.",
            {"path": {"type": "string", "minLength": 1}}, ["path"], read_only=False,
        ))
        self.tools.append(self.tool(
            "ezee_import_obj", "Import OBJ with explicit source meters_per_unit and x/y/z up_axis options. "
            "Convert into EZEE meters/Z-up using a proper rotation, retaining polygon faces, UV0, "
            "corner normals, groups, and scalar MTL values. Returns conversion basis and before/after bounds.",
            {"path": {"type": "string", "minLength": 1}}, ["path"], read_only=False,
        ))
        obj_input = copy.deepcopy(description["obj_import_input_schema"])
        obj_input.pop("$schema", None)
        for field in ("project_id", "expected_revision"):
            obj_input["properties"].pop(field, None)
        obj_input["required"] = [field for field in obj_input.get("required", [])
                                 if field not in {"project_id", "expected_revision"}]
        self.tools[-1]["inputSchema"] = obj_input
        output_schema("ezee_render_start", description["render_job_status_schema"])
        output_schema("ezee_render_range_start", description["render_job_status_schema"])
        output_schema("ezee_render_job", description["render_job_status_schema"])
        output_schema("ezee_render_cancel", description["render_job_status_schema"])
        output_schema("ezee_command_log", description["command_log_schema"])
        output_schema("ezee_command_log_save", description["command_log_save_result_schema"])
        output_schema("ezee_command_log_replay", description["command_log_replay_result_schema"])
        catalog_schema = {
            "type": "object",
            "properties": {
                "version": {"type": "integer", "minimum": 1},
                "commands": {"type": "array", "items": {"type": "object"}},
                "actions": {"type": "array", "items": {"type": "object"}},
                "entries": {"type": "array", "items": {"type": "object"}},
                "counts": {"type": "object"},
            },
            "additionalProperties": True,
        }
        output_schema("ezee_compatibility", {"type": "object", "additionalProperties": True})
        output_schema("ezee_commands", catalog_schema)
        output_schema("ezee_actions", catalog_schema)
        output_schema("ezee_registry", catalog_schema)
        output_schema("ezee_edges", description["mesh_edges_schema"])
        output_schema("ezee_material", description["scene_material_schema"])
        output_schema("ezee_evaluate", description["scene_evaluate_schema"])
        output_schema("ezee_assets", description["project_assets_schema"])
        output_schema("ezee_render", description["render_metadata_schema"])
        output_schema("ezee_render_range", description["render_range_schema"])
        output_schema("ezee_export_gltf", description["gltf_export_schema"])
        output_schema("ezee_import_gltf", description["gltf_import_schema"])
        output_schema("ezee_import_obj", description["obj_import_schema"])

    @staticmethod
    def tool(name: str, description: str, properties: dict, required: list,
             read_only: bool = False) -> dict:
        return {
            "name": name, "description": description,
            "inputSchema": {"type": "object", "properties": properties,
                            "required": required, "additionalProperties": False},
            "annotations": {"readOnlyHint": read_only, "destructiveHint": not read_only,
                            "openWorldHint": False, "idempotentHint": read_only},
        }

    def handle(self, request: Any) -> dict | None:
        if not isinstance(request, dict):
            return self.error(None, -32600, "Request must be an object")
        request_id = request.get("id")
        method = request.get("method")
        if request.get("jsonrpc") != "2.0" or not isinstance(method, str):
            return self.error(request_id, -32600, "Expected JSON-RPC 2.0 and method")
        if "id" not in request:
            return None  # initialized, cancelled, and other notifications
        params = request.get("params", {})
        if not isinstance(params, dict):
            return self.error(request_id, -32602, "params must be an object")
        if method == "initialize":
            version = params.get("protocolVersion", LATEST_PROTOCOL)
            result = {
                "protocolVersion": version if version in PROTOCOLS else LATEST_PROTOCOL,
                "capabilities": {"tools": {"listChanged": False}},
                "serverInfo": {"name": "ezee3d", "version": "0.1.0"},
                "instructions": (
                    "This server shares the connected native editor document and undo history. "
                    "Inspect before edits; preserve current revisions. Native drafts/dialogs reject writes "
                    "with ui_busy, and dirty documents reject open with document_dirty. Render uses a committed snapshot."
                    if self.shared_editor else
                    "This server owns a local headless scene. Inspect before edits; save to hand off."
                ),
            }
        elif method == "ping":
            result = {}
        elif method == "tools/list":
            result = {"tools": self.tools}
        elif method == "tools/call":
            name = params.get("name")
            methods = {
                "ezee_compatibility": "protocol.compatibility",
                "ezee_inspect": "scene.inspect", "ezee_summary": "scene.summary",
                "ezee_snapshot": "scene.snapshot", "ezee_selection_sets": "selection.sets",
                "ezee_object": "scene.object", "ezee_edges": "mesh.edges",
                "ezee_commands": "command.registry",
                "ezee_actions": "action.registry",
                "ezee_action": "native.action",
                "ezee_registry": "registry.discover",
                "ezee_command_log": "command.log",
                "ezee_command_log_save": "command.log.save",
                "ezee_command_log_replay": "command.log.replay",
                "ezee_evaluate": "scene.evaluate",
                "ezee_diagnostics": "mesh.diagnostics",
                "ezee_boolean_preview": None,
                "ezee_boolean_contract": None,
                "ezee_boolean_apply_preflight": None,
                "ezee_boolean_modifier_contract": None,
                "ezee_interaction_dispatch": None,
                "ezee_agent_parity_schemas": None,
                "ezee_boolean_qualification_evidence": None,
                "ezee_boolean_propagation_envelope": None,
                "ezee_boolean_proof_scope": None,
                "ezee_material": "scene.material",
                "ezee_assets": "project.assets",
                "ezee_render": "project.render",
                "ezee_render_range": "project.render_range",
                "ezee_render_start": "render.job.start",
                "ezee_render_range_start": "render.job.start",
                "ezee_render_job": "render.job.status",
                "ezee_render_cancel": "render.job.cancel",
                "ezee_export_gltf": "project.export_gltf",
                "ezee_import_gltf": "project.import_gltf",
                "ezee_import_obj": "project.import_obj",
                "ezee_execute": "command.execute", "ezee_undo": "history.undo",
                "ezee_redo": "history.redo", "ezee_save": "project.save", "ezee_open": "project.open",
            }
            if not isinstance(name, str) or name not in methods:
                return self.error(request_id, -32602, "Unknown EZEE tool")
            arguments = params.get("arguments", {})
            if not isinstance(arguments, dict):
                return self.error(request_id, -32602, "arguments must be an object")
            arguments = dict(arguments)
            try:
                include_image = False
                if name == "ezee_render":
                    include_image = arguments.pop("include_image", False)
                    if not isinstance(include_image, bool):
                        raise ValueError("include_image must be a boolean")
                if name == "ezee_execute":
                    arguments.setdefault("origin", {"client": "mcp", "action": "ezee_execute"})
                elif name == "ezee_action" and not self.shared_editor:
                    raise EzeeError(
                        "bridge_required",
                        "ezee_action requires an MCP server connected with --bridge to a live editor.",
                    )
                elif name == "ezee_import_gltf":
                    arguments.setdefault("project_id", self.client.project_id)
                    arguments.setdefault("expected_revision", self.client.revision)
                elif name == "ezee_import_obj":
                    arguments.setdefault("project_id", self.client.project_id)
                    arguments.setdefault("expected_revision", self.client.revision)
                elif name in {"ezee_undo", "ezee_redo"}:
                    arguments.setdefault("origin", {"client": "mcp", "action": name})
                if name == "ezee_boolean_preview":
                    value = self.client.boolean_preview(
                        arguments.get("left_object_id"),
                        arguments.get("right_object_id"),
                        operation=arguments.get("operation", "union"),
                        target=arguments.get("target", "source"),
                        frame=arguments.get("frame"),
                    )
                elif name == "ezee_boolean_contract":
                    if arguments:
                        raise ValueError("ezee_boolean_contract does not accept arguments")
                    value = self.client.boolean_preview_contract()
                elif name == "ezee_boolean_apply_preflight":
                    value = self.client.boolean_apply_preflight(
                        arguments.get("left_object_id"),
                        arguments.get("right_object_id"),
                        operation=arguments.get("operation", "union"),
                        target=arguments.get("target", "source"),
                        frame=arguments.get("frame"),
                        expected_revision=arguments.get("expected_revision"),
                        expected_digest=arguments.get("expected_digest"),
                        dry_run=arguments.get("dry_run", True),
                    )
                elif name == "ezee_boolean_modifier_contract":
                    if set(arguments) != {"modifier"}:
                        raise ValueError("ezee_boolean_modifier_contract requires only modifier")
                    value = general_boolean_modifier_contract(arguments["modifier"])
                elif name == "ezee_interaction_dispatch":
                    allowed = {"profile", "intent", "agent_invocation", "hotkey"}
                    unknown = sorted(set(arguments) - allowed)
                    if unknown:
                        raise ValueError(
                            "ezee_interaction_dispatch unknown arguments: "
                            + ", ".join(unknown)
                        )
                    if not isinstance(arguments.get("profile"), str) or not isinstance(
                        arguments.get("intent"), str
                    ):
                        raise ValueError("profile and intent must be strings")
                    value = plan_interaction_dispatch(
                        arguments["profile"],
                        arguments["intent"],
                        agent_invocation=arguments.get("agent_invocation"),
                        hotkey=arguments.get("hotkey"),
                    )
                elif name == "ezee_agent_parity_schemas":
                    if arguments:
                        raise ValueError("ezee_agent_parity_schemas does not accept arguments")
                    value = parity_contract_schemas()
                elif name == "ezee_boolean_qualification_evidence":
                    if set(arguments) != {"evidence"}:
                        raise ValueError(
                            "ezee_boolean_qualification_evidence requires only evidence"
                        )
                    value = general_boolean_qualification_evidence_contract(
                        arguments["evidence"]
                    )
                elif name == "ezee_boolean_propagation_envelope":
                    if set(arguments) != {"envelope"}:
                        raise ValueError(
                            "ezee_boolean_propagation_envelope requires only envelope"
                        )
                    value = general_boolean_propagation_envelope_contract(
                        arguments["envelope"]
                    )
                elif name == "ezee_boolean_proof_scope":
                    if set(arguments) != {"proof_scope"}:
                        raise ValueError("ezee_boolean_proof_scope requires only proof_scope")
                    value = general_boolean_proof_scope_contract(arguments["proof_scope"])
                else:
                    value = self.client.request(methods[name], arguments)
                content = [{"type": "text", "text": json.dumps(value)}]
                if include_image:
                    content.append(self.render_preview(value, arguments.get("path")))
                result = {"content": content, "structuredContent": value, "isError": False}
            except (EzeeError, ValueError, OSError, TimeoutError) as error:
                value = {"error": {"code": getattr(error, "code", "client_error"), "message": str(error)}}
                result = {"content": [{"type": "text", "text": json.dumps(value)}],
                          "structuredContent": value, "isError": True}
        else:
            return self.error(request_id, -32601, "Method not found")
        return {"jsonrpc": "2.0", "id": request_id, "result": result}

    @staticmethod
    def render_preview(value: Any, requested_path: Any) -> dict[str, Any]:
        """Read only the PNG just rendered; keep successful metadata on preview failure."""
        try:
            path = value.get("path") if isinstance(value, dict) else None
            if (not isinstance(path, str) or not isinstance(requested_path, str)
                    or Path(path).resolve() != Path(requested_path).resolve()):
                raise ValueError("render metadata does not match the requested output path")
            if Path(path).suffix.lower() == ".exr":
                raise ValueError("scene-linear EXR has no inline PNG; render a .png for visual review")
            with open(path, "rb") as source:
                image_bytes = source.read(MAX_PREVIEW_BYTES + 1)
            if len(image_bytes) > MAX_PREVIEW_BYTES:
                raise ValueError("PNG exceeds the 8 MiB inline limit; render a smaller preview")
            if (len(image_bytes) < 33 or image_bytes[:8] != PNG_SIGNATURE
                    or image_bytes[8:16] != b"\x00\x00\x00\x0dIHDR"
                    or struct.unpack(">II", image_bytes[16:24]) != (value.get("width"), value.get("height"))):
                raise ValueError("output is not a PNG matching the returned render dimensions")
            return {"type": "image", "data": base64.b64encode(image_bytes).decode("ascii"),
                    "mimeType": "image/png"}
        except (OSError, ValueError) as error:
            return {"type": "text", "text": f"Render succeeded; inline image omitted: {error}"}

    @staticmethod
    def error(request_id: Any, code: int, message: str) -> dict:
        return {"jsonrpc": "2.0", "id": request_id, "error": {"code": code, "message": message}}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary")
    parser.add_argument("--project")
    parser.add_argument("--bridge", help="Connect to an explicitly enabled native editor bridge.")
    args = parser.parse_args()
    if args.bridge and (args.project or args.binary):
        parser.error("--bridge cannot be combined with --binary or --project")
    with Client(binary=args.binary, project=args.project, bridge=args.bridge) as client:
        server = Server(client)
        for line in sys.stdin:
            try:
                request = json.loads(line)
                response = server.handle(request)
            except (ValueError, TypeError) as error:
                response = server.error(None, -32700, str(error))
            if response is not None:
                sys.stdout.write(json.dumps(response, allow_nan=False) + "\n")
                sys.stdout.flush()


if __name__ == "__main__":
    main()
