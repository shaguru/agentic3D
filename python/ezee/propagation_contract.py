"""Metadata-only parity for the generalized Boolean propagation envelope.

The Rust core owns the numerical witnesses.  This module validates the stable
serialized envelope so Python agents and MCP clients can inspect one canonical
set of classification, construction, stitching, volume, and represented
output bounds without opening a publication or mutation path.
"""
from __future__ import annotations

import hashlib
import json
import math
import re
from numbers import Real
from typing import Any, Mapping


PROPAGATION_ENVELOPE_VERSION = 1
_OPERATIONS = ("union", "intersection", "difference")
_INTERVALS = (
    "classification",
    "construction",
    "stitching",
    "volume",
    "output",
)


class PropagationContractError(ValueError):
    """Deterministic malformed or unavailable propagation input."""


def _bool(value: Any, label: str) -> bool:
    if not isinstance(value, bool):
        raise PropagationContractError(f"{label} must be boolean")
    return value


def _non_negative_int(value: Any, label: str) -> int:
    if isinstance(value, bool) or not isinstance(value, int) or value < 0:
        raise PropagationContractError(f"{label} must be a non-negative integer")
    return value


def _finite_number(value: Any, label: str) -> float:
    if isinstance(value, bool) or not isinstance(value, Real):
        raise PropagationContractError(f"{label} must be a finite number")
    try:
        result = float(value)
    except (OverflowError, ValueError) as error:
        raise PropagationContractError(f"{label} must be a finite number") from error
    if not math.isfinite(result):
        raise PropagationContractError(f"{label} must be a finite number")
    return result


def _interval(value: Any, label: str) -> dict[str, float]:
    if not isinstance(value, Mapping):
        raise PropagationContractError(f"{label} must be an object")
    unknown = sorted(set(value) - {"lower", "upper"})
    if unknown:
        raise PropagationContractError(
            f"{label} has unknown fields: {', '.join(unknown)}"
        )
    lower = _finite_number(value.get("lower"), f"{label}.lower")
    upper = _finite_number(value.get("upper"), f"{label}.upper")
    if lower < 0.0:
        raise PropagationContractError(f"{label}.lower must be non-negative")
    if lower > upper:
        raise PropagationContractError(f"{label} must be ordered")
    return {"lower": lower, "upper": upper}


def _failures(value: Any, label: str = "missing_proofs") -> list[str]:
    if not isinstance(value, list) or any(
        not isinstance(item, str) or not item.strip() for item in value
    ):
        raise PropagationContractError(
            f"{label} must be an array of non-empty strings"
        )
    canonical = sorted(set(item.strip() for item in value))
    if canonical != value:
        raise PropagationContractError(
            f"{label} must be sorted and duplicate-free"
        )
    return canonical


def _rust_interval(value: Any, label: str) -> list[float]:
    if not isinstance(value, list) or len(value) != 2:
        raise PropagationContractError(f"{label} must be an array of two numbers")
    interval = _interval({"lower": value[0], "upper": value[1]}, label)
    return [interval["lower"], interval["upper"]]


def _digest(identity: Mapping[str, Any]) -> str:
    encoded = json.dumps(identity, sort_keys=True, separators=(",", ":")).encode(
        "utf-8"
    )
    return hashlib.blake2b(encoded, digest_size=32).hexdigest()


def general_boolean_propagation_envelope_contract(
    envelope: Mapping[str, Any],
) -> dict[str, Any]:
    """Canonicalize one diagnostic generalized Boolean propagation envelope.

    The supplied digest remains the Rust-side witness identity.  The returned
    ``canonical_identity_digest`` is calculated from the normalized metadata so
    Python callers can detect local changes without pretending to certify the
    numerical proof. Rust's v1 arrays, aggregate, and proof-reason names are
    preserved. The earlier Python-only v1 object format remains accepted for
    existing callers; formats cannot be mixed and no synthetic check count is
    added to Rust data. Certification, publication, and mutation are always
    unavailable in this contract.
    """
    if not isinstance(envelope, Mapping):
        raise PropagationContractError("propagation envelope must be an object")
    rust_wire = "aggregate_interval" in envelope or "missing_proof_reasons" in envelope
    common = {
        "version",
        "operation",
        "classification_interval",
        "construction_interval",
        "stitching_interval",
        "volume_interval",
        "output_interval",
        "complete",
        "certified",
        "publication_ready",
        "mutation_ready",
        "digest",
    }
    allowed = common | (
        {"aggregate_interval", "missing_proof_reasons"}
        if rust_wire else {"checks", "missing_proofs"}
    )
    unknown = sorted(set(envelope) - allowed)
    if unknown:
        raise PropagationContractError(
            f"propagation envelope has unknown fields: {', '.join(unknown)}"
        )
    if (
        type(envelope.get("version")) is not int
        or envelope["version"] != PROPAGATION_ENVELOPE_VERSION
    ):
        raise PropagationContractError(
            f"unsupported propagation envelope version {envelope.get('version')}"
        )
    operation = envelope.get("operation")
    if operation not in _OPERATIONS:
        raise PropagationContractError(
            f"operation must be one of {', '.join(_OPERATIONS)}"
        )
    validate_interval = _rust_interval if rust_wire else _interval
    intervals = {
        name: validate_interval(envelope.get(f"{name}_interval"), f"{name}_interval")
        for name in _INTERVALS
    }
    if rust_wire:
        aggregate = _rust_interval(
            envelope.get("aggregate_interval"), "aggregate_interval"
        )
        try:
            lower_sum = math.fsum(interval[0] for interval in intervals.values())
            upper_sum = math.fsum(interval[1] for interval in intervals.values())
        except OverflowError as error:
            raise PropagationContractError(
                "aggregate interval sum must be finite"
            ) from error
        if aggregate[0] > lower_sum or aggregate[1] < upper_sum:
            raise PropagationContractError(
                "aggregate_interval must enclose the component sum"
            )
        missing_proofs = _failures(
            envelope.get("missing_proof_reasons"), "missing_proof_reasons"
        )
        format_fields = {
            "aggregate_interval": aggregate,
            "missing_proof_reasons": missing_proofs,
        }
    else:
        checks = _non_negative_int(envelope.get("checks"), "checks")
        missing_proofs = _failures(envelope.get("missing_proofs"))
        format_fields = {"checks": checks, "missing_proofs": missing_proofs}
    complete = _bool(envelope.get("complete"), "complete")
    if envelope.get("certified") is not False:
        raise PropagationContractError("certified must remain false")
    if envelope.get("publication_ready") is not False:
        raise PropagationContractError("publication_ready must remain false")
    if envelope.get("mutation_ready") is not False:
        raise PropagationContractError("mutation_ready must remain false")
    digest = envelope.get("digest")
    if not isinstance(digest, str) or re.fullmatch(r"[0-9a-f]{64}", digest) is None:
        raise PropagationContractError(
            "digest must be a 64-character lowercase hexadecimal string"
        )
    # Rust's complete flag records completed engineering audits. It does not
    # certify the open exact-predicate, root, or represented-output proofs.
    if not rust_wire and complete and missing_proofs:
        raise PropagationContractError(
            "complete propagation evidence cannot have missing proofs"
        )

    identity = {
        "version": PROPAGATION_ENVELOPE_VERSION,
        "operation": operation,
        **{f"{name}_interval": intervals[name] for name in _INTERVALS},
        **format_fields,
        "complete": complete,
        "certified": False,
        "publication_ready": False,
        "mutation_ready": False,
    }
    unavailable = set(missing_proofs)
    unavailable.add("propagated_error_certified")
    unavailable.add("output_geometry_qualified")
    unavailable.add("scene_dependency_qualified")
    unavailable.add("transactional_apply")
    status = "complete_unqualified" if complete else "incomplete"
    canonical = {**identity, "digest": digest}
    return {
        "version": PROPAGATION_ENVELOPE_VERSION,
        "status": status,
        "envelope": canonical,
        "digest": digest,
        "canonical_identity_digest": _digest(identity),
        "diagnostic_only": True,
        "certified": False,
        "publication_available": False,
        "mutation_available": False,
        "unavailable_gates": sorted(unavailable),
    }


def propagation_envelope_schemas() -> dict[str, Any]:
    """Return MCP-compatible input and output schemas."""
    interval = {
        "type": "object",
        "properties": {
            "lower": {"type": "number", "minimum": 0},
            "upper": {"type": "number", "minimum": 0},
        },
        "required": ["lower", "upper"],
        "additionalProperties": False,
    }
    legacy_schema = {
        "type": "object",
        "properties": {
            "version": {"const": PROPAGATION_ENVELOPE_VERSION},
            "operation": {"enum": list(_OPERATIONS)},
            **{f"{name}_interval": interval for name in _INTERVALS},
            "checks": {"type": "integer", "minimum": 0},
            "missing_proofs": {
                "type": "array", "items": {"type": "string", "minLength": 1}
            },
            "complete": {"type": "boolean"},
            "certified": {"const": False},
            "publication_ready": {"const": False},
            "mutation_ready": {"const": False},
            "digest": {"type": "string", "pattern": "^[0-9a-f]{64}$"},
        },
        "required": [
            "version",
            "operation",
            *[f"{name}_interval" for name in _INTERVALS],
            "checks",
            "missing_proofs",
            "complete",
            "certified",
            "publication_ready",
            "mutation_ready",
            "digest",
        ],
        "additionalProperties": False,
    }
    rust_interval = {
        "type": "array",
        "items": {"type": "number", "minimum": 0},
        "minItems": 2,
        "maxItems": 2,
    }
    rust_schema = {
        "type": "object",
        "properties": {
            "version": {"const": PROPAGATION_ENVELOPE_VERSION},
            "operation": {"enum": list(_OPERATIONS)},
            **{f"{name}_interval": rust_interval for name in (*_INTERVALS, "aggregate")},
            "missing_proof_reasons": {
                "type": "array", "items": {"type": "string", "minLength": 1},
                "uniqueItems": True,
            },
            "complete": {"type": "boolean"},
            "certified": {"const": False},
            "publication_ready": {"const": False},
            "mutation_ready": {"const": False},
            "digest": {"type": "string", "pattern": "^[0-9a-f]{64}$"},
        },
        "required": [
            "version", "operation",
            *[f"{name}_interval" for name in (*_INTERVALS, "aggregate")],
            "missing_proof_reasons", "complete", "certified", "publication_ready",
            "mutation_ready", "digest",
        ],
        "additionalProperties": False,
    }
    input_schema = {"oneOf": [rust_schema, legacy_schema]}
    output_schema = {
        "type": "object",
        "properties": {
            "version": {"const": PROPAGATION_ENVELOPE_VERSION},
            "status": {"enum": ["complete_unqualified", "incomplete"]},
            "envelope": input_schema,
            "digest": {"type": "string", "pattern": "^[0-9a-f]{64}$"},
            "canonical_identity_digest": {
                "type": "string",
                "pattern": "^[0-9a-f]{64}$",
            },
            "diagnostic_only": {"const": True},
            "certified": {"const": False},
            "publication_available": {"const": False},
            "mutation_available": {"const": False},
            "unavailable_gates": {
                "type": "array",
                "items": {"type": "string", "minLength": 1},
                "minItems": 1,
            },
        },
        "required": [
            "version",
            "status",
            "envelope",
            "digest",
            "canonical_identity_digest",
            "diagnostic_only",
            "certified",
            "publication_available",
            "mutation_available",
            "unavailable_gates",
        ],
        "additionalProperties": False,
    }
    return {"input": input_schema, "output": output_schema}


__all__ = [
    "PROPAGATION_ENVELOPE_VERSION",
    "PropagationContractError",
    "general_boolean_propagation_envelope_contract",
    "propagation_envelope_schemas",
]
