"""Typed, synchronous client for the local EZEE Rust service.

By default each Client owns a separate headless document. Pass bridge= with the
descriptor from an opt-in native editor bridge to share its live document.
"""
from __future__ import annotations

import itertools
import json
import math
import os
from pathlib import Path
import queue
import shutil
import socket
import subprocess
import threading
import time
from typing import Any

from .actions import Actions, NativeActionName, NativeActionResult
from .commands import (
    Commands, LightPreset, MaterialProperty, ModifierProperty, PropertyTarget,
    PropertyTargetValue0, PropertyTargetValue1, PropertyValue,
    SimpleDeformAxis, SimpleDeformMode,
)
from .handles import BevelBoundaryMode, ModifierHandle, ObjectHandle, _IdHandle, to_wire
from .agent_parity_contract import (
    AgentParityContractError,
    async_plan_interaction_dispatch,
    general_boolean_modifier_contract,
    parity_contract_schemas,
    plan_interaction_dispatch,
)
from .qualification_contract import (
    QUALIFICATION_EVIDENCE_VERSION,
    QualificationContractError,
    general_boolean_qualification_evidence_contract,
    qualification_evidence_schemas,
)
from .propagation_contract import (
    PROPAGATION_ENVELOPE_VERSION,
    PropagationContractError,
    general_boolean_propagation_envelope_contract,
    propagation_envelope_schemas,
)
from .proof_scope_contract import (
    PROOF_SCOPE,
    PROOF_SCOPE_VERSION,
    ProofScopeContractError,
    general_boolean_proof_scope_contract,
    proof_scope_schemas,
)


def __getattr__(name: str) -> Any:
    """Load optional project-pack helpers without -m import warnings."""
    if name in {"PackError", "pack_project", "unpack_project"}:
        from . import project
        value = getattr(project, name)
        globals()[name] = value
        return value
    raise AttributeError(f"module {__name__!r} has no attribute {name!r}")


class EzeeError(RuntimeError):
    def __init__(self, code: str, message: str):
        super().__init__(message)
        self.code = code


class Client:
    @property
    def actions(self) -> Actions:
        """Typed methods generated for every versioned native editor action."""
        return Actions(self)

    @property
    def commands(self) -> Commands:
        """Typed methods generated for every versioned Rust scene command."""
        return Commands(self)

    def __init__(self, binary: str | Path | None = None,
                 project: str | Path | None = None, timeout: float = 30.0,
                 bridge: str | Path | None = None):
        self._process: subprocess.Popen[str] | None = None
        self._socket: socket.socket | None = None
        self._writer: Any = None
        self._reader_stream: Any = None
        self._reader: threading.Thread | None = None
        self._closed = False
        self.attached = bridge is not None
        if bridge is not None:
            if binary is not None or project is not None:
                raise ValueError("bridge= cannot be combined with binary= or project=")
            descriptor = json.loads(Path(bridge).read_text(encoding="utf-8"))
            if (not isinstance(descriptor, dict)
                    or descriptor.get("schema_version") != 1
                    or descriptor.get("transport") != "tcp-loopback"
                    or descriptor.get("protocol") != "ezee-local-1"
                    or descriptor.get("host") != "127.0.0.1"
                    or not isinstance(descriptor.get("port"), int)
                    or not 1 <= descriptor["port"] <= 65535
                    or not isinstance(descriptor.get("token"), str)
                    or not descriptor["token"]):
                raise ValueError("unsupported EZEE editor bridge descriptor")
            self._socket = socket.create_connection(
                (descriptor["host"], int(descriptor["port"])), timeout=timeout)
            self._reader_stream = self._socket.makefile("r", encoding="utf-8", newline="\n")
            self._writer = self._socket.makefile("w", encoding="utf-8", newline="\n")
            self._writer.write(json.dumps({"protocol": descriptor["protocol"], "token": descriptor["token"]}) + "\n")
            self._writer.flush()
            try:
                hello = self._reader_stream.readline(65536)
                if not hello or not json.loads(hello).get("ok"):
                    raise EzeeError("authentication_failed", "The native EZEE editor rejected the bridge token.")
                # Request deadlines use the response queue. An idle connected
                # client must not expire while a human works in the editor.
                self._socket.settimeout(None)
            except Exception:
                self.close()
                raise
        else:
            executable = str(binary) if binary else os.environ.get("EZEE_BINARY") or shutil.which("ezee")
            if not executable:
                raise FileNotFoundError("Build ezee first; pass binary= or set EZEE_BINARY.")
            args = [executable, "serve"]
            if project is not None:
                args.append(str(project))
            self._process = subprocess.Popen(
                args, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                text=True, encoding="utf-8", bufsize=1,
            )
            self._reader_stream = self._process.stdout
            self._writer = self._process.stdin
        self._ids = itertools.count(1)
        self._responses: queue.Queue[str | None] = queue.Queue()
        self._events: queue.Queue[dict[str, Any]] = queue.Queue()
        self._timeout = timeout
        self.project_id: str | None = None
        self.revision: int = 0
        self._lock = threading.Lock()
        self._reader = threading.Thread(target=self._read, daemon=True)
        self._reader.start()
        try:
            self.inspect()
        except Exception:
            self.close()
            raise

    def _read(self) -> None:
        assert self._reader_stream
        try:
            for line in self._reader_stream:
                try:
                    value = json.loads(line)
                except json.JSONDecodeError:
                    self._responses.put(line)
                    continue
                if (isinstance(value, dict) and "id" not in value
                        and value.get("method") == "render.job.progress"):
                    self._events.put(value)
                else:
                    self._responses.put(line)
        except (OSError, ValueError):
            pass
        finally:
            self._responses.put(None)

    def request(self, method: str, params: dict[str, Any] | None = None) -> dict[str, Any]:
        def assert_handle_owner(value: Any) -> None:
            if isinstance(value, _IdHandle):
                # A saved project can be reopened through a new Client;
                # stable IDs remain valid when the project UUID matches.
                # Different project UUIDs must reject accidental reuse before
                # the request reaches the service, even on the same client.
                if value._project_id != self.project_id:
                    code = "stale_handle" if value.client is self else "handle_owner_mismatch"
                    message = (
                        "This handle belongs to a different project; rediscover the object."
                        if code == "stale_handle" else
                        "This handle belongs to another EZEE client/session."
                    )
                    raise EzeeError(
                        code,
                        message,
                    )
                return
            if isinstance(value, dict):
                for item in value.values():
                    assert_handle_owner(item)
            elif isinstance(value, (list, tuple)):
                for item in value:
                    assert_handle_owner(item)

        with self._lock:
            if self._closed:
                raise EzeeError("service_closed", "EZEE client is closed.")
            request_id = next(self._ids)
            assert self._writer
            payload = {"jsonrpc": "2.0", "id": request_id, "method": method}
            if params is not None:
                assert_handle_owner(params)
                payload["params"] = to_wire(params)
            encoded = json.dumps(payload, allow_nan=False) + "\n"
            if self.attached and len(encoded.encode("utf-8")) > 8 * 1024 * 1024:
                raise ValueError("native editor bridge requests are limited to 8 MiB")
            try:
                self._writer.write(encoded)
                self._writer.flush()
            except (OSError, ValueError):
                self.close()
                raise EzeeError("service_closed", "EZEE service stopped before accepting the request.") from None
            try:
                line = self._responses.get(timeout=self._timeout)
            except queue.Empty:
                # A timed out mutation may have committed. End the session
                # rather than allowing the next request to consume its reply.
                self.close()
                raise TimeoutError(f"EZEE request timed out: {method}") from None
            if line is None:
                self.close()
                raise EzeeError("service_closed", "EZEE service stopped before replying.")
            response = json.loads(line)
            if response.get("id") != request_id:
                raise EzeeError("protocol_error", "Response request ID did not match.")
            if "error" in response:
                error = response["error"]
                raise EzeeError(error.get("data", {}).get("code", "rpc_error"), error["message"])
            result = response["result"]
            # Wireframe snapshots carry document identity in their compact
            # summary. Refresh the same optimistic-write guard as inspect,
            # including calls made directly by the MCP adapter.
            identity = result["summary"] if method == "scene.snapshot" else result
            self.revision = identity.get("revision", self.revision)
            self.project_id = identity.get("project_id", self.project_id)
            return result

    def poll_events(self) -> list[dict[str, Any]]:
        """Return queued push notifications without blocking.

        Long-lived JSON-RPC services emit ``render.job.progress`` after
        ``render_subscribe()``. Polling remains optional because
        ``wait_render()`` continues to use ordinary status requests.
        """
        events: list[dict[str, Any]] = []
        while True:
            try:
                events.append(self._events.get_nowait())
            except queue.Empty:
                return events

    def render_subscribe(self) -> dict[str, Any]:
        """Enable push render progress notifications for this connection."""
        return self.request("render.job.subscribe", {})

    def render_unsubscribe(self) -> dict[str, Any]:
        """Disable push render progress notifications for this connection."""
        return self.request("render.job.unsubscribe", {})

    def inspect(self) -> dict[str, Any]:
        return self.request("scene.inspect")

    def summary(self, *, object_ids: list[int] | None = None,
                selected_only: bool = False, include_hidden: bool = False,
                target: str = "viewport", frame: float | None = None,
                max_objects: int = 64) -> dict[str, Any]:
        """Return a compact, deterministic scene summary for agents.

        The aggregate bounds, mesh totals, and matching-object counts cover the
        complete filtered scene even when ``max_objects`` truncates per-object
        detail.  ``target`` may be ``source``, ``viewport``, or ``render``.
        """
        params: dict[str, Any] = {
            "object_ids": [] if object_ids is None else object_ids,
            "selected_only": selected_only,
            "include_hidden": include_hidden,
            "target": target,
            "max_objects": max_objects,
        }
        if frame is not None:
            params["frame"] = frame
        return self.request("scene.summary", params)

    def snapshot(self, *, object_ids: list[int] | None = None,
                 selected_only: bool = False, include_hidden: bool = False,
                 target: str = "viewport", frame: float | None = None,
                 max_objects: int = 64, max_vertices: int = 4096,
                 max_edges: int = 8192) -> dict[str, Any]:
        """Return a bounded scene summary plus compact world-space wireframes.

        Wireframe vertex/edge arrays use stable source IDs or derived evaluated
        IDs as reported by ``id_space``.  Limits are global and truncation is
        explicit in the returned counters, making this suitable for agent
        context windows and deterministic visual review.
        """
        params: dict[str, Any] = {
            "object_ids": [] if object_ids is None else object_ids,
            "selected_only": selected_only,
            "include_hidden": include_hidden,
            "target": target,
            "max_objects": max_objects,
            "max_vertices": max_vertices,
            "max_edges": max_edges,
        }
        if frame is not None:
            params["frame"] = frame
        return self.request("scene.snapshot", params)

    def compatibility(self) -> dict[str, Any]:
        """Return the explicit project/command/wire compatibility contract."""
        return self.request("protocol.compatibility")

    def command_registry(self, name: str | None = None,
                         *, include_schemas: bool = False) -> dict[str, Any]:
        """Discover stable command contracts for humans, scripts, and agents."""
        params: dict[str, Any] = {"include_schemas": include_schemas}
        if name is not None:
            params["name"] = name
        return self.request("command.registry", params)

    def action_registry(self, name: str | None = None) -> dict[str, Any]:
        """Discover stable native UI actions and their shared metadata."""
        params: dict[str, Any] = {}
        if name is not None:
            params["name"] = name
        return self.request("action.registry", params)

    def native_action(self, name: NativeActionName | str) -> NativeActionResult:
        """Execute one action in the attached native editor.

        Native actions operate on focused viewport/document state, so they are
        available only when this client was created with ``bridge=``. The
        current project and revision are supplied automatically as the
        optimistic concurrency guard.
        """
        if not self.attached:
            raise EzeeError(
                "bridge_required",
                "native_action requires a live editor bridge connection.",
            )
        if self.project_id is None:
            raise EzeeError("service_closed", "The native editor has no active project.")
        return self.request("native.action", {
            "name": name,
            "project_id": self.project_id,
            "expected_revision": self.revision,
        })

    def registry(self, name: str | None = None,
                 *, include_schemas: bool = False) -> dict[str, Any]:
        """Discover scene commands and native actions in one typed inventory."""
        params: dict[str, Any] = {"include_schemas": include_schemas}
        if name is not None:
            params["name"] = name
        return self.request("registry.discover", params)

    def command_log(self) -> dict[str, Any]:
        """Return the versioned session journal, including its base snapshot."""
        return self.request("command.log")

    def save_command_log(self, path: str | Path, *, overwrite: bool = False) -> dict[str, Any]:
        """Export the session journal atomically for review or replay."""
        return self.request("command.log.save", {
            "project_id": self.project_id, "expected_revision": self.revision,
            "path": str(path), "overwrite": overwrite,
        })

    def replay_command_log(self, log: dict[str, Any], *, dry_run: bool = False) -> dict[str, Any]:
        """Replay an exported journal against an exact fresh base session."""
        return self.request("command.log.replay", {
            "project_id": self.project_id, "expected_revision": self.revision,
            "log": log, "dry_run": dry_run,
        })

    def object_handle(self, object_id: int) -> ObjectHandle:
        """Return a lightweight live handle for a stable object ID.

        The handle contains only the ID and this client; scene data is read on
        demand.  It remains JSON/int compatible, so it can be passed to all
        existing helpers unchanged.
        """
        return ObjectHandle(object_id, self)

    # Short alias for scripts that use ``app.handle(id)`` as a rediscovery
    # point after a topology or session change.
    handle = object_handle

    def object(self, object_id: int | ObjectHandle) -> dict[str, Any]:
        return self.request("scene.object", {"object_id": object_id})

    def edges(self, object_id: int) -> list[dict[str, Any]]:
        """Canonical endpoint references and incident face IDs, in stable order."""
        return self.request("mesh.edges", {"object_id": object_id})["edges"]

    def mesh_diagnostics(self, object_id: int | None = None, *, mesh: dict[str, Any] | None = None,
                         target: str = "source", frame: float | None = None) -> dict[str, Any]:
        """Inspect source/evaluated geometry or preflight a raw mesh without changing the scene."""
        params: dict[str, Any] = {"target": target}
        if object_id is not None:
            params["object_id"] = object_id
        if mesh is not None:
            params["mesh"] = mesh
        if frame is not None:
            params["frame"] = frame
        return self.request("mesh.diagnostics", params)

    def boolean_preview(self, left_object_id: int | ObjectHandle,
                        right_object_id: int | ObjectHandle,
                        *, operation: str = "union", target: str = "source",
                        frame: float | None = None) -> dict[str, Any]:
        """Return a read-only Boolean eligibility preview for two scene objects.

        This is an agent-facing preflight boundary. It validates both source or
        evaluated meshes through the existing diagnostics API and reports the
        current scene guard, but it does not construct or publish a Boolean
        result, allocate IDs, add a modifier, or mutate history. The bounded
        generalized Boolean kernel remains diagnostic-only until its numerical
        and scene-publication gates are qualified.
        """
        if operation not in {"union", "intersection", "difference"}:
            raise ValueError("operation must be union, intersection, or difference")
        if target not in {"source", "viewport", "render"}:
            raise ValueError("target must be source, viewport, or render")
        if int(left_object_id) == int(right_object_id):
            raise ValueError("Boolean preview requires two distinct objects")

        before = self.inspect()
        left = self.mesh_diagnostics(left_object_id, target=target, frame=frame)
        right = self.mesh_diagnostics(right_object_id, target=target, frame=frame)
        after = self.inspect()
        stable = (
            before.get("project_id") == after.get("project_id")
            and before.get("revision") == after.get("revision")
            and before.get("digest") == after.get("digest")
        )
        return {
            "operation": operation,
            "target_object_id": int(left_object_id),
            "operand_object_id": int(right_object_id),
            "target": target,
            "frame": frame,
            "status": "diagnostic_only",
            "stable": stable,
            "scene": {
                "project_id": before.get("project_id"),
                "revision_before": before.get("revision"),
                "revision_after": after.get("revision"),
                "digest_before": before.get("digest"),
                "digest_after": after.get("digest"),
            },
            "qualified": False,
            "output_geometry_qualified": False,
            "propagated_error_certified": False,
            "sources": {"left": left, "right": right},
            "limitations": [
                "This preview performs source/evaluated mesh diagnostics only.",
                "It does not construct a generalized Boolean result or modifier.",
                "Numerical qualification and scene publication remain open.",
            ],
        }

    def boolean_preview_contract(self) -> dict[str, Any]:
        """Describe the generalized Boolean preview boundary without a scene read.

        This metadata lets an agent discover supported operations, targets,
        guards, and false qualification flags before it selects scene objects.
        It never opens a project or allocates geometry.
        """
        return {
            "name": "general_boolean_preview",
            "contract_version": 2,
            "status": "diagnostic_only",
            "read_only": True,
            "operations": ["union", "intersection", "difference"],
            "targets": ["source", "viewport", "render"],
            "required_inputs": ["left_object_id", "right_object_id"],
            "optional_inputs": ["operation", "target", "frame"],
            "scene_guards": ["project_id", "revision", "digest"],
            "qualification": {
                "qualified": False,
                "output_geometry_qualified": False,
                "propagated_error_certified": False,
            },
            "required_gates": [
                "propagated_error_certified",
                "output_geometry_qualified",
                "scene_dependency_graph_qualified",
                "transactional_apply",
            ],
            "dependency_identity": {
                "kind": "canonical_transitive_closure",
                "cache_key_fields": [
                    "dependency_edges",
                    "evaluation_keys",
                    "transforms",
                    "operation",
                    "frame",
                    "limits",
                ],
                "read_only": True,
            },
            "modifier_schema": {
                "version": 1,
                "available": False,
                "request_fields": [
                    "target_object_id",
                    "operand_object_id",
                    "operation",
                    "limits",
                    "target",
                    "frame",
                ],
                "required_gates": [
                    "propagated_error_certified",
                    "output_geometry_qualified",
                    "scene_dependency_graph_qualified",
                    "transactional_apply",
                ],
            },
            "apply_plan": {
                "version": 1,
                "available": False,
                "guard_fields": [
                    "source_digests",
                    "candidate_mesh_digest",
                    "result_digest",
                    "output_audit_digest",
                    "represented_solid_digest",
                    "allocator_range",
                    "geometry_budget",
                ],
                "required_gates": [
                    "propagated_error_certified",
                    "output_geometry_qualified",
                    "scene_dependency_graph_qualified",
                    "transactional_apply",
                ],
            },
            "capabilities": {
                "preview": {
                    "available": True,
                    "read_only": True,
                    "status": "diagnostic_only",
                },
                "modifier": {
                    "available": False,
                    "reason": "qualified Boolean modifier gates remain open",
                },
                "apply": {
                    "available": False,
                    "reason": "transactional Boolean Apply gates remain open",
                },
            },
            "effects": {
                "constructs_geometry": False,
                "allocates_ids": False,
                "adds_modifier": False,
                "changes_history": False,
            },
            "limitations": [
                "The preview performs source/evaluated mesh diagnostics only.",
                "It does not construct a generalized Boolean result or modifier.",
                "Numerical qualification and scene publication remain open.",
            ],
        }

    def boolean_apply_preflight(
        self,
        left_object_id: int | ObjectHandle,
        right_object_id: int | ObjectHandle,
        *,
        operation: str = "union",
        target: str = "source",
        frame: float | None = None,
        expected_revision: int | None = None,
        expected_digest: str | None = None,
        dry_run: bool = True,
    ) -> dict[str, Any]:
        """Return a read-only, dry-run-only Apply gate report.

        This boundary validates the same object/operation inputs as
        :meth:`boolean_preview`, captures the revision/digest guard, and
        reports every required publication/transaction gate as unsatisfied.
        It never constructs a writable modifier, allocates IDs, changes
        history, or commits geometry. ``dry_run`` is deliberately required to
        stay true so callers cannot mistake this report for an Apply command.
        """
        if not dry_run:
            raise ValueError("Boolean Apply preflight requires dry_run=True")
        if operation not in {"union", "intersection", "difference"}:
            raise ValueError("operation must be union, intersection, or difference")
        if target not in {"source", "viewport", "render"}:
            raise ValueError("target must be source, viewport, or render")
        if int(left_object_id) == int(right_object_id):
            raise ValueError("Boolean Apply preflight requires two distinct objects")
        if frame is not None and (
            not isinstance(frame, (int, float)) or not math.isfinite(float(frame)) or frame < 0
        ):
            raise ValueError("frame must be a finite non-negative number")
        if expected_revision is not None:
            if not isinstance(expected_revision, int) or isinstance(expected_revision, bool) or expected_revision < 0:
                raise ValueError("expected_revision must be a non-negative integer")
        if expected_digest is not None and (
            not isinstance(expected_digest, str) or not expected_digest
        ):
            raise ValueError("expected_digest must be a non-empty string")

        before = self.inspect()
        def mutation_guards(after: dict[str, Any], stable: bool) -> dict[str, dict[str, Any]]:
            project_stable = bool(before.get("project_id")) and (
                before.get("project_id") == after.get("project_id")
            )
            revision_stable = (
                expected_revision is not None
                and expected_revision == before.get("revision") == after.get("revision")
            )
            digest_stable = (
                expected_digest is not None
                and expected_digest == before.get("digest") == after.get("digest")
                and stable
            )
            return {
                "project_identity": {
                    "satisfied": project_stable,
                    "reason": "project identity is stable"
                    if project_stable else "project identity is missing or changed",
                },
                "revision": {
                    "satisfied": revision_stable,
                    "reason": "expected revision is current and stable"
                    if revision_stable else "expected_revision is required and must remain current",
                },
                "digest": {
                    "satisfied": digest_stable,
                    "reason": "expected digest is current and stable"
                    if digest_stable else "expected_digest is required and must remain stable",
                },
                "allocator_watermark": {
                    "satisfied": False,
                    "reason": "allocator watermark is not exposed by the diagnostic boundary",
                },
                "history": {
                    "satisfied": False,
                    "reason": "transactional history guard is unavailable while Apply is disabled",
                },
            }

        def candidate_guards() -> dict[str, dict[str, Any]]:
            return {
                "source_digests": {
                    "satisfied": False,
                    "reason": "candidate source digests are not exposed by the diagnostic boundary",
                },
                "candidate_mesh_digest": {
                    "satisfied": False,
                    "reason": "no disposable candidate mesh is constructed",
                },
                "result_digest": {
                    "satisfied": False,
                    "reason": "no generalized Boolean result is published",
                },
                "output_audit_digest": {
                    "satisfied": False,
                    "reason": "output qualification remains unavailable",
                },
                "represented_solid_digest": {
                    "satisfied": False,
                    "reason": "represented-solid evidence remains diagnostic-only",
                },
                "allocator_range": {
                    "satisfied": False,
                    "reason": "candidate IDs are not allocated by preflight",
                },
                "geometry_budget": {
                    "satisfied": False,
                    "reason": "candidate geometry is not constructed by preflight",
                },
            }

        if expected_revision is not None and expected_revision != before.get("revision"):
            after = self.inspect()
            contract = self.boolean_preview_contract()
            required_gates = list(contract["required_gates"])
            return {
                "name": "general_boolean_apply_preflight",
                "status": "unavailable",
                "diagnostic_only": True,
                "dry_run": True,
                "can_apply": False,
                "reason": "revision_guard_mismatch",
                "operation": operation,
                "target_object_id": int(left_object_id),
                "operand_object_id": int(right_object_id),
                "target": target,
                "frame": frame,
                "expected_revision": expected_revision,
                "expected_digest": expected_digest,
                "stable": False,
                "scene": {
                    "project_id": before.get("project_id"),
                    "revision_before": before.get("revision"),
                    "revision_after": after.get("revision"),
                    "digest_before": before.get("digest"),
                    "digest_after": after.get("digest"),
                },
                "preview": None,
                "required_gates": required_gates,
                "gates": {
                    gate: {"satisfied": False, "reason": "revision guard mismatch"}
                    for gate in required_gates
                },
                "mutation_guards": mutation_guards(after, False),
                "candidate_guards": candidate_guards(),
                "effects": {
                    "constructs_geometry": False,
                    "allocates_ids": False,
                    "adds_modifier": False,
                    "changes_history": False,
                },
                "limitations": [
                    "The requested revision is stale; no Apply operation was attempted.",
                    "Transactional Apply remains unavailable until every required gate is qualified.",
                ],
            }

        preview = self.boolean_preview(
            left_object_id,
            right_object_id,
            operation=operation,
            target=target,
            frame=frame,
        )
        after = self.inspect()
        contract = self.boolean_preview_contract()
        required_gates = list(contract["required_gates"])
        stable = bool(preview.get("stable")) and (
            before.get("revision") == after.get("revision")
            and before.get("digest") == after.get("digest")
        )
        return {
            "name": "general_boolean_apply_preflight",
            "status": "unavailable",
            "diagnostic_only": True,
            "dry_run": True,
            "can_apply": False,
            "reason": "transactional_apply_gates_unqualified",
            "operation": operation,
            "target_object_id": int(left_object_id),
            "operand_object_id": int(right_object_id),
            "target": target,
            "frame": frame,
            "expected_revision": expected_revision,
            "expected_digest": expected_digest,
            "stable": stable,
            "scene": {
                "project_id": before.get("project_id"),
                "revision_before": before.get("revision"),
                "revision_after": after.get("revision"),
                "digest_before": before.get("digest"),
                "digest_after": after.get("digest"),
            },
            "preview": preview,
            "required_gates": required_gates,
            "gates": {
                gate: {"satisfied": False, "reason": "qualification gate remains open"}
                for gate in required_gates
            },
            "mutation_guards": mutation_guards(after, stable),
            "candidate_guards": candidate_guards(),
            "effects": {
                "constructs_geometry": False,
                "allocates_ids": False,
                "adds_modifier": False,
                "changes_history": False,
            },
            "limitations": [
                "This is a diagnostic dry-run report; no Apply operation was attempted.",
                "Transactional Apply remains unavailable until every required gate is qualified.",
            ],
        }

    def evaluate(self, object_id: int, target: str = "viewport",
                 frame: float | None = None) -> dict[str, Any]:
        """Return evaluated mesh data, statistics, and a dependency key."""
        params: dict[str, Any] = {"object_id": object_id, "target": target}
        if frame is not None:
            params["frame"] = frame
        return self.request("scene.evaluate", params)

    def material(self, name: str, frame: float | None = None) -> dict[str, Any]:
        """Read base/evaluated material values, property tracks, and object users.

        An explicit frame samples animation without moving the scene playhead.
        Omit it to sample the current frame.
        """
        params: dict[str, Any] = {"name": name}
        if frame is not None:
            params["frame"] = frame
        return self.request("scene.material", params)

    def assets(self) -> dict[str, Any]:
        """Resolve project-relative material texture files and report diagnostics."""
        return self.request("project.assets")

    def selection_sets(self) -> dict[str, Any]:
        """Read persistent named vertex, edge, and face component sets."""
        return self.request("selection.sets")

    def save_selection_set(self, name: str) -> dict[str, Any]:
        """Save the current non-empty component selection under ``name``."""
        return self.command("selection.save_set", name=name)

    def apply_selection_set(self, name: str) -> dict[str, Any]:
        """Recall a named component set, rejecting stale source IDs atomically."""
        return self.command("selection.apply_set", name=name)

    def delete_selection_set(self, name: str) -> dict[str, Any]:
        """Delete a persistent component set."""
        return self.command("selection.delete_set", name=name)

    def modify_component_selection(self, object_id: int, mode: str, operation: str, *,
                                   seeds: dict[str, Any] | None = None) -> dict[str, Any]:
        """Select source components from explicit seeds, independent of UI state.

        Modes: vertex/edge/face. Operations: all/none/invert/grow/shrink/linked,
        plus edge-only boundary/loop/ring. Inspect the resulting selection with
        ``inspect()``. Empty boundary seeds select every open boundary edge.
        """
        return self.command("selection.modify_components", object_id=object_id,
                            mode=mode, operation=operation, seeds=seeds or {})

    def fill_holes(self, object_id: int, edges: list[dict[str, int]], *,
                   triangulate: bool = False, material_slot: int | None = None) -> dict[str, Any]:
        """Cap complete planar source boundary loops atomically."""
        return self.command("mesh.fill_holes", object_id=object_id, edges=edges,
                            triangulate=triangulate, material_slot=material_slot)

    def triangulate_faces(self, object_id: int, face_ids: list[int]) -> dict[str, Any]:
        """Triangulate explicit source faces while preserving corner attributes."""
        return self.command("mesh.triangulate_faces", object_id=object_id, face_ids=face_ids)

    def quadrangulate_faces(self, object_id: int | ObjectHandle,
                           face_ids: list[int]) -> dict[str, Any]:
        """Pair compatible selected triangles into planar quads; preserve seams."""
        return self.command("mesh.quadrangulate_faces", object_id=object_id, face_ids=face_ids)

    def knife(self, object_id: int | ObjectHandle, cuts: list[dict[str, Any]]) -> dict[str, Any]:
        """Cut explicit source faces using vertex or canonical edge-fraction endpoints."""
        return self.command("mesh.knife", object_id=object_id, cuts=cuts)

    def select_vertices(self, object_id: int, vertex_ids: list[int]) -> None:
        self.command("mesh.select_vertices", object_id=object_id, vertex_ids=vertex_ids)

    def select_faces(self, object_id: int, face_ids: list[int]) -> None:
        self.command("mesh.select_faces", object_id=object_id, face_ids=face_ids)

    def clear_selection(self) -> None:
        self.command("scene.clear_selection")

    def delete_faces(self, object_id: int, face_ids: list[int]) -> dict[str, Any]:
        return self.command("mesh.delete_faces", object_id=object_id, face_ids=face_ids)

    def delete_edges(self, object_id: int, edges: list[dict[str, int]]) -> dict[str, Any]:
        return self.command("mesh.delete_edges", object_id=object_id, edges=edges)

    def delete_vertices(self, object_id: int, vertex_ids: list[int]) -> dict[str, Any]:
        return self.command("mesh.delete_vertices", object_id=object_id, vertex_ids=vertex_ids)

    def detach_faces(self, object_id: int | ObjectHandle, face_ids: list[int], *,
                     name: str = "Detached", copy: bool = False) -> dict[str, Any]:
        """Move or copy explicit source faces into a new object atomically.

        The new object keeps the source transform, materials, supported shape
        data, and scoped component IDs. Shared cut-boundary vertices belong to
        both resulting objects. ``copy=True`` leaves the source unchanged;
        moving all faces removes the emptied source object. Both resulting
        modifier stacks must remain valid or the complete edit rejects.

        Returns the new ``object_id`` plus selected face/vertex IDs and source
        topology metadata. Use ``object_handle(result["object_id"])`` for a
        fluent handle to the detached object.
        """
        return self.command("mesh.detach_faces", object_id=object_id,
                            face_ids=face_ids, name=name, copy=copy)

    def attach_objects(self, target_object_id: int | ObjectHandle,
                       object_ids: list[int | ObjectHandle], *,
                       bake_evaluated: bool = False,
                       evaluation_target: str = "viewport") -> dict[str, Any]:
        """Combine explicit source objects into a target and remove the sources.

        Source meshes receive fresh target-local component IDs. Relative
        transforms, UVs, corner normals, and resolved face materials preserve
        the inputs' world-space appearance. The returned remaps identify every
        copied source vertex and face. Input order does not change the result.

        The default source mode keeps the target stack/animation and rejects
        source modifiers, shape keys, or transform keys. ``bake_evaluated=True``
        explicitly snapshots every input's ``evaluation_target`` result
        (``"viewport"`` or ``"render"``) at the current frame
        and clears the target's modifiers, shape keys, and transform tracks.
        Every failure leaves all inputs and history intact.
        """
        return self.command("scene.attach_objects", target_object_id=target_object_id,
                            object_ids=object_ids, bake_evaluated=bake_evaluated,
                            evaluation_target=evaluation_target)

    def merge_vertices(self, object_id: int, vertex_ids: list[int], distance: float) -> dict[str, Any]:
        """Merge selected source vertices within ``distance`` meters.

        Each connected group keeps its lowest stable vertex ID. The result
        reports selected representatives and any face lineage created when a
        weld turns a quad into planar triangles.
        """
        return self.command("mesh.merge_vertices", object_id=object_id,
                            vertex_ids=vertex_ids, distance=distance)

    def mirror(self, object_id: int | ObjectHandle, axis: str = "x", *,
               merge: bool = True, clipping: bool = False, bisect: bool = False,
               merge_distance: float = 0.001) -> dict[str, Any]:
        """Destructively mirror an editable source mesh across a local axis.

        The operation is atomic and undoable. Objects with shape keys or a
        modifier stack are rejected; use :meth:`add_mirror` for a
        non-destructive modifier instead. ``bisect`` retains the positive
        half before reflecting it, while ``clipping`` snaps the mirror plane
        and rejects negative-side source vertices without bisect.
        """
        axis = axis.lower()
        if axis not in {"x", "y", "z"}:
            raise ValueError("mirror axis must be 'x', 'y', or 'z'")
        return self.command("mesh.mirror", object_id=object_id, axis=axis,
                            merge=merge, clipping=clipping, bisect=bisect,
                            merge_distance=merge_distance)

    def dissolve_edges(self, object_id: int | ObjectHandle,
                       edges: list[dict[str, int]]) -> dict[str, Any]:
        """Dissolve connected interior source edges atomically.

        The kernel merges adjacent coplanar face regions while preserving
        compatible surface attributes and retained stable IDs. Concave or
        collinear contours are triangulated when needed. Boundary edges,
        attribute seams, non-planar regions, holes, and ambiguous regions are
        rejected without changing the document. Regions have at most 256
        boundary vertices. Retained corner values survive; changing the
        triangulation can change interpolation inside the surface.
        """
        return self.command("mesh.dissolve_edges", object_id=object_id,
                            edges=edges)

    def dissolve_vertices(self, object_id: int | ObjectHandle,
                          vertex_ids: list[int]) -> dict[str, Any]:
        """Dissolve redundant boundary vertices or supported planar interior fans.

        Surface shape and compatible corner attributes are preserved. Invalid
        targets and incompatible face regions reject the complete operation.
        """
        return self.command("mesh.dissolve_vertices", object_id=object_id,
                            vertex_ids=vertex_ids)

    def set_render_settings(self, settings: dict[str, Any]) -> None:
        self.command("render.settings", settings=settings)

    def apply_light_preset(self, preset: LightPreset) -> dict[str, Any]:
        """Replace world-space lights/environment in one undoable transaction.

        The camera, output dimensions, samples, bounce count, seed, and scene
        content stay unchanged. Presets do not follow the render camera.
        """
        preset = preset.lower()
        if preset not in {"studio", "three_point", "product", "overcast"}:
            raise ValueError("light preset must be 'studio', 'three_point', 'product', or 'overcast'")
        return self.command("render.apply_light_preset", preset=preset)

    def render(self, path: str | Path, *, settings: dict[str, Any] | None = None,
               overwrite: bool = False, frame: float | None = None) -> dict[str, Any]:
        params: dict[str, Any] = {"path": str(path), "overwrite": overwrite}
        if settings is not None:
            params["settings"] = settings
        if frame is not None:
            params["frame"] = frame
        return self.request("project.render", params)

    def render_range(self, output_dir: str | Path, *, start: float | None = None,
                     end: float | None = None, step: float = 1.0,
                     settings: dict[str, Any] | None = None,
                     overwrite: bool = False, format: str = "png") -> dict[str, Any]:
        """Render an inclusive numbered PNG or scene-linear EXR sequence."""
        params: dict[str, Any] = {
            "output_dir": str(output_dir), "step": step, "overwrite": overwrite, "format": format,
        }
        if start is not None:
            params["start"] = start
        if end is not None:
            params["end"] = end
        if settings is not None:
            params["settings"] = settings
        return self.request("project.render_range", params)

    def render_start(self, path: str | Path, *, settings: dict[str, Any] | None = None,
                     overwrite: bool = False, frame: float | None = None) -> dict[str, Any]:
        """Start a PNG or scene-linear EXR render inferred from the path extension."""
        params: dict[str, Any] = {"path": str(path), "overwrite": overwrite}
        if settings is not None:
            params["settings"] = settings
        if frame is not None:
            params["frame"] = frame
        return self.request("render.job.start", params)

    def render_range_start(self, output_dir: str | Path, *, start: float | None = None,
                           end: float | None = None, step: float = 1.0,
                           settings: dict[str, Any] | None = None,
                           overwrite: bool = False, format: str = "png") -> dict[str, Any]:
        """Start a non-blocking numbered PNG or scene-linear EXR sequence."""
        params: dict[str, Any] = {
            "output_dir": str(output_dir), "step": step, "overwrite": overwrite, "format": format,
        }
        if start is not None:
            params["start"] = start
        if end is not None:
            params["end"] = end
        if settings is not None:
            params["settings"] = settings
        return self.request("render.job.start", params)

    def render_job(self, job_id: str) -> dict[str, Any]:
        """Read progress, result, or error for an asynchronous render job."""
        return self.request("render.job.status", {"job_id": job_id})

    def cancel_render(self, job_id: str) -> dict[str, Any]:
        """Request cancellation of an asynchronous render job."""
        return self.request("render.job.cancel", {"job_id": job_id})

    def wait_render(self, job_id: str, *, poll_interval: float = 0.05,
                    timeout: float | None = None) -> dict[str, Any]:
        """Poll an asynchronous render until it completes, fails, or is cancelled."""
        started = time.monotonic()
        while True:
            status = self.render_job(job_id)
            if status["state"] in {"completed", "failed", "cancelled"}:
                return status
            if timeout is not None and time.monotonic() - started >= timeout:
                raise TimeoutError(f"EZEE render job timed out: {job_id}")
            time.sleep(max(0.0, poll_interval))

    def export_gltf(self, path: str | Path) -> dict[str, Any]:
        """Export the evaluated render scene to self-contained .gltf or binary .glb."""
        return self.request("project.export_gltf", {"path": str(path)})

    def import_gltf(self, path: str | Path) -> dict[str, Any]:
        """Import supported glTF 2.0 scene data from .gltf or .glb."""
        return self.request("project.import_gltf", {
            "project_id": self.project_id,
            "expected_revision": self.revision,
            "path": str(path),
        })

    def import_obj(self, path: str | Path, *, meters_per_unit: float = 1.0,
                   up_axis: str = "z") -> dict[str, Any]:
        """Import OBJ into meters/Z-up with an explicit positive unit scale and source up-axis."""
        return self.request("project.import_obj", {
            "project_id": self.project_id,
            "expected_revision": self.revision,
            "path": str(path),
            "options": {"meters_per_unit": meters_per_unit, "up_axis": up_axis},
        })

    def set_frame(self, frame: float) -> None:
        """Set the scene evaluation frame used by viewport, inspection, and render."""
        self.command("animation.set_frame", frame=frame)

    def set_animation_settings(self, settings: dict[str, Any]) -> None:
        self.command("animation.set_settings", settings=settings)

    def insert_transform_keyframe(self, object_id: int, frame: float) -> None:
        """Key the object's current transform at a frame."""
        self.command("animation.insert_transform_keyframe", object_id=object_id, frame=frame)

    def set_transform_keyframe(self, object_id: int, frame: float,
                               transform: dict[str, Any],
                               interpolation: str = "linear") -> None:
        self.command("animation.set_transform_keyframe", object_id=object_id,
                     keyframe={"frame": frame, "transform": transform,
                               "interpolation": interpolation})

    def remove_transform_keyframe(self, object_id: int, frame: float) -> None:
        self.command("animation.remove_transform_keyframe", object_id=object_id, frame=frame)

    def set_property_keyframe(self, target: PropertyTarget, frame: float,
                              value: PropertyValue,
                              interpolation: str = "linear") -> dict[str, Any]:
        """Key one supported modifier or shared-material property.

        Targets use ``{"type": "modifier", "object_id": ..., "modifier_id": ...,
        "property": ...}`` or ``{"type": "material", "material": ..., "property": ...}``.
        Values are scalar numbers, booleans, or RGB arrays as required by the
        property. Base values stay editable; keys override them at evaluation.
        """
        return self.command("animation.set_property_keyframe", target=target,
                            keyframe={"frame": frame, "value": value,
                                      "interpolation": interpolation})

    def insert_property_keyframe(self, target: PropertyTarget,
                                 frame: float) -> dict[str, Any]:
        """Key the property's evaluated value at the specified frame."""
        return self.command("animation.insert_property_keyframe", target=target, frame=frame)

    def remove_property_keyframe(self, target: PropertyTarget,
                                 frame: float) -> dict[str, Any]:
        """Remove one key; removing the final key restores the base value."""
        return self.command("animation.remove_property_keyframe", target=target, frame=frame)

    def clear_property_track(self, target: PropertyTarget) -> dict[str, Any]:
        """Remove the entire property's track and restore its base value."""
        return self.command("animation.clear_property_track", target=target)

    def set_modifier_keyframe(self, object_id: int | ObjectHandle, modifier_id: int,
                              property: ModifierProperty, frame: float,
                              value: PropertyValue,
                              interpolation: str = "linear") -> dict[str, Any]:
        """Key one property on an explicitly scoped modifier."""
        return self.set_property_keyframe(
            {"type": "modifier", "object_id": object_id,
             "modifier_id": modifier_id, "property": property}, frame, value, interpolation)

    def insert_modifier_keyframe(self, object_id: int | ObjectHandle, modifier_id: int,
                                 property: ModifierProperty, frame: float) -> dict[str, Any]:
        return self.insert_property_keyframe(
            {"type": "modifier", "object_id": object_id,
             "modifier_id": modifier_id, "property": property}, frame)

    def remove_modifier_keyframe(self, object_id: int | ObjectHandle, modifier_id: int,
                                 property: ModifierProperty, frame: float) -> dict[str, Any]:
        return self.remove_property_keyframe(
            {"type": "modifier", "object_id": object_id,
             "modifier_id": modifier_id, "property": property}, frame)

    def clear_modifier_track(self, object_id: int | ObjectHandle, modifier_id: int,
                             property: ModifierProperty) -> dict[str, Any]:
        return self.clear_property_track(
            {"type": "modifier", "object_id": object_id,
             "modifier_id": modifier_id, "property": property})

    def set_material_keyframe(self, material: str, property: MaterialProperty, frame: float,
                              value: PropertyValue,
                              interpolation: str = "linear") -> dict[str, Any]:
        """Key a shared material property for all users of that material."""
        return self.set_property_keyframe(
            {"type": "material", "material": material, "property": property},
            frame, value, interpolation)

    def insert_material_keyframe(self, material: str, property: MaterialProperty,
                                 frame: float) -> dict[str, Any]:
        return self.insert_property_keyframe(
            {"type": "material", "material": material, "property": property}, frame)

    def remove_material_keyframe(self, material: str, property: MaterialProperty,
                                 frame: float) -> dict[str, Any]:
        return self.remove_property_keyframe(
            {"type": "material", "material": material, "property": property}, frame)

    def clear_material_track(self, material: str, property: MaterialProperty) -> dict[str, Any]:
        return self.clear_property_track(
            {"type": "material", "material": material, "property": property})

    def add_shape_key(self, object_id: int, name: str) -> int:
        return self.command("animation.add_shape_key", object_id=object_id,
                            name=name)["shape_key_id"]

    def set_shape_key_vertices(self, object_id: int, shape_key_id: int,
                               vertices: list[dict[str, Any]]) -> None:
        self.command("animation.set_shape_key_vertices", object_id=object_id,
                     shape_key_id=shape_key_id, vertices=vertices)

    def bridge_edge_loops(self, object_id: int, edges: list[dict[str, int]], *,
                          spans: int = 1, twist: int = 0, taper: float = 1.0) -> dict[str, Any]:
        """Join two complete boundary loops; taper scales middle rings only."""
        return self.command("mesh.bridge_edge_loops", object_id=object_id, edges=edges,
                            spans=spans, twist=twist, taper=taper)["change"]

    def connect_edges(self, object_id: int | ObjectHandle, edges: list[dict[str, int]], *,
                      segments: int = 1, slide: float = 0.0) -> dict[str, Any]:
        """Split selected edges and connect faces with exactly two selected edges."""
        return self.command("mesh.connect_edges", object_id=object_id, edges=edges,
                            segments=segments, slide=slide)["change"]

    def transform_shape_key(self, object_id: int, shape_key_id: int,
                            targets: dict[str, Any], transform: dict[str, Any], *,
                            space: str = "local", pivot: list[float] | None = None) -> dict[str, Any]:
        """Edit one shape target's selected components without changing the basis.

        The operation uses the object's animated transform for world-space
        edits, preserves sparse target semantics by materializing the complete
        target, and remains one atomic undoable command.
        """
        return self.command("animation.transform_shape_key", object_id=object_id,
                            shape_key_id=shape_key_id, targets=targets,
                            transform=transform, space=space, pivot=pivot)

    def set_shape_key(self, object_id: int, shape_key: dict[str, Any]) -> None:
        self.command("animation.set_shape_key", object_id=object_id, shape_key=shape_key)

    def set_shape_key_keyframe(self, object_id: int, shape_key_id: int,
                               frame: float, weight: float,
                               interpolation: str = "linear") -> None:
        self.command("animation.set_shape_key_keyframe", object_id=object_id,
                     shape_key_id=shape_key_id, frame=frame, weight=weight,
                     interpolation=interpolation)

    def remove_shape_key(self, object_id: int, shape_key_id: int) -> None:
        self.command("animation.remove_shape_key", object_id=object_id,
                     shape_key_id=shape_key_id)

    def remove_shape_key_keyframe(self, object_id: int, shape_key_id: int,
                                  frame: float) -> None:
        self.command("animation.remove_shape_key_keyframe", object_id=object_id,
                     shape_key_id=shape_key_id, frame=frame)

    def uv_box_project(self, object_id: int, tiles_per_meter: float = 1.0) -> None:
        self.command("mesh.uv_box_project", object_id=object_id, tiles_per_meter=tiles_per_meter)

    def uv_set(self, object_id: int, faces: list[dict[str, Any]]) -> None:
        self.command("mesh.uv_set", object_id=object_id, faces=faces)

    def uv_transform(self, object_id: int | ObjectHandle, face_ids: list[int] | None = None, *,
                      translation: list[float] | None = None,
                      rotation_degrees: float = 0.0,
                      scale: list[float] | None = None,
                      pivot: list[float] | None = None) -> dict[str, Any]:
        """Move, rotate, or scale existing source UV0 corners atomically.

        Omit ``face_ids`` to transform every mapped face. Explicit face IDs must
        exist and have UV0. Scale about ``pivot``, rotate counterclockwise in
        bottom-left UV space, then translate. Negative scales mirror UVs;
        zero scale is rejected. Geometry and component IDs stay unchanged.
        """
        return self.command("mesh.uv_transform", object_id=object_id,
                            face_ids=[] if face_ids is None else face_ids,
                            translation=[0.0, 0.0] if translation is None else translation,
                            rotation_degrees=rotation_degrees,
                            scale=[1.0, 1.0] if scale is None else scale,
                            pivot=[0.0, 0.0] if pivot is None else pivot)

    def uv_pack_islands(self, object_id: int | ObjectHandle,
                        face_ids: list[int] | None = None, *,
                        padding: float = 0.04) -> dict[str, Any]:
        """Pack connected source UV0 islands as intact units into a 0–1 grid.

        Omit ``face_ids`` to pack every mapped island. An explicit scope must
        contain complete islands; a partial island rejects atomically. Each
        island receives one uniform scale and translation, preserving its
        aspect ratio and seams. Padding is a fraction of each cell per side.
        """
        return self.command("mesh.uv_pack_islands", object_id=object_id,
                            face_ids=[] if face_ids is None else face_ids,
                            padding=padding)

    def uv_unwrap_conformal(self, object_id: int | ObjectHandle,
                            face_ids: list[int] | None = None) -> dict[str, Any]:
        """Conformally flatten complete mapped open disk UV0 charts.

        Omit ``face_ids`` for all mapped charts. Existing UV seams cut chart
        vertices; explicit selections must include complete charts. Closed,
        pinched, partial, degenerate, nonconvergent, or folded charts reject
        atomically. Topology, corner normals, materials and other charts stay
        unchanged. Use UV island packing separately after unwrapping.
        """
        return self.command("mesh.uv_unwrap_conformal", object_id=object_id,
                            face_ids=[] if face_ids is None else face_ids)

    def uv_clear(self, object_id: int) -> None:
        self.command("mesh.uv_clear", object_id=object_id)

    def create_material(self, material: dict[str, Any]) -> str:
        return self.command("material.create", material=material)["name"]

    def set_material(self, name: str, material: dict[str, Any]) -> dict[str, Any]:
        """Replace all material values; rename also updates every object user."""
        return self.command("material.set", name=name, material=material)

    def remove_material(self, name: str, *, unassign: bool = False) -> dict[str, Any]:
        return self.command("material.remove", name=name, unassign=unassign)

    def assign_material(self, object_id: int, name: str) -> None:
        self.command("material.assign", object_id=object_id, material=name)

    def unassign_material(self, object_id: int) -> None:
        self.command("material.unassign", object_id=object_id)

    def add_material_slot(self, object_id: int, material: str) -> None:
        """Append an existing material to an object's ordered face slots."""
        self.command("material.add_slot", object_id=object_id, material=material)

    def remove_material_slot(self, object_id: int, slot: int) -> None:
        """Remove a face slot; its faces return to the object fallback."""
        self.command("material.remove_slot", object_id=object_id, slot=slot)

    def assign_face_material(self, object_id: int, face_ids: list[int], slot: int) -> None:
        """Assign one object material slot to explicit source faces."""
        self.command("material.assign_faces", object_id=object_id,
                     face_ids=face_ids, slot=slot)

    def clear_face_material(self, object_id: int, face_ids: list[int]) -> None:
        """Clear explicit face slots and restore object fallback material."""
        self.command("material.clear_faces", object_id=object_id, face_ids=face_ids)

    def batch(self, commands: list[dict[str, Any]], *, dry_run: bool = False) -> dict[str, Any]:
        return self.request("command.execute", {
            "project_id": self.project_id, "expected_revision": self.revision,
            "commands": commands, "dry_run": dry_run,
            "origin": {"client": "python", "action": commands[0]["command"] if len(commands) == 1 else "command.batch"},
        })

    def command(self, command_name: str, /, **args: Any) -> dict[str, Any]:
        payload = {"command": command_name}
        if args:
            payload["args"] = args
        return self.batch([payload])["results"][0]["data"]

    def create_cube(self, name: str = "Cube", size: float = 2.0) -> ObjectHandle:
        return self.object_handle(self.command("scene.create_cube", name=name, size=size)["id"])

    def create_plane(self, name: str = "Plane", width: float = 2.0,
                     length: float | None = None, *, segments_x: int = 1,
                     segments_y: int = 1) -> ObjectHandle:
        """Create a centered +Z XY plane/grid with deterministic UV0."""
        if length is None:
            length = width
        return self.object_handle(self.command(
            "scene.create_plane", name=name, width=width, length=length,
            segments_x=segments_x, segments_y=segments_y)["id"])

    def create_cylinder(self, name: str = "Cylinder", radius: float = 1.0,
                        depth: float = 2.0, *, segments: int = 32,
                        height_segments: int = 1, capped: bool = True) -> ObjectHandle:
        """Create a centered Z-up cylinder with side/cap UV0 coordinates."""
        return self.object_handle(self.command(
            "scene.create_cylinder", name=name, radius=radius, depth=depth,
            segments=segments, height_segments=height_segments,
            capped=capped)["id"])

    def create_uv_sphere(self, name: str = "Sphere", radius: float = 1.0,
                         *, segments: int = 32, rings: int = 16) -> ObjectHandle:
        """Create a centered UV sphere with shared latitude rings."""
        return self.object_handle(self.command(
            "scene.create_uv_sphere", name=name, radius=radius,
            segments=segments, rings=rings)["id"])

    def extrude(self, object_id: int, face_ids: list[int], distance: float, *,
                individual: bool = False, direction: list[float] | None = None) -> list[int]:
        """Extrude a region, or each face independently, in object-local space.

        Omit direction for source surface normals. An explicit direction is
        normalized, so distance always controls the signed displacement.
        """
        if not individual and direction is None:
            return self.command("mesh.extrude", object_id=object_id, face_ids=face_ids,
                                distance=distance)["change"]["selected_faces"]
        return self.command("mesh.extrude_options", object_id=object_id, face_ids=face_ids,
                            distance=distance, individual=individual,
                            direction=direction)["change"]["selected_faces"]

    def freeze_transforms(self, object_id: int | ObjectHandle, *,
                          bake_animation: bool = False) -> dict[str, Any]:
        """Reset object TRS while preserving its pose with a final XForm.

        The source cage, existing modifiers and animated shape keys remain
        editable. Object transform keys require explicit bake_animation=True;
        this samples the current frame and clears only those transform keys.
        The result contains object_id, optional modifier_id and animation_baked.
        """
        return self.command("scene.freeze_transforms", object_id=object_id,
                            bake_animation=bake_animation)

    def reset_transforms(self, object_id: int | ObjectHandle, *,
                         clear_animation: bool = False) -> dict[str, Any]:
        """Set object TRS to identity without changing its cage or stack.

        This changes world placement. Object transform keys require explicit
        clear_animation=True; shape keys and their weight tracks are retained.
        Returns object_id and animation_cleared.
        """
        return self.command("scene.reset_transforms", object_id=object_id,
                            clear_animation=clear_animation)

    def freeze_transform_channels(self, object_id: int | ObjectHandle, *,
                                  translation: bool = True, rotation: bool = True,
                                  scale: bool = True,
                                  bake_animation: bool = False) -> dict[str, Any]:
        """Freeze selected TRS groups while retaining the current world pose.

        Select at least one group. Unselected sampled channels remain exact.
        Explicit baking samples all TRS and clears object transform keys.
        Returns channels, modifier_ids and animation_baked.
        """
        return self.command("scene.freeze_transform_channels", object_id=object_id,
                            channels={"translation": translation, "rotation": rotation,
                                      "scale": scale}, bake_animation=bake_animation)

    def reset_transform_channels(self, object_id: int | ObjectHandle, *,
                                 translation: bool = True, rotation: bool = True,
                                 scale: bool = True,
                                 clear_animation: bool = False) -> dict[str, Any]:
        """Reset selected TRS groups; other sampled channels remain exact.

        Select at least one group. Explicit animation clearing snapshots all
        TRS before removing object transform keys; shape animation remains.
        """
        return self.command("scene.reset_transform_channels", object_id=object_id,
                            channels={"translation": translation, "rotation": rotation,
                                      "scale": scale}, clear_animation=clear_animation)

    def transform_components(self, object_id: int, targets: dict[str, Any],
                             transform: dict[str, Any], *, space: str = "local",
                             pivot: list[float] | None = None) -> dict[str, Any]:
        """Affine-edit explicit vertices/edges/faces once; retain topology and UVs.

        Omit pivot for the mean of unique source vertices. World space uses the
        object's animated transform at the current frame. Shape targets follow
        their edited basis. See docs/MODELING_TRANSFORMS.md.
        """
        return self.command("mesh.transform_components", object_id=object_id,
                            targets=targets, transform=transform, space=space, pivot=pivot)

    def inset(self, object_id: int, face_ids: list[int], amount: float, *,
              percentage: bool = False, individual: bool = True) -> list[int]:
        """Inset individual faces or connected coplanar convex regions.

        With percentage=True, amount is a linear shrink fraction in (0,1):
        0.25 retains 75% of each face or region's dimensions.
        """
        if individual and not percentage:
            return self.command("mesh.inset", object_id=object_id, face_ids=face_ids,
                                amount=amount)["change"]["selected_faces"]
        return self.command("mesh.inset_options", object_id=object_id, face_ids=face_ids,
                            amount=amount, percentage=percentage,
                            individual=individual)["change"]["selected_faces"]

    def select_edges(self, object_id: int, edges: list[dict[str, int]]) -> None:
        self.command("mesh.select_edges", object_id=object_id, edges=edges)

    def loop_cut(self, object_id: int, edge: dict[str, int], position: float = 0.5) -> dict[str, Any]:
        """Cut a full quad strip/ring, returning selection and topology mappings.

        Position is measured from the seed's lower endpoint ID and propagated
        across quads. Reversing from/to does not reverse the offset. Non-quads
        on the path reject the whole edit. Read edges() after topology edits.
        """
        return self.command("mesh.loop_cut", object_id=object_id, edge=edge,
                            position=position)["change"]

    def loop_cut_multiple(self, object_id: int, edge: dict[str, int], count: int = 2,
                          slide: float = 0.0) -> dict[str, Any]:
        """Insert 1-64 evenly spaced cuts and select every inserted loop.

        Slide is a fraction of one spacing interval in [-0.99, 0.99]; positive
        values move toward the seed's higher-ID endpoint. For count > 1 the
        edge_chains result maps each original edge directly to every final
        inserted vertex and segment. Invalid paths reject the entire edit.
        """
        return self.command("mesh.loop_cut_multiple", object_id=object_id, edge=edge,
                            count=count, slide=slide)["change"]

    def loop_cut_offset(self, object_id: int, edge: dict[str, int], count: int = 2,
                        offset: float = 0.0) -> dict[str, Any]:
        """Insert evenly spaced cuts with a signed absolute offset in meters.

        ``offset`` moves every centered cut along the seed's lower-to-higher
        endpoint direction. The same offset is converted per crossed edge, so
        it remains a distance when a strip contains edges of different lengths.
        All resulting cuts must stay inside the source edge; invalid input is
        rejected atomically.
        """
        return self.command("mesh.loop_cut_offset", object_id=object_id, edge=edge,
                            count=count, offset=offset)["change"]

    def slide_edges(self, object_id: int, edges: list[dict[str, int]],
                    factor: float) -> dict[str, Any]:
        """Slide complete existing quad loops or boundary-ended chains.

        Factor is a signed fraction of each adjacent rail in [-0.99, 0.99].
        Direction follows deterministic path orientation, independent of edge
        ordering or reversed endpoints. Topology, IDs, UVs, materials and
        selection are preserved; shape-key cages follow the same rails.
        Returns {object_id, vertex_ids, face_ids, pivot}.
        """
        return self.command("mesh.slide_edges", object_id=object_id, edges=edges,
                            factor=factor)

    def bevel(self, object_id: int, width: float, *, segments: int = 1,
              profile: float = 0.5, miter: str = "auto",
              clamp_overlap: bool = False,
              profile_curve: list[list[float]] | None = None) -> dict[str, Any]:
        """Destructively bevel all edges: 1-16 segments, profile 0.05-0.95.

        Profile .5 is circular; one segment is flat. Rounded all-edge input
        must have convex, non-coplanar edges. Miter is auto, patch or sharp.
        Nondefault miter/clamp or a supplied curve uses the options command,
        returning requested_width, effective_width and clamped with topology data.
        Default calls keep the legacy command/result unchanged.

        profile_curve is 2-17 normalized [x,y] setback coefficient pairs, from
        [1,0] to [0,1], with strictly decreasing x/increasing y and clockwise
        convex turns. segments must be len(profile_curve)-1. The shared Rust
        engine validates the curve and rejects unsupported profiles atomically.
        """
        if miter != "auto" or clamp_overlap or profile_curve is not None:
            options = {"miter": miter, "clamp_overlap": clamp_overlap}
            if profile_curve is not None:
                options["profile_curve"] = profile_curve
            return self.command("mesh.bevel_options", object_id=object_id, width=width,
                                segments=segments, profile=profile, **options)
        return self.command("mesh.bevel", object_id=object_id, width=width,
                            segments=segments, profile=profile)

    def add_bevel(self, object_id: int | ObjectHandle, width: float, *, name: str = "Bevel",
                  segments: int = 1, profile: float = 0.5,
                  edge_mask: list[dict[str, int]] | None = None,
                  vertex_mask: list[int] | None = None, miter: str = "auto",
                  clamp_overlap: bool = False,
                  profile_curve: list[list[float]] | None = None,
                  boundary_mode: BevelBoundaryMode = "closed_only") -> ModifierHandle:
        """Add a non-destructive bevel modifier.

        Empty masks bevel all edges. Supply exactly one mask to target explicit
        input edges or vertices at this stack position, independent of selection.
        In closed_only mode, vertex masks require one segment/profile .5;
        edge masks support the full bounded segment/profile range.
        Commands canonicalize/sort references; duplicate or mixed masks reject.
        Nondefault miter/clamp or a supplied profile_curve uses
        modifier.add_bevel_options. Curves follow bevel()'s normalized sampled
        profile contract. Closed-only vertex masks require the default miter
        and clamp settings and no custom curve.

        boundary_mode="open_interior_edges" accepts selected two-face interior
        edges on an open manifold mesh; a nonempty edge_mask is required.
        boundary_mode="boundary_vertices" rounds selected planar boundary
        vertex fans and requires a nonempty vertex_mask. One-face edges are
        never given a guessed second face. Both modes use the options command;
        the default closed_only mode retains the legacy routing and restrictions.
        """
        arguments = {"object_id": object_id, "name": name, "width": width,
                     "segments": segments, "profile": profile,
                     "edge_mask": edge_mask or [], "vertex_mask": vertex_mask or []}
        if (miter != "auto" or clamp_overlap or profile_curve is not None
                or boundary_mode != "closed_only"):
            arguments.update(miter=miter, clamp_overlap=clamp_overlap)
            if boundary_mode != "closed_only":
                arguments["boundary_mode"] = boundary_mode
            if profile_curve is not None:
                arguments["profile_curve"] = profile_curve
            command_name = "modifier.add_bevel_options"
        else:
            command_name = "modifier.add_bevel"
        result = self.command(command_name, **arguments)
        return ModifierHandle(self.object_handle(object_id), result["modifier_id"])

    def add_mirror(self, object_id: int | ObjectHandle, axis: str = "x", *, name: str = "Mirror",
                   merge: bool = True, clipping: bool = False, bisect: bool = False,
                   merge_distance: float = 0.001) -> ModifierHandle:
        """Add a non-destructive object-local Mirror modifier.

        ``axis`` is ``"x"``, ``"y"``, or ``"z"``. Bisect keeps the positive
        half of the source before reflecting it; clipping requires that source
        geometry already lies on the positive side and snaps the plane.
        """
        axis = axis.lower()
        if axis not in {"x", "y", "z"}:
            raise ValueError("mirror axis must be 'x', 'y', or 'z'")
        result = self.command("modifier.add_mirror", object_id=object_id, name=name,
                              axis=axis, merge=merge, clipping=clipping, bisect=bisect,
                              merge_distance=merge_distance)
        return ModifierHandle(self.object_handle(object_id), result["modifier_id"])

    def add_boolean(self, object_id: int | ObjectHandle,
                    operand_object_id: int | ObjectHandle, *, name: str = "Boolean",
                    operation: str = "difference",
                    operand_material_slot: int | None = None) -> ModifierHandle:
        """Append a live scene Boolean while keeping both sources editable.

        ``operation`` is union, intersection, or ordered target-minus-operand
        difference. The operand is evaluated at the same frame and visibility
        target, then transformed into this object's local space. Its faces use
        ``operand_material_slot`` in this target's material table; None uses
        the target's fallback material. Missing/cyclic references, unsupported
        contacts and ambiguous geometry reject atomically.
        """
        operation = operation.lower()
        if operation not in {"union", "intersection", "difference"}:
            raise ValueError("Boolean operation must be 'union', 'intersection', or 'difference'")
        result = self.command("modifier.add_boolean", object_id=object_id, name=name,
                              operand_object_id=operand_object_id, operation=operation,
                              operand_material_slot=operand_material_slot)
        return ModifierHandle(self.object_handle(object_id), result["modifier_id"])

    def add_simple_deform(self, object_id: int | ObjectHandle, *,
                          mode: SimpleDeformMode = "bend", axis: SimpleDeformAxis = "z",
                          angle_degrees: float = 45.0, factor: float = 0.0,
                          length: float = 2.0,
                          origin: list[float] | None = None,
                          limits: list[float] | None = None,
                          falloff: float = 0.0,
                          name: str = "Simple Deform") -> ModifierHandle:
        """Add a bounded object-local Bend, Twist, or Taper modifier.

        ``axis`` selects the object-local deformation axis. ``origin`` and
        ``length`` are explicit object-local coordinates; no bounding-box
        normalization is performed. Bend/Twist use ``angle_degrees`` and
        Taper uses ``factor``. Both channels remain keyable through the
        modifier handle's property helpers. Optional ``limits=[lower, upper]``
        measures axial meters from ``origin``; deformation starts at the lower
        limit and continues with a fixed terminal deformation above the upper
        limit. ``falloff`` is the smooth entry/exit ramp width in meters and
        must not exceed half the interval span. Omitted limits and zero falloff
        retain the original unbounded command representation.
        """
        mode = mode.lower()
        axis = axis.lower()
        if mode not in {"bend", "twist", "taper"}:
            raise ValueError("simple deform mode must be 'bend', 'twist', or 'taper'")
        if axis not in {"x", "y", "z"}:
            raise ValueError("simple deform axis must be 'x', 'y', or 'z'")
        arguments: dict[str, Any] = {
            "object_id": object_id, "name": name, "mode": mode, "axis": axis,
            "angle_degrees": angle_degrees, "factor": factor, "length": length,
            "origin": [0.0, 0.0, 0.0] if origin is None else origin,
        }
        if limits is not None:
            arguments["limits"] = limits
        if falloff != 0.0:
            arguments["falloff"] = falloff
        result = self.command("modifier.add_simple_deform", **arguments)
        return ModifierHandle(self.object_handle(object_id), result["modifier_id"])

    def add_array(self, object_id: int | ObjectHandle, count: int = 2, *, name: str = "Array",
                  offset: list[float] | None = None,
                  object_offset: dict[str, Any] | None = None) -> ModifierHandle:
        """Add a non-destructive linear Array modifier.

        ``offset`` is a constant object-local translation per copy. The
        optional ``object_offset`` transform is repeatedly applied for each
        successive copy, which covers rotation, scale, and transform-object
        style arrays without introducing a scene dependency cycle.
        """
        values = offset if offset is not None else [0.0, 0.0, 0.0]
        transform = object_offset if object_offset is not None else {
            "translation": [0.0, 0.0, 0.0],
            "rotation_degrees": [0.0, 0.0, 0.0],
            "scale": [1.0, 1.0, 1.0],
        }
        result = self.command("modifier.add_array", object_id=object_id, name=name,
                              count=count, offset=values, object_offset=transform)
        return ModifierHandle(self.object_handle(object_id), result["modifier_id"])

    def add_solidify(self, object_id: int | ObjectHandle, thickness: float, *, name: str = "Solidify",
                     offset: float = 0.0) -> ModifierHandle:
        """Add a non-destructive constant-thickness shell modifier.

        ``offset=0`` centers the source surface, ``-1`` keeps it on the outer
        surface, and ``1`` keeps it on the inner surface. Boundary edges are
        capped by generated side triangles.
        """
        result = self.command("modifier.add_solidify", object_id=object_id,
                              name=name, thickness=thickness, offset=offset)
        return ModifierHandle(self.object_handle(object_id), result["modifier_id"])

    def add_subdivision(self, object_id: int | ObjectHandle, levels: int = 1, *,
                        name: str = "Subdivision", render_levels: int | None = None) -> ModifierHandle:
        """Add a non-destructive Catmull-Clark subdivision modifier.

        ``levels`` and ``render_levels`` are bounded to 0-4 by the shared
        command schema. If ``render_levels`` is omitted it follows ``levels``.
        """
        final_render_levels = levels if render_levels is None else render_levels
        result = self.command("modifier.add_subdivision", object_id=object_id,
                              name=name, levels=levels,
                              render_levels=final_render_levels)
        return ModifierHandle(self.object_handle(object_id), result["modifier_id"])

    def add_transform(self, object_id: int | ObjectHandle, transform: dict[str, Any], *,
                      name: str = "XForm") -> ModifierHandle:
        """Append an editable TRS modifier in object-local stack space.

        Positions use scale/rotation/translation order and authored corner
        normals use the inverse transpose. UVs, topology and IDs stay intact.
        """
        result = self.command("modifier.add_transform", object_id=object_id,
                              name=name, transform=transform)
        return ModifierHandle(self.object_handle(object_id), result["modifier_id"])

    def add_weighted_normal(self, object_id: int | ObjectHandle, strength: float = 1.0, *,
                            name: str = "Weighted Normal") -> ModifierHandle:
        """Add a non-destructive area-weighted corner-normal modifier.

        ``strength=0`` keeps flat face normals and ``strength=1`` uses the
        fully area-weighted result. The modifier affects viewport and render
        targets independently through the shared stack controls.
        """
        result = self.command("modifier.add_weighted_normal", object_id=object_id,
                              name=name, strength=strength)
        return ModifierHandle(self.object_handle(object_id), result["modifier_id"])

    def bevel_edges(self, object_id: int, edges: list[dict[str, int]], width: float,
                    *, segments: int = 1, profile: float = 0.5,
                    miter: str = "auto", clamp_overlap: bool = False,
                    profile_curve: list[list[float]] | None = None,
                    allow_open: bool = False) -> dict[str, Any]:
        """Bevel convex source edges on a closed mesh with 1-16 segments.

        Profile is 0.05-0.95: .5 circular, lower flatter, higher fuller.
        One segment remains a flat chamfer independent of profile.

        Connected edge runs and three-edge corner miters are supported. Width
        must keep the local source fan clear of the cut plane. Returns
        {object_id, change}; rediscover edges afterward. Nondefault miter/clamp
        uses mesh.bevel_edges_options and also reports requested/effective
        width and whether clamping occurred. Miter is auto, patch or sharp.
        A supplied profile_curve follows bevel()'s sampled profile contract and
        selects the same options command, even with the default miter/clamp.

        allow_open=True selects mesh.bevel_edges_open and returns BevelApplied
        width metadata. Targets still need two incident faces; one-face boundary
        edges reject. The open manifold's unrelated boundary remains open.
        """
        if allow_open or miter != "auto" or clamp_overlap or profile_curve is not None:
            options = {"miter": miter, "clamp_overlap": clamp_overlap}
            if profile_curve is not None:
                options["profile_curve"] = profile_curve
            command_name = "mesh.bevel_edges_open" if allow_open else "mesh.bevel_edges_options"
            return self.command(command_name, object_id=object_id,
                                edges=edges, width=width, segments=segments,
                                profile=profile, **options)
        return self.command("mesh.bevel_edges", object_id=object_id, edges=edges,
                            width=width, segments=segments, profile=profile)

    def bevel_vertices(self, object_id: int, vertex_ids: list[int], width: float,
                       *, segments: int = 1, profile: float = 0.5,
                       boundary: bool = False, clamp_overlap: bool = False,
                       profile_curve: list[list[float]] | None = None) -> dict[str, Any]:
        """Chamfer selected convex source vertices on a closed mesh.

        Closed mode supports one or more convex vertices, one segment, and
        midpoint profile. Adjacent vertices are accepted when their edge span
        remains larger than twice the width. Returns {object_id, change}.

        boundary=True instead rounds/chamfers explicit planar boundary vertex
        fans with 1-16 segments and the bounded scalar or sampled profile.
        Returns BevelApplied width metadata. clamp_overlap and profile_curve
        require boundary=True; omitted options preserve the legacy closed path.
        """
        if boundary:
            options: dict[str, Any] = {"clamp_overlap": clamp_overlap}
            if profile_curve is not None:
                options["profile_curve"] = profile_curve
            return self.command("mesh.bevel_boundary_vertices", object_id=object_id,
                                vertex_ids=vertex_ids, width=width,
                                segments=segments, profile=profile, **options)
        if clamp_overlap or profile_curve is not None:
            raise ValueError("clamp_overlap and profile_curve require boundary=True")
        return self.command("mesh.bevel_vertices", object_id=object_id,
                            vertex_ids=vertex_ids, width=width,
                            segments=segments, profile=profile)

    def modifier_set(self, object_id: int, modifier: dict[str, Any]) -> int:
        result = self.command("modifier.set", object_id=object_id, modifier=modifier)
        return result["modifier_id"]

    def modifier_remove(self, object_id: int, modifier_id: int) -> int:
        result = self.command("modifier.remove", object_id=object_id,
                              modifier_id=modifier_id)
        return result["modifier_id"]

    def modifier_move(self, object_id: int, modifier_id: int, index: int) -> int:
        result = self.command("modifier.move", object_id=object_id,
                              modifier_id=modifier_id, index=index)
        return result["modifier_id"]

    def modifier_apply(self, object_id: int, modifier_id: int,
                       target: str = "viewport") -> dict[str, Any]:
        return self.command("modifier.apply", object_id=object_id,
                            modifier_id=modifier_id, target=target)

    def save(self, path: str | Path) -> dict[str, Any]:
        return self.request("project.save", {
            "project_id": self.project_id, "expected_revision": self.revision, "path": str(path),
        })

    def undo(self) -> dict[str, Any]:
        return self.request("history.undo", {
            "project_id": self.project_id, "expected_revision": self.revision,
            "origin": {"client": "python", "action": "history.undo"},
        })

    def redo(self) -> dict[str, Any]:
        return self.request("history.redo", {
            "project_id": self.project_id, "expected_revision": self.revision,
            "origin": {"client": "python", "action": "history.redo"},
        })

    def close(self) -> None:
        if self._closed:
            return
        self._closed = True
        if self._writer and not self._writer.closed:
            self._writer.close()
        if self._socket is not None:
            try:
                self._socket.shutdown(socket.SHUT_RDWR)
            except OSError:
                pass
            self._socket.close()
        elif self._process is not None:
            try:
                self._process.wait(timeout=2)
            except subprocess.TimeoutExpired:
                self._process.terminate()
                self._process.wait(timeout=2)
        if self._reader:
            self._reader.join(timeout=2)
        if self._reader_stream and not self._reader_stream.closed:
            self._reader_stream.close()

    def __enter__(self) -> Client:
        return self

    def __exit__(self, *_: Any) -> None:
        self.close()


# Imported after Client is defined so async_client can wrap the same concrete
# transport without creating a second protocol implementation.
from .async_client import (
    AsyncActions,
    AsyncClient,
    AsyncCommands,
    AsyncObjectHandle,
    AsyncRenderJob,
    ReconnectPolicy,
)

__all__ = [
    "BevelBoundaryMode",
    "AsyncClient",
    "AsyncActions",
    "AsyncCommands",
    "AsyncObjectHandle",
    "AsyncRenderJob",
    "Actions",
    "Client",
    "EzeeError",
    "ModifierHandle",
    "ModifierProperty",
    "MaterialProperty",
    "LightPreset",
    "PropertyTarget",
    "PropertyValue",
    "SimpleDeformAxis",
    "SimpleDeformMode",
    "NativeActionName",
    "NativeActionResult",
    "ObjectHandle",
    "ReconnectPolicy",
    "AgentParityContractError",
    "async_plan_interaction_dispatch",
    "general_boolean_modifier_contract",
    "parity_contract_schemas",
    "plan_interaction_dispatch",
    "QUALIFICATION_EVIDENCE_VERSION",
    "QualificationContractError",
    "general_boolean_qualification_evidence_contract",
    "qualification_evidence_schemas",
    "PROPAGATION_ENVELOPE_VERSION",
    "PropagationContractError",
    "general_boolean_propagation_envelope_contract",
    "propagation_envelope_schemas",
    "PROOF_SCOPE",
    "PROOF_SCOPE_VERSION",
    "ProofScopeContractError",
    "general_boolean_proof_scope_contract",
    "proof_scope_schemas",
]
