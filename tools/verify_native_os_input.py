"""Record real Windows input delivery attempts for the native editor.

The native smoke modes inject egui events inside the process.  That is useful
for deterministic regression tests, but it cannot prove that Windows delivered
mouse and keyboard input to a real window.  This helper is the separate,
interactive evidence path for that release gate.

The default mode is a safe preflight and never starts a process or sends input.
Use ``--launch`` and ``--send-input`` explicitly on an interactive Windows
desktop.  Keyboard packets can be supplied with ``--key`` and pointer clicks
with ``--click x,y`` (coordinates are relative to the EZEE client window). Key
specifications may combine modifiers, for example ``shift+tab`` or ``ctrl+s``.
The key and click flags run in the order they appear on the command line.  The
report distinguishes *event dispatch* from *semantic acceptance*;
``native_os_input_verified`` stays false until a human or an external observer
records the visible result of each workflow step.

An external observer can provide structured results with
``--observation-file``. Use ``--annotate-report`` to merge those outcomes into
an existing dispatch report after the human workflow is complete. Semantic
results are never inferred from packet delivery.

Use ``--diagnose-window`` for a read-only window/display/process snapshot.
It never starts, activates, closes, or sends input to the editor. Optional
``--observation-channel`` JSON records an external observer's capture/tree
limitations without treating those statements as semantic acceptance.

Only the Python standard library is used so the script can be copied into a
packaged test directory.  It is intentionally conservative: a missing desktop,
window, foreground activation, or acknowledgement is recorded as an open gate,
never inferred as a pass.
"""
from __future__ import annotations

import argparse
import ctypes
from ctypes import wintypes
import hashlib
import json
import math
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import uuid
from typing import Any


WINDOW_TITLE = "EZEE 3D — Modeling"
WORKFLOW_IDS = (
    "startup",
    "profile-selection",
    "modeling",
    "cancel",
    "failed-save",
    "reopen",
    "human-agent-draft-conflict",
)
SEMANTIC_STATUSES = {"not-run", "observed", "passed", "failed", "blocked"}
MAX_SESSION_EVENTS = 512
MAX_SESSION_CHUNKS = 128
MAX_SESSION_RECORD_BYTES = 8 * 1024 * 1024
SOURCE_PATH = Path(__file__).resolve()
WORKFLOW_EXPECTATIONS = {
    "startup": "Observe the frozen editor, clean document, responsive controls, and isolated settings.",
    "profile-selection": "Observe the selected Max/Blender/Maya preset and its documented navigation and shortcuts.",
    "modeling": "Observe primitive creation, component transforms, extrude/inset/loop/bevel, preview, and Apply.",
    "cancel": "Observe cancellation and popup/dialog Escape with committed document/history and focus preserved.",
    "failed-save": "Observe a controlled failed save, intact document, error feedback, and successful recovery/save.",
    "reopen": "Observe reopened geometry/material/animation and compare saved digest and completed render.",
    "human-agent-draft-conflict": "Observe the native draft and read/dry-run/ui_busy/stale-revision/rediscovery/undo/replay sequence.",
}
FEATURE_OBSERVATIONS = {
    "workspace-keyboard": "Observe workspace manager focus, keyboard traversal, activation, and announced control names/state.",
    "uv-layout": "Observe selected-face UV scope, island/canvas selection, transform and Grid pack preview, Apply/Reset, undo/redo, and Save.",
    "multi-object-transform": "Observe the object selection, transform targets and pivot behavior, atomic Apply, and one-step undo/redo.",
}
CHANNEL_STATUSES = {
    "window_capture": {"not-attempted", "available", "unavailable", "timed-out"},
    "accessibility_tree": {"not-attempted", "controls-observed", "chrome-only", "unavailable", "timed-out"},
    "screen_reader": {"not-attempted", "speech-observed", "no-speech", "unavailable", "timed-out"},
    # A separate, bounded focus trace lets an observer retain the control
    # name/role/value before and after a keyboard step.  It is deliberately
    # independent from the UIA and speech channels: seeing a focus transition
    # does not establish that an OS reader exposed or spoke it.
    "focus_semantics": {"not-attempted", "controls-observed", "unavailable", "timed-out"},
}


def _base_report(binary: str | None, output: Path) -> dict[str, Any]:
    return {
        "schema_version": 1,
        "date_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "binary": binary,
        "window_title": WINDOW_TITLE,
        "output": str(output),
        "environment": {
            "platform": sys.platform,
            "windows": os.name == "nt",
            "interactive_desktop": None,
        },
        "launch": {"requested": False, "started": False},
        "requested_events": [],
        "events": [],
        "workflow": [
            {"id": "startup", "status": "not-run", "evidence": None},
            {"id": "profile-selection", "status": "not-run", "evidence": None},
            {"id": "modeling", "status": "not-run", "evidence": None},
            {"id": "cancel", "status": "not-run", "evidence": None},
            {"id": "failed-save", "status": "not-run", "evidence": None},
            {"id": "reopen", "status": "not-run", "evidence": None},
            {"id": "human-agent-draft-conflict", "status": "not-run", "evidence": None},
        ],
        "semantic_observation": {
            "schema_version": 2,
            "status": "manual-required",
            "observed_steps": [],
            "feature_expectations": FEATURE_OBSERVATIONS,
            "note": "Dispatch success does not prove that a modeling command or dialog changed state.",
        },
        "native_os_input_verified": False,
        "gate": "open",
    }


def _semantic_status(report: dict[str, Any]) -> str:
    statuses = [step["status"] for step in report["workflow"]]
    if any(status in {"failed", "blocked"} for status in statuses):
        return "failed"
    if all(status == "passed" for status in statuses):
        return "passed"
    if any(status in {"observed", "passed"} for status in statuses):
        return "partial"
    return "manual-required"


def _validate_interaction_evidence(value: Any, step_id: str) -> dict[str, Any]:
    """Validate an optional, observer-supplied keyboard/pointer action trace.

    This is a bounded description of what the observer saw around a workflow
    step.  It does not synthesize input events and it is intentionally kept
    separate from the dispatch promotion checks below.
    """
    if not isinstance(value, dict):
        raise ValueError(f"semantic step {step_id!r} interaction must be an object")
    mode = value.get("mode")
    if mode not in {"keyboard-only", "pointer", "mixed"}:
        raise ValueError(f"semantic step {step_id!r} interaction has an invalid mode")
    actions = value.get("actions")
    if not isinstance(actions, list) or not actions or len(actions) > 64:
        raise ValueError(f"semantic step {step_id!r} interaction requires 1-64 actions")
    retained_actions: list[dict[str, Any]] = []
    sequences: set[int] = set()
    kinds: set[str] = set()
    for action in actions:
        if not isinstance(action, dict):
            raise ValueError(f"semantic step {step_id!r} interaction actions must be objects")
        kind = action.get("kind")
        if kind not in {"key", "click", "focus"}:
            raise ValueError(f"semantic step {step_id!r} interaction has an invalid action kind")
        description = action.get("description")
        if not isinstance(description, str) or not description.strip() or len(description) > 256:
            raise ValueError(f"semantic step {step_id!r} interaction actions require a bounded description")
        event_sequence = action.get("event_sequence")
        if type(event_sequence) is not int or event_sequence < 0 or event_sequence in sequences:
            raise ValueError(f"semantic step {step_id!r} interaction actions require unique nonnegative event_sequence values")
        retained = {"kind": kind, "description": description, "event_sequence": event_sequence}
        if kind == "key":
            key = action.get("key")
            if not isinstance(key, str) or not key.strip() or len(key) > 64:
                raise ValueError(f"semantic step {step_id!r} key interaction requires a bounded key")
            retained["key"] = key
        elif kind == "click":
            client = action.get("client")
            if (not isinstance(client, list) or len(client) != 2
                    or any(type(coord) is not int or coord < 0 or coord > 1_000_000 for coord in client)):
                raise ValueError(f"semantic step {step_id!r} click interaction requires bounded client coordinates")
            retained["client"] = list(client)
        else:
            control_name = action.get("control_name")
            control_role = action.get("control_role")
            if (not isinstance(control_name, str) or not control_name.strip() or len(control_name) > 256
                    or not isinstance(control_role, str) or not control_role.strip() or len(control_role) > 128):
                raise ValueError(f"semantic step {step_id!r} focus interaction requires a bounded control name and role")
            retained.update({"control_name": control_name, "control_role": control_role})
        retained_actions.append(retained)
        sequences.add(event_sequence)
        kinds.add(kind)
    if mode == "keyboard-only" and "click" in kinds:
        raise ValueError(f"semantic step {step_id!r} keyboard-only interaction cannot contain click actions")
    if mode == "pointer" and "key" in kinds:
        raise ValueError(f"semantic step {step_id!r} pointer interaction cannot contain key actions")
    return {"mode": mode, "actions": retained_actions}


def _validate_observations(value: Any) -> list[dict[str, Any]]:
    """Validate an external observer's structured workflow outcomes.

    A passed step must identify an observer, a visible result, and at least one
    assertion. This keeps a free-form note or a successful SendInput packet
    from being mistaken for semantic acceptance.
    """
    if not isinstance(value, dict) or type(value.get("schema_version")) is not int or value.get("schema_version") != 2:
        raise ValueError("semantic observation must be an object with schema_version 2")
    entries = value.get("workflow")
    if not isinstance(entries, list) or not entries:
        raise ValueError("observation file must contain a non-empty workflow array")
    seen: set[str] = set()
    validated: list[dict[str, Any]] = []
    for entry in entries:
        if not isinstance(entry, dict):
            raise ValueError("each semantic workflow observation must be an object")
        step_id = entry.get("id")
        status = entry.get("status")
        evidence = entry.get("evidence")
        if not isinstance(step_id, str) or step_id not in WORKFLOW_IDS:
            raise ValueError(f"unknown semantic workflow step {step_id!r}")
        if step_id in seen:
            raise ValueError(f"duplicate semantic workflow step {step_id!r}")
        if not isinstance(status, str) or status not in SEMANTIC_STATUSES:
            raise ValueError(f"unsupported semantic status {status!r}")
        if status == "not-run" and evidence is None:
            evidence = {}
        elif not isinstance(evidence, dict):
            raise ValueError(f"semantic step {step_id!r} requires an evidence object")
        if status in {"observed", "passed", "failed", "blocked"}:
            observer = evidence.get("observed_by")
            if not isinstance(observer, str) or not observer.strip():
                raise ValueError(f"{status} step {step_id!r} requires evidence.observed_by")
        if "interaction" in evidence:
            evidence = dict(evidence)
            evidence["interaction"] = _validate_interaction_evidence(evidence["interaction"], step_id)
        if status == "passed":
            result = evidence.get("result")
            assertions = evidence.get("assertions")
            event_sequences = evidence.get("event_sequences")
            if not isinstance(result, str) or not result.strip():
                raise ValueError(f"passed step {step_id!r} requires evidence.result")
            if (not isinstance(assertions, list) or not assertions
                    or not all(isinstance(item, str) and item.strip() for item in assertions)):
                raise ValueError(
                    f"passed step {step_id!r} requires a non-empty evidence.assertions list"
                )
            if (not isinstance(event_sequences, list) or not event_sequences
                    or not all(isinstance(item, int) and not isinstance(item, bool) and item >= 0
                               for item in event_sequences)
                    or len(set(event_sequences)) != len(event_sequences)):
                raise ValueError(
                    f"passed step {step_id!r} requires non-empty evidence.event_sequences"
                )
        seen.add(step_id)
        validated.append({"id": step_id, "status": status, "evidence": evidence})
    return validated


def _validate_report_workflow(report: dict[str, Any]) -> None:
    """Do not trust persisted statuses from a prior report or annotation."""
    entries = _validate_observations({"schema_version": 2, "workflow": report.get("workflow")})
    if [step["id"] for step in entries] != list(WORKFLOW_IDS):
        raise ValueError("native input report must contain all seven workflow steps in order")


def _canonical_json(value: Any) -> bytes:
    return json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=False, allow_nan=False).encode("utf-8")


def _strict_json(data: bytes) -> Any:
    """Evidence JSON cannot hide duplicate fields or non-finite numbers."""
    def unique_object(pairs):
        value = {}
        for key, item in pairs:
            if key in value:
                raise ValueError(f"duplicate JSON field {key!r}")
            value[key] = item
        return value

    def finite_float(text):
        value = float(text)
        if not math.isfinite(value):
            raise ValueError("non-finite JSON number")
        return value

    def invalid_constant(_text):
        raise ValueError("non-finite JSON constant")

    return json.loads(data.decode("utf-8"), object_pairs_hook=unique_object,
                      parse_float=finite_float, parse_constant=invalid_constant)


def _read_evidence_bytes(path: Path) -> bytes:
    """Read and hash the same bounded bytes, without a stat/read size race."""
    with path.open("rb") as stream:
        raw = stream.read(MAX_SESSION_RECORD_BYTES + 1)
    if len(raw) > MAX_SESSION_RECORD_BYTES:
        raise ValueError("evidence file exceeds the bounded read limit")
    return raw


def _is_sha256(value: Any) -> bool:
    return isinstance(value, str) and len(value) == 64 and all(char in "0123456789abcdef" for char in value)


def _sha256_json(value: Any) -> str:
    return hashlib.sha256(_canonical_json(value)).hexdigest()


def _helper_identity() -> dict[str, str]:
    path = SOURCE_PATH
    return {"path": str(path), "sha256": hashlib.sha256(path.read_bytes()).hexdigest()}


class _SessionLock:
    def __init__(self, path: Path):
        self.path = path
        self.lock_path = path.with_name(f".{path.name}.lock")

    def __enter__(self):
        try:
            descriptor = os.open(self.lock_path, os.O_CREAT | os.O_EXCL | os.O_WRONLY)
        except FileExistsError as error:
            raise ValueError("session is already being modified by another recorder") from error
        try:
            os.write(descriptor, f"pid={os.getpid()}\n".encode("ascii"))
        finally:
            os.close(descriptor)
        return self

    def __exit__(self, _type, _value, _traceback):
        self.lock_path.unlink(missing_ok=True)


def _session_digest(session: dict[str, Any]) -> str:
    payload = dict(session)
    payload.pop("session_digest", None)
    return _sha256_json(payload)


def _chunk_digest(chunk: dict[str, Any]) -> str:
    payload = dict(chunk)
    payload.pop("chunk_sha256", None)
    return _sha256_json(payload)


def _session_source_digest(session: dict[str, Any], requested: list[dict[str, Any]]) -> str:
    return _sha256_json({
        "session_id": session["session_id"],
        "target": session["target"],
        "source_identity": session["source_identity"],
        "requested_events": requested,
    })


def _session_trace(report: dict[str, Any]) -> dict[str, Any]:
    """The immutable dispatch projection, excluding observer annotations."""
    trace = {
        key: value for key, value in report.items()
        if key in {"schema_version", "date_utc", "binary", "window_title", "environment",
                   "target_process_id", "requested_events", "events", "error", "withheld_from_event"}
    }
    session = dict(report["session"])
    session.pop("record_head_hash", None)
    session.pop("session_digest", None)
    trace["session"] = session
    return trace


def _session_records(path: Path, session_id: str) -> Path:
    return path.with_name(f".{path.name}.{session_id}.records")


def _validate_session_records(report: dict[str, Any], path: Path) -> None:
    session = report["session"]
    count = session.get("record_count")
    if not isinstance(count, int) or isinstance(count, bool) or not 1 <= count <= 2 * MAX_SESSION_EVENTS + 3 * MAX_SESSION_CHUNKS + 2:
        raise ValueError("session has an invalid immutable record count")
    directory = _session_records(path, session["session_id"])
    expected_names = [f"{index:06d}.json" for index in range(count)]
    if not directory.is_dir() or sorted(item.name for item in directory.iterdir()) != expected_names:
        raise ValueError("session record archive is missing, truncated, or ahead of the snapshot")
    previous = None
    last = None
    for index, name in enumerate(expected_names):
        record_path = directory / name
        if record_path.stat().st_size > MAX_SESSION_RECORD_BYTES:
            raise ValueError("session immutable record exceeds its size bound")
        raw = record_path.read_bytes()
        try:
            record = _strict_json(raw)
        except (UnicodeDecodeError, json.JSONDecodeError) as error:
            raise ValueError("session immutable record is truncated or malformed") from error
        if (not isinstance(record, dict) or type(record.get("index")) is not int or record.get("index") != index
                or record.get("previous_record_hash") != previous
                or record.get("session_id") != session["session_id"]):
            raise ValueError("session immutable record chain is broken")
        last = record.get("trace")
        if (not isinstance(last, dict) or not isinstance(last.get("session"), dict)
                or last["session"].get("source_identity") != session["source_identity"]
                or last["session"].get("target") != session["target"]):
            raise ValueError("session immutable record has changed its source or target")
        previous = hashlib.sha256(raw).hexdigest()
    if previous != session.get("record_head_hash") or last != _session_trace(report):
        raise ValueError("session snapshot does not match its immutable record head")


def _validate_session_report(report: dict[str, Any], path: Path | None = None) -> None:
    session = report.get("session")
    if not isinstance(session, dict) or type(session.get("schema_version")) is not int or session.get("schema_version") != 1:
        raise ValueError("session report is missing schema_version 1 metadata")
    if not isinstance(session.get("state"), str) or session.get("state") not in {"active", "finalized"}:
        raise ValueError("session is not resumable: it is pending, aborted, or malformed")
    session_id = session.get("session_id")
    if (not isinstance(session_id, str) or len(session_id) != 32
            or any(char not in "0123456789abcdef" for char in session_id)):
        raise ValueError("session has no stable session_id")
    target = session.get("target")
    if not isinstance(target, dict) or not isinstance(target.get("hwnd"), int) \
            or isinstance(target.get("hwnd"), bool) or target["hwnd"] <= 0 \
            or not isinstance(target.get("process_id"), int) \
            or isinstance(target.get("process_id"), bool) or target["process_id"] <= 0:
        raise ValueError("session has an invalid target window identity")
    if type(report.get("target_process_id")) is not int or report["target_process_id"] != target["process_id"]:
        raise ValueError("session report target owner differs from its pinned process")
    identity = target.get("process_identity")
    if (not isinstance(identity, dict) or not isinstance(identity.get("creation_time"), int)
            or isinstance(identity.get("creation_time"), bool) or identity["creation_time"] <= 0
            or not isinstance(identity.get("image_path"), str)
            or not type(SOURCE_PATH)(identity["image_path"]).is_absolute()
            or not _is_sha256(target.get("binary_sha256"))):
        raise ValueError("session has an incomplete target process identity")
    source_identity = session.get("source_identity")
    if (not isinstance(source_identity, dict) or not _is_sha256(source_identity.get("sha256"))
            or not isinstance(source_identity.get("path"), str)
            or not type(SOURCE_PATH)(source_identity["path"]).is_absolute()):
        raise ValueError("session has no helper source identity")
    if (not isinstance(report.get("binary"), str) or not type(SOURCE_PATH)(report["binary"]).is_absolute()
            or report["binary"].casefold() != identity["image_path"].casefold()):
        raise ValueError("session binary path does not match its target process image")
    for key in ("chunk_count", "event_count", "next_sequence"):
        if type(session.get(key)) is not int or session[key] < 0:
            raise ValueError(f"session {key} must be a nonnegative integer")
    if not _is_sha256(session.get("head_hash")) or not _is_sha256(session.get("session_digest")):
        raise ValueError("session has an invalid head or metadata SHA-256")
    chunks = session.get("chunks")
    if not isinstance(chunks, list) or len(chunks) > MAX_SESSION_CHUNKS:
        raise ValueError("session chunk list is missing or exceeds its bound")
    if "pending_chunk" in session and session["pending_chunk"] is not None:
        raise ValueError("session has an incomplete pending chunk and cannot be resumed")
    if not isinstance(report.get("events"), list) or not isinstance(report.get("requested_events"), list):
        raise ValueError("session report has malformed event arrays")
    if len(report["events"]) > MAX_SESSION_EVENTS or len(report["requested_events"]) > MAX_SESSION_EVENTS:
        raise ValueError("session event list exceeds its bound")
    expected_sequence = 0
    previous_hash = _sha256_json({
        "session_id": session_id,
        "target": target,
        "source_identity": source_identity,
        "chunks": [],
    })
    seen_chunk_ids: set[str] = set()
    all_events: list[dict[str, Any]] = []
    all_requested: list[dict[str, Any]] = []
    for chunk in chunks:
        if not isinstance(chunk, dict) or chunk.get("state") != "committed":
            raise ValueError("session contains an uncommitted or malformed chunk")
        chunk_id = chunk.get("chunk_id")
        if not isinstance(chunk_id, str) or not chunk_id or chunk_id in seen_chunk_ids:
            raise ValueError("session contains a duplicate or invalid chunk_id")
        seen_chunk_ids.add(chunk_id)
        requested = chunk.get("requested_events")
        events = chunk.get("events")
        start = chunk.get("sequence_start")
        end = chunk.get("sequence_end")
        if (not isinstance(requested, list) or not isinstance(events, list)
                or len(requested) != len(events) or not events
                or type(start) is not int or start != expected_sequence
                or type(end) is not int or end != start + len(events) - 1):
            raise ValueError("session contains a missing, reordered, or duplicated event range")
        if chunk.get("previous_head_hash") != previous_hash:
            raise ValueError("session hash chain is broken before a chunk")
        if not _is_sha256(chunk.get("source_sha256")) or chunk.get("source_sha256") != _session_source_digest(session, requested):
            raise ValueError("session chunk source hash does not match its requested events")
        if not _is_sha256(chunk.get("chunk_sha256")) or chunk.get("chunk_sha256") != _chunk_digest(chunk):
            raise ValueError("session chunk digest does not match its contents")
        for offset, event in enumerate(events):
            if not isinstance(event, dict) or type(event.get("sequence")) is not int or event.get("sequence") != start + offset:
                raise ValueError("session contains duplicate or reordered event sequences")
        all_requested.extend(requested)
        all_events.extend(events)
        expected_sequence = end + 1
        previous_hash = chunk["chunk_sha256"]
    if report["requested_events"] != all_requested or report["events"] != all_events:
        raise ValueError("session top-level events do not match its append-only chunks")
    if "error" in report or "withheld_from_event" in report:
        raise ValueError("session trace has a stopped or failed input sequence")
    if all_events:
        valid_dispatch, reason = _dispatch_evidence_check(report)
        if not valid_dispatch:
            raise ValueError(f"session dispatch trace is not resumable: {reason}")
        if any(event["window_before"]["hwnd"] != target["hwnd"] for event in all_events):
            raise ValueError("session event targets a different window")
    if session.get("chunk_count") != len(chunks) or session.get("event_count") != len(all_events):
        raise ValueError("session counts do not match its chunks")
    if session.get("next_sequence") != expected_sequence or session.get("head_hash") != previous_hash:
        raise ValueError("session head or next sequence does not match its hash chain")
    if session.get("state") == "finalized" and (not _is_sha256(session.get("finalized_head_hash")) or session.get("finalized_head_hash") != previous_hash):
        raise ValueError("finalized session head hash does not match its final chunk")
    if _session_digest(session) != session.get("session_digest"):
        raise ValueError("session metadata digest does not match its contents")
    stored_path = session.get("output_path")
    if not isinstance(stored_path, str) or not type(SOURCE_PATH)(stored_path).is_absolute():
        raise ValueError("session has no original output path")
    original_path = type(SOURCE_PATH)(stored_path)
    if path is not None and str(path.resolve()) != stored_path:
        raise ValueError("session must resume from its original output path")
    _validate_session_records(report, original_path)


def _write_session_report(report: dict[str, Any], path: Path, action: str) -> None:
    session = report["session"]
    index = session.get("record_count", 0)
    previous = session.get("record_head_hash")
    session["record_count"] = index + 1
    directory = _session_records(path, session["session_id"])
    record = {
        "index": index,
        "session_id": session["session_id"],
        "previous_record_hash": previous,
        "action": action,
        "trace": _session_trace(report),
    }
    raw = _canonical_json(record) + b"\n"
    if len(raw) > MAX_SESSION_RECORD_BYTES:
        raise ValueError("session immutable record exceeds its size bound")
    # Never replace a record: every checkpoint has a fresh exclusive filename.
    with (directory / f"{index:06d}.json").open("xb") as stream:
        stream.write(raw)
        stream.flush()
        os.fsync(stream.fileno())
    session["record_head_hash"] = hashlib.sha256(raw).hexdigest()
    session["session_digest"] = _session_digest(session)
    _write(report, path)


def _session_target(user32: Any, kernel32: Any) -> tuple[int, dict[str, Any], dict[str, Any]]:
    hwnd = int(user32.FindWindowW(None, WINDOW_TITLE) or 0)
    window = _window_record(user32, hwnd)
    if not hwnd or not window["visible"] or not window["is_foreground"]:
        raise ValueError("session requires one visible foreground EZEE window")
    process_identity = _process_record(kernel32, window["process_id"])
    if (type(process_identity.get("creation_time")) is not int or process_identity["creation_time"] <= 0
            or not isinstance(process_identity.get("image_path"), str)
            or not type(SOURCE_PATH)(process_identity["image_path"]).is_absolute()):
        raise ValueError("target process creation time or image path is invalid")
    return hwnd, window, process_identity


def _session_load(path: Path) -> dict[str, Any]:
    try:
        if path.stat().st_size > MAX_SESSION_RECORD_BYTES:
            raise ValueError("session snapshot exceeds its size bound")
        report = _strict_json(path.read_bytes())
    except (OSError, UnicodeDecodeError, json.JSONDecodeError) as error:
        raise ValueError(f"could not load session: {error}") from error
    if not isinstance(report, dict) or type(report.get("schema_version")) is not int or report.get("schema_version") != 1:
        raise ValueError("session file is not a native input report")
    _validate_report_workflow(report)
    _validate_session_report(report, path)
    return report


def _session_live_check(report: dict[str, Any], api: dict[str, Any]) -> tuple[int, dict[str, Any]]:
    session = report["session"]
    if _helper_identity() != session["source_identity"]:
        raise ValueError("recorder source has changed since session creation")
    binary = type(SOURCE_PATH)(report["binary"])
    if hashlib.sha256(binary.read_bytes()).hexdigest() != session["target"]["binary_sha256"]:
        raise ValueError("target binary has changed since session creation")
    hwnd, window, process_identity = _session_target(api["user32"], api["kernel32"])
    target = session["target"]
    if (hwnd != target["hwnd"] or window["process_id"] != target["process_id"]
            or process_identity != target["process_identity"]):
        raise ValueError("session window, owner, or process creation identity changed")
    return hwnd, window


def _session_create(args: argparse.Namespace, path: Path, api: dict[str, Any]) -> None:
    if path.exists():
        raise ValueError("session output already exists; create a new session path")
    binary = args.binary.resolve()
    binary_hash = hashlib.sha256(binary.read_bytes()).hexdigest()
    hwnd, window, process_identity = _session_target(api["user32"], api["kernel32"])
    if process_identity["image_path"].casefold() != str(binary).casefold():
        raise ValueError("--binary does not match the running target process image")
    report = _base_report(str(binary), path)
    report["environment"]["interactive_desktop"] = True
    report["environment"]["interactive_desktop_evidence"] = "visible foreground target window; desktop/session qualification not performed"
    report["target_process_id"] = window["process_id"]
    session = {
        "schema_version": 1,
        "session_id": uuid.uuid4().hex,
        "state": "active",
        "output_path": str(path),
        "source_identity": _helper_identity(),
        "target": {
            "hwnd": hwnd,
            "process_id": window["process_id"],
            "process_identity": process_identity,
            "binary_sha256": binary_hash,
        },
        "chunks": [],
        "chunk_count": 0,
        "event_count": 0,
        "next_sequence": 0,
    }
    session["head_hash"] = _sha256_json({
        "session_id": session["session_id"],
        "target": session["target"],
        "source_identity": session["source_identity"],
        "chunks": [],
    })
    report["session"] = session
    _session_records(path, session["session_id"]).mkdir()
    _write_session_report(report, path, "create")


def _session_append(args: argparse.Namespace, path: Path, report: dict[str, Any],
                    api: dict[str, Any]) -> int:
    session = report["session"]
    requested = args.input_events
    if len(session["chunks"]) >= MAX_SESSION_CHUNKS or len(report["events"]) + len(requested) > MAX_SESSION_EVENTS:
        raise ValueError("session chunk/event bound would be exceeded")
    if any(chunk["chunk_id"] == args.chunk_id for chunk in session["chunks"]):
        raise ValueError("chunk_id was already committed; replay is not permitted")
    hwnd, _window = _session_live_check(report, api)
    start = session["next_sequence"]
    chunk = {
        "chunk_id": args.chunk_id,
        "state": "pending",
        "sequence_start": start,
        "sequence_end": start + len(requested) - 1,
        "previous_head_hash": session["head_hash"],
        "source_sha256": _session_source_digest(session, requested),
        "requested_events": requested,
        "events": [],
    }
    # Persist intent before any packet. A crash from here leaves a pending
    # trace, which is never replayed or automatically treated as complete.
    session["state"] = "pending"
    session["pending_chunk"] = chunk
    report["requested_events"].extend(requested)
    _write_session_report(report, path, "chunk-begin")
    user32 = api["user32"]
    try:
        for offset, requested_event in enumerate(requested):
            # Recheck process creation identity as well as HWND/PID before
            # every packet, so PID or handle reuse cannot retarget a session.
            hwnd, before = _session_live_check(report, api)
            if requested_event["kind"] == "key":
                event = _send_key(user32, requested_event["key"])
            else:
                x, y = requested_event["client"]
                screen_x, screen_y = _client_to_screen(user32, hwnd, x, y)
                event = _send_click(user32, screen_x, screen_y)
                event["client"] = [x, y]
            event.update({
                "sequence": start + offset,
                "kind": requested_event["kind"],
                "date_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
                "window_before": before,
                "window": _window_record(user32, hwnd),
            })
            report["events"].append(event)
            chunk["events"].append(event)
            _write_session_report(report, path, "event")
            if not event.get("dispatch_ok"):
                raise ValueError("Windows rejected an input packet")
            after = event["window"]
            if (after["process_id"] != session["target"]["process_id"] or not after["visible"]
                    or not after["is_foreground"]):
                raise ValueError("session target lost foreground, visibility, or process ownership")
            time.sleep(args.key_delay)
    except (OSError, ValueError) as error:
        session["state"] = "aborted"
        report["error"] = {"type": type(error).__name__, "message": str(error)}
        report["withheld_from_event"] = len(report["events"])
        _write_session_report(report, path, "abort")
        return 1
    chunk["state"] = "committed"
    chunk["chunk_sha256"] = _chunk_digest(chunk)
    session["chunks"].append(chunk)
    session.pop("pending_chunk", None)
    session["state"] = "active"
    session["chunk_count"] = len(session["chunks"])
    session["event_count"] = len(report["events"])
    session["next_sequence"] = len(report["events"])
    session["head_hash"] = chunk["chunk_sha256"]
    _write_session_report(report, path, "chunk-commit")
    return 0


def _run_session(args: argparse.Namespace, path: Path) -> int:
    if args.launch or args.annotate_report or args.observation_file or args.settings:
        raise ValueError("session mode uses an already-open editor and cannot launch or annotate")
    if args.expect_head is not None and not _is_sha256(args.expect_head):
        raise ValueError("--expect-head must be the lowercase SHA-256 of the current session head")
    if args.session == "create":
        if not args.binary or args.send_input or args.input_events or args.chunk_id or args.expect_head:
            raise ValueError("session create requires --binary and sends no input")
    elif args.session == "append":
        if (not args.send_input or not args.input_events or not args.chunk_id or not args.expect_head
                or args.binary):
            raise ValueError("session append requires --send-input, events, --chunk-id, and --expect-head")
        if not 1 <= len(args.chunk_id) <= 64 or any(char not in "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-_" for char in args.chunk_id):
            raise ValueError("chunk-id must use 1-64 letters, digits, hyphens, or underscores")
    elif args.send_input or args.input_events or args.chunk_id or args.binary or not args.expect_head:
        raise ValueError("session finalize requires --expect-head and sends no input")
    if os.name != "nt":
        raise ValueError("native session recording requires an interactive Windows desktop")
    path.parent.mkdir(parents=True, exist_ok=True)
    with _SessionLock(path):
        api = _windows_api()
        if args.session == "create":
            _session_create(args, path, api)
            return 0
        report = _session_load(path)
        session = report["session"]
        if session["state"] != "active":
            raise ValueError("finalized session cannot be resumed or finalized again")
        if args.expect_head != session["head_hash"]:
            raise ValueError("stale expected session head; no input was sent")
        if args.session == "append":
            return _session_append(args, path, report, api)
        _session_live_check(report, api)
        if not report["events"]:
            raise ValueError("cannot finalize a session with no dispatched events")
        session["state"] = "finalized"
        session["finalized_head_hash"] = session["head_hash"]
        _write_session_report(report, path, "finalize")
        return 0


def _dispatch_evidence_check(report: dict[str, Any]) -> tuple[bool, str]:
    events = report.get("events")
    requested = report.get("requested_events")
    if not isinstance(events, list) or not events:
        return False, "no OS input dispatch evidence exists"
    if not isinstance(requested, list) or len(requested) != len(events):
        return False, "the requested input sequence was not fully recorded"
    if "error" in report or "withheld_from_event" in report:
        return False, "the input trace contains a stopped or withheld sequence"
    environment = report.get("environment")
    if (not isinstance(environment, dict) or environment.get("windows") is not True
            or environment.get("interactive_desktop") is not True):
        return False, "the input trace is not bound to an interactive Windows desktop"
    process_id = report.get("target_process_id")
    if not isinstance(process_id, int) or isinstance(process_id, bool) or process_id <= 0:
        return False, "the input trace has no valid target process owner"
    for index, (event, request) in enumerate(zip(events, requested)):
        if not isinstance(event, dict) or not isinstance(request, dict):
            return False, "the input trace contains a malformed event"
        sequence = event.get("sequence")
        if (not isinstance(sequence, int) or isinstance(sequence, bool) or sequence != index):
            return False, "the input trace has duplicate, missing, or reordered event sequences"
        if event.get("dispatch_ok") is not True:
            return False, f"input event {index} was not successfully dispatched"
        before = event.get("window_before")
        after = event.get("window")
        if (not isinstance(before, dict) or not isinstance(after, dict)
                or before.get("is_foreground") is not True or before.get("visible") is not True
                or before.get("process_id") != process_id or after.get("process_id") != process_id
                or not isinstance(before.get("hwnd"), int) or isinstance(before.get("hwnd"), bool)
                or before["hwnd"] <= 0 or after.get("hwnd") != before["hwnd"]):
            return False, f"input event {index} is missing foreground/window-owner evidence"
        if (not isinstance(event.get("kind"), str) or event.get("kind") not in {"key", "click"}
                or event.get("kind") != request.get("kind")):
            return False, f"input event {index} does not match its requested kind"
        payload = "key" if event["kind"] == "key" else "client"
        if event.get(payload) != request.get(payload):
            return False, f"input event {index} does not match its requested payload"
        if payload == "key":
            try:
                if not isinstance(request.get(payload), str) or _parse_key(request[payload]) != request[payload]:
                    return False, f"input event {index} has an invalid key payload"
            except ValueError:
                return False, f"input event {index} has an invalid key payload"
        else:
            point = request.get(payload)
            if (not isinstance(point, list) or len(point) != 2
                    or any(not isinstance(value, int) or isinstance(value, bool) or value < 0
                           for value in point)):
                return False, f"input event {index} has an invalid client point"
    return True, "every requested input event was successfully recorded in order"


def _promotion_sequence_check(report: dict[str, Any]) -> tuple[bool, str]:
    """Require an ordered, non-reused successful input trace for promotion."""
    workflow = report.get("workflow")
    if not isinstance(workflow, list) or [step.get("id") for step in workflow] != list(WORKFLOW_IDS):
        return False, "the report does not contain the required workflow steps in order"
    successful = {
        event.get("sequence")
        for event in report.get("events", [])
        if event.get("dispatch_ok") is True
    }
    previous_last = -1
    owned: set[int] = set()
    for step in workflow:
        if step.get("status") != "passed":
            return False, f"workflow step {step.get('id')!r} is not passed"
        evidence = step.get("evidence")
        sequences = evidence.get("event_sequences") if isinstance(evidence, dict) else None
        if not isinstance(sequences, list) or not sequences:
            return False, f"workflow step {step.get('id')!r} has no event sequence evidence"
        if any(sequence not in successful for sequence in sequences):
            return False, f"workflow step {step.get('id')!r} cites an unsuccessful or missing event"
        if any(sequence in owned for sequence in sequences):
            return False, f"workflow step {step.get('id')!r} reuses an event sequence"
        if min(sequences) <= previous_last:
            return False, f"workflow step {step.get('id')!r} is out of event order"
        owned.update(sequences)
        previous_last = max(sequences)
    return True, "ordered, disjoint successful event evidence covers every workflow step"


def _apply_observations(report: dict[str, Any], observations: list[dict[str, Any]]) -> None:
    workflow = {step["id"]: step for step in report["workflow"]}
    # An observation file is a snapshot, not a patch. Reset omitted steps so a
    # partial or stale file can never inherit an earlier semantic pass.
    for step in workflow.values():
        step["status"] = "not-run"
        step["evidence"] = None
    for observation in observations:
        step = workflow[observation["id"]]
        step["status"] = observation["status"]
        step["evidence"] = observation["evidence"]
    observed_steps = [step for step in report["workflow"] if step["status"] != "not-run"]
    report["semantic_observation"] = {
        "schema_version": 2,
        "status": _semantic_status(report),
        "observed_steps": observed_steps,
        "note": (
            "Semantic status is observer-supplied. A passed step requires an observer, "
            "a visible result, and explicit assertions."
        ),
    }


def _observation_binding(report: dict[str, Any], dispatch_sha256: str) -> dict[str, Any]:
    session = report.get("session") or {}
    return {
        "schema_version": 1,
        "dispatch_report_sha256": dispatch_sha256,
        "session_id": session.get("session_id"),
        "session_head_hash": session.get("head_hash"),
        "record_head_hash": session.get("record_head_hash"),
        "binary_sha256": session.get("target", {}).get("binary_sha256"),
        "recorder_sha256": session.get("source_identity", {}).get("sha256"),
    }


def _validate_observation_binding(value: Any, expected: dict[str, Any], required: bool) -> None:
    if value is None and not required:
        return
    if (not isinstance(value, dict) or type(value.get("schema_version")) is not int
            or value.get("schema_version") != 1 or value != expected):
        raise ValueError("semantic dispatch_binding does not match this exact report/session; regenerate the observer template")


def _prepare_observation(report_path: Path, output: Path) -> None:
    """Read evidence only; generate unobserved rows and useful event diagnostics."""
    if output == report_path or output.exists():
        raise ValueError("observer template requires a new output path distinct from its dispatch source")
    raw = _read_evidence_bytes(report_path)
    report = _strict_json(raw)
    if not isinstance(report, dict) or type(report.get("schema_version")) is not int or report.get("schema_version") != 1:
        raise ValueError("observer template source must be a schema-1 native input report")
    _validate_report_workflow(report)
    dispatch_ok, dispatch_reason = _dispatch_evidence_check(report)
    session = report.get("session")
    session_ok = session is None
    blockers = [] if dispatch_ok else [dispatch_reason]
    chunks = []
    if session is not None:
        try:
            _validate_session_report(report, report_path)
            if session["state"] != "finalized":
                blockers.append("session must be finalized before semantic annotation")
            else:
                session_ok = True
            chunks = [
                {key: chunk[key] for key in ("chunk_id", "sequence_start", "sequence_end", "source_sha256", "chunk_sha256")}
                for chunk in session["chunks"]
            ]
        except (OSError, ValueError) as error:
            blockers.append(f"session integrity: {error}")
    events = report.get("events") if isinstance(report.get("events"), list) else []
    if len(events) < len(WORKFLOW_IDS):
        blockers.append("fewer successful events than the seven disjoint semantic workflow steps require")
    template = {
        "schema_version": 2,
        "status": "manual-required",
        "gate": "open",
        "native_os_input_verified": False,
        "dispatch_binding": _observation_binding(report, hashlib.sha256(raw).hexdigest()) if session_ok else None,
        "workflow": [
            {"id": step_id, "status": "not-run", "evidence": None}
            for step_id in WORKFLOW_IDS
        ],
        "required_observations": WORKFLOW_EXPECTATIONS,
        "current_feature_observations": FEATURE_OBSERVATIONS,
        "diagnostics": {
            "source": str(report_path),
            "source_sha256": hashlib.sha256(raw).hexdigest(),
            "dispatch_trace_valid": dispatch_ok,
            "dispatch_reason": dispatch_reason,
            "finalized_session_integrity": session_ok,
            "eligible_for_complete_semantic_review": dispatch_ok and session_ok and not blockers,
            "blockers": blockers,
            "chunks": chunks,
            "events": [
                {key: event[key] for key in ("sequence", "kind", "key", "client", "date_utc") if key in event}
                for event in events if isinstance(event, dict)
            ],
            "boundary": "Read-only structural diagnostics. No visible outcome, OS delivery, reader behavior, or semantic assertion is inferred.",
        },
    }
    _write_json(template, output)


def _observation_channel(path: Path | None) -> dict[str, Any]:
    """Retain explicitly external channel observations; never infer pixels/UIA."""
    if path is None:
        return {
            "source": None,
            "status": "not-attempted",
            **{name: {"status": "not-attempted"} for name in CHANNEL_STATUSES},
            "boundary": "This helper does not capture pixels, inspect UIA, or observe screen-reader speech.",
        }
    raw = _read_evidence_bytes(path)
    value = _strict_json(raw)
    if not isinstance(value, dict) or type(value.get("schema_version")) is not int or value["schema_version"] != 1:
        raise ValueError("observation channel must be an object with schema_version 1")
    for name in ("observed_by", "observed_utc"):
        if not isinstance(value.get(name), str) or not value[name].strip():
            raise ValueError(f"observation channel requires {name}")
    target = value.get("target")
    if not isinstance(target, dict) or any(type(target.get(name)) is not int or target[name] <= 0
                                           for name in ("hwnd", "process_id")):
        raise ValueError("observation channel requires a positive target hwnd and process_id")
    channels = {}
    for name, statuses in CHANNEL_STATUSES.items():
        channel = value.get(name)
        # Keep schema-1 channel files written before focus_semantics was added
        # readable.  The new channel remains explicitly not-attempted when it
        # is omitted; attempted observations must still provide its full
        # bounded contract below.
        if channel is None and name == "focus_semantics":
            channels[name] = {"status": "not-attempted"}
            continue
        if not isinstance(channel, dict) or not isinstance(channel.get("status"), str) or channel["status"] not in statuses:
            raise ValueError(f"observation channel has invalid {name} status")
        retained = {"status": channel["status"]}
        if channel["status"] != "not-attempted":
            for field in ("provider", "detail"):
                if not isinstance(channel.get(field), str) or not channel[field].strip():
                    raise ValueError(f"attempted {name} requires {field}")
                retained[field] = channel[field]
        if name == "screen_reader" and channel["status"] == "speech-observed":
            utterances = channel.get("utterances")
            if (not isinstance(utterances, list) or not utterances
                    or len(utterances) > 64
                    or not all(isinstance(item, str) and item.strip() and len(item) <= 1024
                               for item in utterances)):
                raise ValueError("speech-observed screen_reader requires 1-64 bounded utterances")
            retained["utterances"] = utterances
        if name == "focus_semantics" and channel["status"] == "controls-observed":
            transitions = channel.get("transitions")
            if not isinstance(transitions, list) or not transitions or len(transitions) > 64:
                raise ValueError("controls-observed focus_semantics requires 1-64 bounded transitions")
            retained_transitions = []
            for transition in transitions:
                if not isinstance(transition, dict):
                    raise ValueError("focus_semantics transitions must be objects")
                phase = transition.get("phase")
                if (not isinstance(phase, str) or phase not in {"before", "after", "focus"}):
                    raise ValueError("focus_semantics transition phase must be before, after, or focus")
                retained_transition = {"phase": phase}
                for field in ("name", "role"):
                    field_value = transition.get(field)
                    if not isinstance(field_value, str) or not field_value.strip() or len(field_value) > 256:
                        raise ValueError(f"focus_semantics transition requires bounded {field}")
                    retained_transition[field] = field_value
                for field in ("value", "state"):
                    field_value = transition.get(field)
                    if field_value is not None:
                        if not isinstance(field_value, str) or len(field_value) > 1024:
                            raise ValueError(f"focus_semantics transition {field} must be a bounded string")
                        retained_transition[field] = field_value
                event_sequence = transition.get("event_sequence")
                if event_sequence is not None:
                    if (type(event_sequence) is not int or event_sequence < 0):
                        raise ValueError("focus_semantics transition event_sequence must be nonnegative")
                    retained_transition["event_sequence"] = event_sequence
                retained_transitions.append(retained_transition)
            retained["transitions"] = retained_transitions
        channels[name] = retained
    return {
        "source": str(path),
        "source_sha256": hashlib.sha256(raw).hexdigest(),
        "status": "external-unqualified-observation",
        "observed_by": value["observed_by"],
        "observed_utc": value["observed_utc"],
        "target": {name: target[name] for name in ("hwnd", "process_id")},
        **channels,
        "boundary": "Observer-supplied capture/tree/screen-reader observations only. No semantic, native input, or screen-reader gate is promoted.",
    }


def _refresh_gate(report: dict[str, Any]) -> None:
    """Recompute the release gate without upgrading dispatch into semantics."""
    try:
        _validate_report_workflow(report)
    except ValueError as error:
        report["native_os_input_verified"] = False
        report["gate"] = "open"
        report["gate_reason"] = f"Invalid persisted semantic workflow: {error}"
        return
    report["semantic_observation"]["status"] = _semantic_status(report)
    report["semantic_observation"]["observed_steps"] = [
        step for step in report["workflow"] if step["status"] != "not-run"
    ]
    dispatch_evidence_ok, dispatch_reason = _dispatch_evidence_check(report)
    sequence_ok, sequence_reason = (
        _promotion_sequence_check(report) if dispatch_evidence_ok
        else (False, dispatch_reason)
    )
    session_ok = "session" not in report
    if isinstance(report.get("session"), dict) and report["session"].get("state") == "finalized":
        try:
            _validate_session_report(report)
            session_ok = True
        except (OSError, ValueError):
            session_ok = False
    if not session_ok:
        sequence_reason = "session is not finalized or its immutable record validation failed"
    binding_ok = "session" not in report
    if session_ok and "session" in report:
        try:
            source_path = type(SOURCE_PATH)(report["session"]["output_path"])
            source_hash = hashlib.sha256(source_path.read_bytes()).hexdigest()
            expected = _observation_binding(report, source_hash)
            _validate_observation_binding(report["semantic_observation"].get("dispatch_binding"), expected, True)
            binding_ok = True
        except (OSError, ValueError):
            binding_ok = False
    if session_ok and not binding_ok:
        sequence_reason = "external observations are not bound to this exact finalized session/report"
    semantic_passed = (
        report["semantic_observation"]["status"] == "passed"
        and dispatch_evidence_ok
        and sequence_ok
        and session_ok
        and binding_ok
    )
    report["semantic_observation"]["promotion_checks"] = {
        "dispatch_evidence": dispatch_evidence_ok,
        "dispatch_reason": dispatch_reason,
        "ordered_disjoint_event_trace": sequence_ok,
        "reason": sequence_reason,
        "finalized_session_integrity": session_ok,
        "semantic_dispatch_binding": binding_ok,
    }
    report["native_os_input_verified"] = bool(semantic_passed)
    if semantic_passed:
        report["gate"] = "passed"
        report["gate_reason"] = (
            "All required semantic workflow steps were observed and passed by an external "
            "observer after successful OS input dispatch."
        )
    elif report["semantic_observation"]["status"] == "failed":
        report["gate"] = "open"
        report["gate_reason"] = (
            "An external observer recorded a failed or blocked semantic workflow step; "
            "native OS input acceptance remains unverified."
        )
    elif report["semantic_observation"]["status"] == "passed":
        report["gate"] = "open"
        report["gate_reason"] = (
            "Semantic steps were marked passed, but no OS input dispatch evidence exists; "
            "no gate promotion is allowed."
            if not report.get("events")
            else f"Semantic steps were marked passed, but promotion checks failed: {sequence_reason}."
        )
    else:
        report["gate"] = "open"
        if report["semantic_observation"]["status"] == "partial":
            report["gate_reason"] = "The semantic workflow is incomplete; every required step must pass."
        else:
            if report.get("gate_reason", "").startswith(("All required semantic", "Semantic steps")):
                report.pop("gate_reason", None)
            report.setdefault(
                "gate_reason",
                "No external semantic workflow has been supplied; native input acceptance remains open.",
            )


def _annotate_report(report_path: Path, observation_path: Path, output: Path) -> None:
    try:
        report_bytes = _read_evidence_bytes(report_path)
        observation_bytes = _read_evidence_bytes(observation_path)
        report = _strict_json(report_bytes)
        observation_value = _strict_json(observation_bytes)
        observations = _validate_observations(observation_value)
    except (OSError, UnicodeDecodeError, json.JSONDecodeError, ValueError) as error:
        raise ValueError(f"could not load semantic observation: {error}") from error
    if not isinstance(report, dict) or type(report.get("schema_version")) is not int or report.get("schema_version") != 1:
        raise ValueError("annotated report must be a native input report with schema_version 1")
    _validate_report_workflow(report)
    if "session" in report:
        _validate_session_report(report, report_path)
        if report["session"]["state"] != "finalized":
            raise ValueError("session must be finalized before semantic annotation")
        if output == report_path:
            raise ValueError("annotate a finalized session to a separate output file")
    binding = observation_value.get("dispatch_binding")
    _validate_observation_binding(
        binding, _observation_binding(report, hashlib.sha256(report_bytes).hexdigest()), "session" in report,
    )
    _apply_observations(report, observations)
    if binding is not None:
        report["semantic_observation"]["dispatch_binding"] = binding
    report["semantic_observation"]["source"] = str(observation_path)
    report["semantic_observation"]["source_sha256"] = hashlib.sha256(observation_bytes).hexdigest()
    report["semantic_observation"]["dispatch_source"] = str(report_path)
    report["semantic_observation"]["dispatch_source_sha256"] = hashlib.sha256(report_bytes).hexdigest()
    _write(report, output)


def _write(report: dict[str, Any], output: Path) -> None:
    _refresh_gate(report)
    _write_json(report, output)


def _write_json(report: dict[str, Any], output: Path) -> None:
    output.parent.mkdir(parents=True, exist_ok=True)
    # Checkpoint after each event without risking a truncated previous record.
    temporary: Path | None = None
    try:
        with tempfile.NamedTemporaryFile(
            mode="w", encoding="utf-8", dir=output.parent,
            prefix=f".{output.name}.", suffix=".tmp", delete=False,
        ) as stream:
            # Keep the caller's Path flavour even when tests mock os.name to
            # exercise the Windows branch on a non-Windows host.
            temporary = output.with_name(os.path.basename(stream.name))
            json.dump(report, stream, indent=2, allow_nan=False)
            stream.write("\n")
            stream.flush()
            os.fsync(stream.fileno())
        os.replace(temporary, output)
    finally:
        if temporary is not None:
            temporary.unlink(missing_ok=True)


def _windows_api() -> dict[str, Any]:
    """Load the small user32 surface lazily, keeping non-Windows preflight portable."""
    user32 = ctypes.WinDLL("user32", use_last_error=True)
    kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
    user32.FindWindowW.argtypes = [wintypes.LPCWSTR, wintypes.LPCWSTR]
    user32.FindWindowW.restype = wintypes.HWND
    user32.IsWindowVisible.argtypes = [wintypes.HWND]
    user32.IsWindowVisible.restype = wintypes.BOOL
    user32.GetForegroundWindow.argtypes = []
    user32.GetForegroundWindow.restype = wintypes.HWND
    user32.SetForegroundWindow.argtypes = [wintypes.HWND]
    user32.SetForegroundWindow.restype = wintypes.BOOL
    user32.GetWindowRect.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.RECT)]
    user32.GetWindowRect.restype = wintypes.BOOL
    user32.GetClientRect.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.RECT)]
    user32.GetClientRect.restype = wintypes.BOOL
    user32.ClientToScreen.argtypes = [wintypes.HWND, ctypes.c_void_p]
    user32.ClientToScreen.restype = wintypes.BOOL
    user32.GetWindowTextW.argtypes = [wintypes.HWND, wintypes.LPWSTR, ctypes.c_int]
    user32.GetWindowTextW.restype = ctypes.c_int
    user32.GetWindowThreadProcessId.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.DWORD)]
    user32.GetWindowThreadProcessId.restype = wintypes.DWORD
    user32.EnumWindows.argtypes = [ctypes.c_void_p, wintypes.LPARAM]
    user32.EnumWindows.restype = wintypes.BOOL
    user32.GetLastInputInfo.argtypes = [ctypes.c_void_p]
    user32.GetLastInputInfo.restype = wintypes.BOOL
    user32.SendInput.argtypes = [wintypes.UINT, ctypes.c_void_p, ctypes.c_int]
    user32.SendInput.restype = wintypes.UINT
    user32.GetSystemMetrics.argtypes = [ctypes.c_int]
    user32.GetSystemMetrics.restype = ctypes.c_int
    user32.MonitorFromWindow.argtypes = [wintypes.HWND, wintypes.DWORD]
    user32.MonitorFromWindow.restype = wintypes.HANDLE
    user32.GetMonitorInfoW.argtypes = [wintypes.HANDLE, ctypes.c_void_p]
    user32.GetMonitorInfoW.restype = wintypes.BOOL
    # GetDpiForWindow arrived in Windows 10. Older hosts retain an explicit
    # unavailable field; querying it must not change process DPI awareness.
    if hasattr(user32, "GetDpiForWindow"):
        user32.GetDpiForWindow.argtypes = [wintypes.HWND]
        user32.GetDpiForWindow.restype = wintypes.UINT
    kernel32.GetLastError.restype = wintypes.DWORD
    kernel32.OpenProcess.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
    kernel32.OpenProcess.restype = wintypes.HANDLE
    kernel32.GetProcessTimes.argtypes = [wintypes.HANDLE] + [ctypes.POINTER(wintypes.FILETIME)] * 4
    kernel32.GetProcessTimes.restype = wintypes.BOOL
    kernel32.QueryFullProcessImageNameW.argtypes = [
        wintypes.HANDLE, wintypes.DWORD, wintypes.LPWSTR, ctypes.POINTER(wintypes.DWORD),
    ]
    kernel32.QueryFullProcessImageNameW.restype = wintypes.BOOL
    kernel32.CloseHandle.argtypes = [wintypes.HANDLE]
    kernel32.CloseHandle.restype = wintypes.BOOL
    return {"user32": user32, "kernel32": kernel32}


def _process_record(kernel32: Any, process_id: int) -> dict[str, Any]:
    """Bind PID reuse to a creation timestamp and the running image path."""
    handle = kernel32.OpenProcess(0x1000, False, process_id)
    if not handle:
        raise OSError("could not open target process for identity verification")
    try:
        created, exited, kernel, user = (wintypes.FILETIME() for _ in range(4))
        if not kernel32.GetProcessTimes(handle, *[ctypes.byref(item) for item in (created, exited, kernel, user)]):
            raise OSError("could not read target process creation time")
        image = ctypes.create_unicode_buffer(32768)
        size = wintypes.DWORD(len(image))
        if not kernel32.QueryFullProcessImageNameW(handle, 0, image, ctypes.byref(size)):
            raise OSError("could not read target process image path")
        return {
            "creation_time": (int(created.dwHighDateTime) << 32) | int(created.dwLowDateTime),
            "image_path": str(Path(image.value).resolve()),
        }
    finally:
        kernel32.CloseHandle(handle)


def _find_process_window(user32: Any, process_id: int) -> int:
    """Return the visible EZEE window owned by ``process_id`` if one exists."""
    found: list[int] = []
    callback_type = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)

    @callback_type
    def visit(hwnd: int, _lparam: int) -> int:
        if not user32.IsWindowVisible(hwnd):
            return 1
        owner = wintypes.DWORD()
        user32.GetWindowThreadProcessId(hwnd, ctypes.byref(owner))
        if int(owner.value) != process_id:
            return 1
        # A winit process can expose a tiny helper window before its editor.
        # Process ownership and visibility alone do not identify the work area.
        title = ctypes.create_unicode_buffer(512)
        user32.GetWindowTextW(hwnd, title, len(title))
        rect = wintypes.RECT()
        if (title.value == WINDOW_TITLE
                and user32.GetWindowRect(hwnd, ctypes.byref(rect))
                and rect.right - rect.left >= 128
                and rect.bottom - rect.top >= 128):
            found.append(int(hwnd))
            return 0
        return 1

    user32.EnumWindows(visit, 0)
    return found[0] if found else 0


class _KEYBDINPUT(ctypes.Structure):
    _fields_ = [
        ("wVk", ctypes.c_uint16),
        ("wScan", ctypes.c_uint16),
        ("dwFlags", ctypes.c_uint32),
        ("time", ctypes.c_uint32),
        ("dwExtraInfo", ctypes.c_size_t),
    ]


class _MOUSEINPUT(ctypes.Structure):
    _fields_ = [
        ("dx", ctypes.c_int32),
        ("dy", ctypes.c_int32),
        ("mouseData", ctypes.c_uint32),
        ("dwFlags", ctypes.c_uint32),
        ("time", ctypes.c_uint32),
        ("dwExtraInfo", ctypes.c_size_t),
    ]


class _HARDWAREINPUT(ctypes.Structure):
    _fields_ = [
        ("uMsg", ctypes.c_uint32),
        ("wParamL", ctypes.c_uint16),
        ("wParamH", ctypes.c_uint16),
    ]


class _INPUTUNION(ctypes.Union):
    _fields_ = [("mi", _MOUSEINPUT), ("ki", _KEYBDINPUT), ("hi", _HARDWAREINPUT)]


class _INPUT(ctypes.Structure):
    # SendInput requires the size of the full Win32 INPUT union, even when
    # sending a keyboard packet: 40 bytes on Windows x64, 28 on x86.
    _anonymous_ = ("payload",)
    _fields_ = [("type", ctypes.c_uint32), ("payload", _INPUTUNION)]


class _POINT(ctypes.Structure):
    _fields_ = [("x", ctypes.c_long), ("y", ctypes.c_long)]


KEYEVENTF_KEYUP = 0x0002
INPUT_KEYBOARD = 1
INPUT_MOUSE = 0
MOUSEEVENTF_MOVE = 0x0001
MOUSEEVENTF_LEFTDOWN = 0x0002
MOUSEEVENTF_LEFTUP = 0x0004
MOUSEEVENTF_ABSOLUTE = 0x8000
MOUSEEVENTF_VIRTUALDESK = 0x4000
VK = {
    "esc": 0x1B,
    "tab": 0x09,
    "enter": 0x0D,
    "space": 0x20,
    "backspace": 0x08,
    "delete": 0x2E,
    "q": 0x51,
    "w": 0x57,
    "e": 0x45,
    "r": 0x52,
    "b": 0x42,
    "i": 0x49,
    "g": 0x47,
    "s": 0x53,
    "f": 0x46,
    "1": 0x31,
    "2": 0x32,
    "3": 0x33,
    "4": 0x34,
    "5": 0x35,
    "up": 0x26,
    "down": 0x28,
    "left": 0x25,
    "right": 0x27,
    "f3": 0x72,
    "f4": 0x73,
}
# Use left-side virtual keys explicitly. Winit reads both generic and left/right
# entries from GetKeyboardState; generic VK_CONTROL/VK_SHIFT packets can be
# delivered successfully while leaving the side-specific state that winit
# samples unset on some Windows message-loop paths.
MODIFIER_VK = {"shift": 0xA0, "ctrl": 0xA2, "alt": 0xA4}


def _key_input(user32: Any, virtual_key: int, key_up: bool) -> int:
    item = _INPUT()
    item.type = INPUT_KEYBOARD
    item.ki.wVk = virtual_key
    item.ki.dwFlags = KEYEVENTF_KEYUP if key_up else 0
    sent = int(user32.SendInput(1, ctypes.byref(item), ctypes.sizeof(_INPUT)))
    return sent


def _window_record(user32: Any, hwnd: int) -> dict[str, Any]:
    rect = wintypes.RECT()
    has_rect = bool(user32.GetWindowRect(hwnd, ctypes.byref(rect)))
    foreground = int(user32.GetForegroundWindow() or 0)
    owner = wintypes.DWORD()
    if hwnd:
        user32.GetWindowThreadProcessId(hwnd, ctypes.byref(owner))
    return {
        "hwnd": int(hwnd or 0),
        "visible": bool(user32.IsWindowVisible(hwnd)) if hwnd else False,
        "foreground_hwnd": foreground,
        "is_foreground": bool(hwnd and foreground == int(hwnd)),
        "process_id": int(owner.value),
        "rect": [rect.left, rect.top, rect.right, rect.bottom] if has_rect else None,
    }


class _MONITORINFO(ctypes.Structure):
    _fields_ = [("cbSize", wintypes.DWORD), ("rcMonitor", wintypes.RECT),
                ("rcWork", wintypes.RECT), ("dwFlags", wintypes.DWORD)]


def _diagnostic_geometry(user32: Any, hwnd: int) -> dict[str, Any]:
    """Query coordinates without moving, activating, or resizing a window."""
    geometry: dict[str, Any] = {"client_rect": None, "client_screen_rect": None,
                                "dpi": None, "monitor": None}
    if not hwnd:
        return geometry
    rect = wintypes.RECT()
    if user32.GetClientRect(hwnd, ctypes.byref(rect)):
        geometry["client_rect"] = [rect.left, rect.top, rect.right, rect.bottom]
        origin, corner = _POINT(rect.left, rect.top), _POINT(rect.right, rect.bottom)
        if (user32.ClientToScreen(hwnd, ctypes.byref(origin))
                and user32.ClientToScreen(hwnd, ctypes.byref(corner))):
            geometry["client_screen_rect"] = [origin.x, origin.y, corner.x, corner.y]
    get_dpi = getattr(user32, "GetDpiForWindow", None)
    if get_dpi is not None:
        try:
            geometry["dpi"] = int(get_dpi(hwnd)) or None
        except (TypeError, ValueError, OSError):
            geometry["dpi"] = None
    try:
        monitor = user32.MonitorFromWindow(hwnd, 0)  # MONITOR_DEFAULTTONULL
        monitor_value = int(monitor or 0)
    except (AttributeError, TypeError, ValueError, OSError):
        monitor_value = 0
    if monitor_value:
        info = _MONITORINFO()
        info.cbSize = ctypes.sizeof(info)
        if user32.GetMonitorInfoW(monitor_value, ctypes.byref(info)):
            geometry["monitor"] = {
                "handle": monitor_value,
                "rect": [info.rcMonitor.left, info.rcMonitor.top, info.rcMonitor.right, info.rcMonitor.bottom],
                "work_rect": [info.rcWork.left, info.rcWork.top, info.rcWork.right, info.rcWork.bottom],
                "primary": bool(info.dwFlags & 1),
            }
    return geometry


def _diagnostic_file(path: Path) -> dict[str, Any]:
    result: dict[str, Any] = {"path": str(path.resolve()), "sha256": None}
    try:
        digest = hashlib.sha256()
        size = 0
        with path.open("rb") as stream:
            before = os.fstat(stream.fileno())
            for chunk in iter(lambda: stream.read(1024 * 1024), b""):
                digest.update(chunk)
                size += len(chunk)
            after = os.fstat(stream.fileno())
        result.update({"sha256": digest.hexdigest(), "size_bytes": size,
                       "stable_during_read": before.st_size == after.st_size == size
                       and before.st_mtime_ns == after.st_mtime_ns})
    except OSError as error:
        result["error"] = {"type": type(error).__name__, "message": str(error)}
    return result


def _diagnostic_process(kernel32: Any, process_id: int) -> dict[str, Any] | None:
    if not process_id:
        return None
    result: dict[str, Any] = {"process_id": process_id}
    try:
        result.update(_process_record(kernel32, process_id))
        result["image"] = _diagnostic_file(type(SOURCE_PATH)(result["image_path"]))
    except (OSError, ValueError) as error:
        result["error"] = {"type": type(error).__name__, "message": str(error)}
    return result


def _diagnose_window(args: argparse.Namespace, output: Path) -> int:
    if (args.session or args.launch or args.send_input or args.input_events or args.settings
            or args.annotate_report or args.observation_file or args.prepare_observation
            or args.chunk_id or args.expect_head):
        raise ValueError("--diagnose-window is read-only and cannot combine with launch, dispatch, session, or annotation")
    if output.exists():
        raise ValueError("window diagnostics require a new output path to preserve prior evidence")
    channel = _observation_channel(args.observation_channel.resolve() if args.observation_channel else None)
    report = _base_report(str(args.binary) if args.binary else None, output)
    diagnostic: dict[str, Any] = {
        "schema_version": 1,
        "mode": "read-only-window-diagnostics",
        "helper": _helper_identity(),
        "expected_binary": _diagnostic_file(args.binary.resolve()) if args.binary else None,
        "target_window": None,
        "foreground_window": None,
        "target_process": None,
        "foreground_process": None,
        "display": None,
        "observation_channel": channel,
        "boundary": "A sequential Win32 query snapshot, not a capture or acceptance run. Win32 coordinates may be DPI virtualized; DPI is returned in the helper's awareness context. No input, activation, launch, or close is performed.",
    }
    report["window_diagnostics"] = diagnostic
    report["gate_reason"] = "Read-only window diagnostics; visible outcomes and native acceptance remain unverified."
    if os.name != "nt":
        report["environment"]["interactive_desktop"] = False
        diagnostic["status"] = "windows-unavailable"
        _write(report, output)
        return 0
    api = _windows_api()
    user32, kernel32 = api["user32"], api["kernel32"]
    hwnd = int(user32.FindWindowW(None, WINDOW_TITLE) or 0)
    target = _window_record(user32, hwnd)
    foreground = _window_record(user32, int(user32.GetForegroundWindow() or 0))
    report["environment"]["interactive_desktop"] = bool(foreground["hwnd"])
    diagnostic.update({
        "status": "window-found" if hwnd else "window-not-found",
        "window_selection": "First exact title match from FindWindowW; confirm the recorded HWND/process with the observer. Window uniqueness is not established.",
        "target_window": {**target, **_diagnostic_geometry(user32, hwnd)},
        "foreground_window": foreground,
        "target_process": _diagnostic_process(kernel32, target["process_id"]),
        "foreground_process": _diagnostic_process(kernel32, foreground["process_id"]),
        "display": {
            "primary_size": [int(user32.GetSystemMetrics(0)), int(user32.GetSystemMetrics(1))],
            "virtual_desktop_rect": [int(user32.GetSystemMetrics(76)), int(user32.GetSystemMetrics(77)),
                                     int(user32.GetSystemMetrics(78)), int(user32.GetSystemMetrics(79))],
            "virtual_desktop_rect_format": "x,y,width,height",
            "monitor_count": int(user32.GetSystemMetrics(80)),
        },
    })
    if channel.get("target"):
        channel["matches_current_target"] = channel["target"] == {name: target[name] for name in ("hwnd", "process_id")}
    expected = diagnostic["expected_binary"]
    actual = diagnostic["target_process"]
    diagnostic["target_matches_expected_binary"] = (
        expected["sha256"] == actual.get("image", {}).get("sha256")
        and expected["path"].casefold() == actual.get("image_path", "").casefold()
        if expected and expected.get("sha256") and actual and actual.get("image", {}).get("sha256") else None
    )
    _write(report, output)
    return 0


def _key_parts(key: str) -> tuple[str, list[str], str]:
    normalized = key.strip().lower().replace(" ", "")
    parts = normalized.split("+")
    if not normalized or any(not part for part in parts):
        raise ValueError("key must be a supported key name, optionally prefixed by modifiers")
    modifiers = parts[:-1]
    main = parts[-1]
    if any(modifier not in MODIFIER_VK for modifier in modifiers) or main in MODIFIER_VK:
        raise ValueError(
            f"key {key!r} needs one non-modifier key; use modifiers such as shift/ctrl/alt"
        )
    if len(set(modifiers)) != len(modifiers):
        raise ValueError(f"key {key!r} contains a repeated modifier")
    if main not in VK:
        raise ValueError(
            f"unsupported key {key!r}; use one of {sorted(VK)} with optional "
            f"modifiers {sorted(MODIFIER_VK)}"
        )
    return normalized, modifiers, main


def _send_key(user32: Any, key: str) -> dict[str, Any]:
    normalized, modifiers, main = _key_parts(key)
    code = VK[main]
    packets: list[int] = []
    held_modifiers: list[str] = []
    cleanup: list[dict[str, Any]] = []
    down, up = 0, 0
    primary_released = False
    dispatch_ok = True
    try:
        for modifier in modifiers:
            sent = _key_input(user32, MODIFIER_VK[modifier], False)
            packets.append(sent)
            if sent != 1:
                dispatch_ok = False
                break
            held_modifiers.append(modifier)
            # Give the target window a message-loop turn to publish the
            # modifier state before the primary key packet arrives. Winit
            # derives egui modifiers from the target thread keyboard state;
            # back-to-back injected packets can otherwise be observed as an
            # unmodified key even though both packets were delivered.
            time.sleep(0.03)
        if dispatch_ok:
            down = _key_input(user32, code, False)
            packets.append(down)
            dispatch_ok = down == 1
        if dispatch_ok:
            up = _key_input(user32, code, True)
            packets.append(up)
            primary_released = up == 1
            dispatch_ok = primary_released
    finally:
        # A partial SendInput failure must stop the chord and release keys that
        # were accepted before it. Cleanup cannot turn failed dispatch into a
        # pass. All outstanding releases are attempted in reverse order.
        if down == 1 and not primary_released:
            sent = _key_input(user32, code, True)
            cleanup.append({"key": main, "virtual_key": code, "sent": sent})
        for modifier in reversed(held_modifiers):
            sent = _key_input(user32, MODIFIER_VK[modifier], True)
            cleanup.append({"key": modifier, "virtual_key": MODIFIER_VK[modifier], "sent": sent})
        dispatch_ok = dispatch_ok and all(entry["sent"] == 1 for entry in cleanup)
    return {
        "key": normalized,
        "virtual_key": code,
        "modifiers": modifiers,
        "keydown_sent": down,
        "keyup_sent": up,
        "modifier_keyups_sent": [entry["sent"] for entry in cleanup if entry["key"] in MODIFIER_VK],
        "cleanup": cleanup,
        "dispatch_ok": dispatch_ok,
    }


def _absolute_screen_point(user32: Any, screen_x: int, screen_y: int) -> tuple[int, int]:
    """Convert a screen pixel to SendInput's virtual-desktop coordinates."""
    origin_x = int(user32.GetSystemMetrics(76))  # SM_XVIRTUALSCREEN
    origin_y = int(user32.GetSystemMetrics(77))  # SM_YVIRTUALSCREEN
    width = int(user32.GetSystemMetrics(78))  # SM_CXVIRTUALSCREEN
    height = int(user32.GetSystemMetrics(79))  # SM_CYVIRTUALSCREEN
    if width < 2 or height < 2:
        raise ValueError("Windows returned an invalid virtual desktop size")
    x = round((screen_x - origin_x) * 65535 / (width - 1))
    y = round((screen_y - origin_y) * 65535 / (height - 1))
    return max(0, min(65535, x)), max(0, min(65535, y))


def _mouse_input(user32: Any, screen_x: int, screen_y: int, flags: int) -> int:
    item = _INPUT()
    item.type = INPUT_MOUSE
    item.mi.dx, item.mi.dy = _absolute_screen_point(user32, screen_x, screen_y)
    item.mi.dwFlags = flags
    return int(user32.SendInput(1, ctypes.byref(item), ctypes.sizeof(_INPUT)))


def _client_to_screen(user32: Any, hwnd: int, client_x: int, client_y: int) -> tuple[int, int]:
    client = wintypes.RECT()
    if not user32.GetClientRect(hwnd, ctypes.byref(client)):
        raise ValueError("Windows could not read the EZEE client bounds")
    if not (client.left <= client_x < client.right and client.top <= client_y < client.bottom):
        raise ValueError(
            f"click {client_x},{client_y} is outside the EZEE client bounds "
            f"{client.right - client.left}x{client.bottom - client.top}"
        )
    point = _POINT(client_x, client_y)
    if not user32.ClientToScreen(hwnd, ctypes.byref(point)):
        raise ValueError("Windows could not convert EZEE client coordinates to screen coordinates")
    return int(point.x), int(point.y)


def _send_click(user32: Any, screen_x: int, screen_y: int) -> dict[str, Any]:
    """Dispatch one left click at an absolute screen pixel."""
    flags = MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK
    down = _mouse_input(user32, screen_x, screen_y, flags | MOUSEEVENTF_LEFTDOWN)
    up = _mouse_input(user32, screen_x, screen_y, flags | MOUSEEVENTF_LEFTUP)
    return {"screen": [screen_x, screen_y], "mousedown_sent": down,
            "mouseup_sent": up, "dispatch_ok": down == 1 and up == 1}


def _parse_click(value: str) -> tuple[int, int]:
    try:
        x_text, y_text = value.split(",", 1)
        return int(x_text.strip()), int(y_text.strip())
    except (TypeError, ValueError) as exc:
        raise ValueError("click must be written as x,y pixel coordinates") from exc


def _parse_key(value: str) -> str:
    normalized, _, _ = _key_parts(value)
    return normalized


def _parse_seconds(value: str) -> float:
    seconds = float(value)
    if not math.isfinite(seconds) or seconds < 0:
        raise ValueError("seconds must be finite and nonnegative")
    return seconds


class _OrderedInput(argparse.Action):
    """Collect repeatable key/click flags without regrouping their order."""

    def __call__(self, parser, namespace, values, option_string=None):
        events = list(getattr(namespace, self.dest, None) or [])
        event = ({"kind": "key", "key": values} if self.const == "key" else
                 {"kind": "click", "client": list(values)})
        events.append(event)
        setattr(namespace, self.dest, events)


def run(args: argparse.Namespace) -> int:
    output = args.output.resolve()
    if args.diagnose_window:
        return _diagnose_window(args, output)
    if args.observation_channel:
        raise ValueError("--observation-channel requires --diagnose-window")
    if args.prepare_observation:
        if (args.session or args.launch or args.send_input or args.input_events or args.binary
                or args.settings or args.annotate_report or args.observation_file or args.chunk_id or args.expect_head):
            raise ValueError("--prepare-observation is read-only and cannot combine with dispatch, session mutation, or annotation")
        _prepare_observation(args.prepare_observation.resolve(), output)
        return 0
    if args.session:
        return _run_session(args, output)
    if args.chunk_id or args.expect_head:
        raise ValueError("--chunk-id and --expect-head require --session")
    if args.annotate_report:
        if not args.observation_file:
            raise ValueError("--annotate-report requires --observation-file")
        _annotate_report(
            args.annotate_report.resolve(),
            args.observation_file.resolve(),
            output,
        )
        return 0
    report = _base_report(str(args.binary) if args.binary else None, output)
    if args.observation_file:
        raise ValueError("--observation-file requires --annotate-report after input dispatch is complete")
    requested = args.input_events or []
    report["requested_events"] = requested
    if args.send_input and not requested:
        raise ValueError("--send-input requires at least one --key or --click")
    if os.name != "nt":
        report["environment"]["interactive_desktop"] = False
        report["gate_reason"] = "Windows user32 input is unavailable on this host."
        _write(report, output)
        return 0
    api = _windows_api()
    user32 = api["user32"]
    report["environment"]["interactive_desktop"] = bool(user32.GetForegroundWindow())
    hwnd = int(user32.FindWindowW(None, WINDOW_TITLE) or 0)
    report["window_before"] = _window_record(user32, hwnd)

    process: subprocess.Popen[str] | None = None
    try:
        if args.launch:
            if not args.binary:
                raise ValueError("--launch requires --binary")
            report["launch"]["requested"] = True
            hwnd = 0  # Never fall back to a different editor if this launch fails.
            settings = args.settings.resolve() if args.settings else output.with_suffix(".settings.json")
            settings.parent.mkdir(parents=True, exist_ok=True)
            process = subprocess.Popen(
                [str(args.binary.resolve()), "--settings", str(settings)],
                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
            )
            report["launch"]["pid"] = process.pid
            deadline = time.monotonic() + args.wait_seconds
            while time.monotonic() < deadline:
                if process.poll() is not None:
                    report["launch"]["exit_code"] = process.returncode
                    break
                hwnd = _find_process_window(user32, process.pid)
                if hwnd:
                    break
                time.sleep(0.1)
            report["launch"]["started"] = bool(hwnd)
            report["launch"]["window"] = _window_record(user32, hwnd)

        if not hwnd:
            report["gate_reason"] = "The EZEE window was not found; no OS input was sent."
            _write(report, output)
            return 0

        if args.send_input:
            expected_pid = (process.pid if process is not None else
                            _window_record(user32, hwnd)["process_id"])
            report["target_process_id"] = expected_pid
            activated = bool(user32.SetForegroundWindow(hwnd))
            report["activation"] = {
                "set_foreground_returned": activated,
                "window": _window_record(user32, hwnd),
            }
            if not report["activation"]["window"]["is_foreground"]:
                report["gate_reason"] = "Windows did not report EZEE as foreground; input was withheld."
                _write(report, output)
                return 0
            _write(report, output)
            for index, requested_event in enumerate(requested):
                before = _window_record(user32, hwnd)
                if (not before["is_foreground"] or not before["visible"]
                        or not expected_pid or before["process_id"] != expected_pid):
                    report["gate_reason"] = (
                        "EZEE lost foreground focus, visibility, or process ownership; "
                        "remaining input was withheld."
                    )
                    report["withheld_from_event"] = index
                    report["window_at_stop"] = before
                    _write(report, output)
                    return 0
                if requested_event["kind"] == "key":
                    event = _send_key(user32, requested_event["key"])
                else:
                    x, y = requested_event["client"]
                    screen_x, screen_y = _client_to_screen(user32, hwnd, x, y)
                    event = _send_click(user32, screen_x, screen_y)
                    event["client"] = [x, y]
                event["sequence"] = index
                event["kind"] = requested_event["kind"]
                event["date_utc"] = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())
                event["window_before"] = before
                event["window"] = _window_record(user32, hwnd)
                report["events"].append(event)
                _write(report, output)
                if not event["dispatch_ok"]:
                    report["gate_reason"] = (
                        "Windows rejected an input packet; remaining input was withheld. "
                        "Semantic acceptance remains unverified."
                    )
                    report["withheld_from_event"] = index + 1
                    _write(report, output)
                    return 0
                time.sleep(args.key_delay)
            report["gate_reason"] = (
                "Keyboard and/or pointer packets were dispatched to the foreground EZEE window. "
                "Record visible semantic results before marking this gate passed."
                if all(event["dispatch_ok"] for event in report["events"])
                else "Windows rejected one or more input packets; semantic acceptance remains unverified."
            )
        else:
            report["gate_reason"] = "Preflight only; pass --send-input to dispatch explicitly requested keys."
        _write(report, output)
        return 0
    except (OSError, ValueError) as error:
        report["gate_reason"] = "Input sequence stopped on an error; semantic acceptance remains unverified."
        report["error"] = {"type": type(error).__name__, "message": str(error)}
        report["withheld_from_event"] = len(report["events"])
        _write(report, output)
        return 1
    finally:
        if process is not None and process.poll() is None:
            process.terminate()
            try:
                process.wait(timeout=5)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait(timeout=5)


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True, help="JSON evidence path")
    parser.add_argument("--binary", type=Path, help="ezee-app.exe, required with --launch")
    parser.add_argument("--settings", type=Path, help="isolated settings path for --launch")
    parser.add_argument("--launch", action="store_true", help="launch EZEE and find its window")
    parser.add_argument("--send-input", action="store_true", help="send the explicit key/click sequence")
    parser.add_argument("--session", choices=("create", "append", "finalize"),
                        help="record a resumable session against an already-open editor")
    parser.add_argument("--chunk-id", help="unique caller label for a session append")
    parser.add_argument("--expect-head", help="required current session head_hash for append/finalize")
    parser.add_argument("--prepare-observation", type=Path,
                        help="read-only observer template and diagnostics for an existing dispatch report")
    parser.add_argument("--diagnose-window", action="store_true",
                        help="read-only target/foreground/window/display/process diagnostics; never sends input")
    parser.add_argument("--observation-channel", type=Path,
                        help="observer JSON recording capture/accessibility limitations for --diagnose-window")
    parser.add_argument(
        "--observation-file", type=Path,
        help="external observer JSON with structured semantic workflow outcomes",
    )
    parser.add_argument(
        "--annotate-report", type=Path,
        help="existing native report to annotate from --observation-file",
    )
    parser.add_argument("--key", dest="input_events", action=_OrderedInput, const="key",
                        type=_parse_key, default=None,
                        help="key or modifier+key to send in flag order; repeatable (requires --send-input)")
    parser.add_argument("--click", dest="input_events", action=_OrderedInput, const="click",
                        type=_parse_click, default=None,
                        help="left-click client pixel x,y, in flag order; repeatable (requires --send-input)")
    parser.add_argument("--key-delay", type=_parse_seconds, default=0.15, help="seconds between input events")
    parser.add_argument("--wait-seconds", type=_parse_seconds, default=15.0,
                        help="seconds to wait for a launched window")
    return parser


if __name__ == "__main__":
    raise SystemExit(run(build_parser().parse_args()))


