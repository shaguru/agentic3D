"""Metadata-only parity for the generalized Boolean qualification matrix.

The Rust core owns geometry evaluation and the authoritative evidence digest.
This module validates and canonicalizes a serialized evidence matrix so Python
agents and MCP clients can inspect the same predicate, construction, contact,
and represented-output boundaries without opening a mutation path.
"""
from __future__ import annotations

import hashlib
import json
from typing import Any, Mapping


QUALIFICATION_EVIDENCE_VERSION = 1
_DOMAINS = ("predicate", "construction", "contact", "output")
_DOMAIN_GATES = {
    "predicate": "predicate_qualified",
    "construction": "construction_qualified",
    "contact": "contact_qualified",
    "output": "output_qualified",
}


class QualificationContractError(ValueError):
    """Deterministic malformed or unavailable qualification-contract input."""


def _bool(value: Any, label: str) -> bool:
    if not isinstance(value, bool):
        raise QualificationContractError(f"{label} must be boolean")
    return value


def _non_negative_int(value: Any, label: str) -> int:
    if isinstance(value, bool) or not isinstance(value, int) or value < 0:
        raise QualificationContractError(f"{label} must be a non-negative integer")
    return value


def _failures(value: Any, label: str) -> list[str]:
    if not isinstance(value, list) or any(
        not isinstance(item, str) or not item.strip() for item in value
    ):
        raise QualificationContractError(f"{label} must be an array of non-empty strings")
    canonical = sorted(set(item.strip() for item in value))
    if canonical != value:
        raise QualificationContractError(f"{label} must be sorted and duplicate-free")
    return canonical


def _domain(value: Any, expected: str) -> dict[str, Any]:
    if not isinstance(value, Mapping):
        raise QualificationContractError(f"{expected} evidence must be an object")
    allowed = {"domain", "complete", "qualified", "checks", "failures"}
    unknown = sorted(set(value) - allowed)
    if unknown:
        raise QualificationContractError(
            f"{expected} evidence has unknown fields: {', '.join(unknown)}"
        )
    if value.get("domain") != expected:
        raise QualificationContractError(f"{expected} evidence domain is not canonical")
    complete = _bool(value.get("complete"), f"{expected}.complete")
    qualified = _bool(value.get("qualified"), f"{expected}.qualified")
    checks = _non_negative_int(value.get("checks"), f"{expected}.checks")
    failures = _failures(value.get("failures"), f"{expected}.failures")
    if qualified and failures:
        raise QualificationContractError(
            f"{expected} cannot be qualified while failures are present"
        )
    return {
        "domain": expected,
        "complete": complete,
        "qualified": qualified,
        "checks": checks,
        "failures": failures,
    }


def _digest(identity: Mapping[str, Any]) -> str:
    encoded = json.dumps(identity, sort_keys=True, separators=(",", ":")).encode("utf-8")
    return hashlib.blake2b(encoded, digest_size=32).hexdigest()


def general_boolean_qualification_evidence_contract(
    matrix: Mapping[str, Any],
) -> dict[str, Any]:
    """Canonicalize a diagnostic Boolean evidence matrix.

    The input mirrors Rust's ``GeneralBooleanQualificationEvidenceMatrix``.
    Publication and mutation are deliberately hard-false in the returned
    contract, even when every diagnostic domain reports qualified evidence.
    """
    if not isinstance(matrix, Mapping):
        raise QualificationContractError("qualification evidence must be an object")
    allowed = {
        "version", "predicate", "construction", "contact", "output",
        "all_complete", "all_qualified", "publication_ready", "mutation_ready",
        "digest",
    }
    unknown = sorted(set(matrix) - allowed)
    if unknown:
        raise QualificationContractError(
            f"qualification evidence has unknown fields: {', '.join(unknown)}"
        )
    version = matrix.get("version")
    if version != QUALIFICATION_EVIDENCE_VERSION:
        raise QualificationContractError(
            f"unsupported qualification evidence version {version}"
        )
    domains = {
        name: _domain(matrix.get(name), name)
        for name in _DOMAINS
    }
    all_complete = _bool(matrix.get("all_complete"), "all_complete")
    all_qualified = _bool(matrix.get("all_qualified"), "all_qualified")
    expected_complete = all(item["complete"] for item in domains.values())
    expected_qualified = all(item["qualified"] for item in domains.values())
    if all_complete != expected_complete:
        raise QualificationContractError("all_complete disagrees with domain evidence")
    if all_qualified != expected_qualified:
        raise QualificationContractError("all_qualified disagrees with domain evidence")
    if matrix.get("publication_ready") is not False:
        raise QualificationContractError("publication_ready must remain false")
    if matrix.get("mutation_ready") is not False:
        raise QualificationContractError("mutation_ready must remain false")
    digest = matrix.get("digest")
    if not isinstance(digest, str) or len(digest) != 64:
        raise QualificationContractError("digest must be a 64-character hexadecimal string")
    try:
        int(digest, 16)
    except ValueError as error:
        raise QualificationContractError("digest must be hexadecimal") from error
    identity = {
        "version": version,
        **domains,
        "all_complete": all_complete,
        "all_qualified": all_qualified,
        "publication_ready": False,
        "mutation_ready": False,
    }
    status = "qualified" if all_qualified else "complete_unqualified" if all_complete else "incomplete"
    unavailable = [
        _DOMAIN_GATES[name]
        for name, item in domains.items()
        if not item["qualified"]
    ]
    unavailable.extend(["propagated_error_certified", "scene_dependency_qualified", "transactional_apply"])
    canonical_evidence = {**identity, "digest": digest}
    return {
        "version": QUALIFICATION_EVIDENCE_VERSION,
        "status": status,
        "evidence": canonical_evidence,
        "digest": digest,
        "canonical_identity_digest": _digest(identity),
        "diagnostic_only": True,
        "publication_available": False,
        "mutation_available": False,
        "unavailable_gates": sorted(set(unavailable)),
    }


def qualification_evidence_schemas() -> dict[str, Any]:
    """Return MCP-compatible schemas for the qualification evidence contract."""
    domain = {
        "type": "object",
        "properties": {
            "domain": {"enum": list(_DOMAINS)},
            "complete": {"type": "boolean"},
            "qualified": {"type": "boolean"},
            "checks": {"type": "integer", "minimum": 0},
            "failures": {
                "type": "array", "items": {"type": "string", "minLength": 1},
            },
        },
        "required": ["domain", "complete", "qualified", "checks", "failures"],
        "additionalProperties": False,
    }
    matrix = {
        "type": "object",
        "properties": {
            "version": {"const": QUALIFICATION_EVIDENCE_VERSION},
            **{name: domain for name in _DOMAINS},
            "all_complete": {"type": "boolean"},
            "all_qualified": {"type": "boolean"},
            "publication_ready": {"const": False},
            "mutation_ready": {"const": False},
            "digest": {"type": "string", "pattern": "^[0-9a-f]{64}$"},
        },
        "required": [
            "version", *_DOMAINS, "all_complete", "all_qualified",
            "publication_ready", "mutation_ready", "digest",
        ],
        "additionalProperties": False,
    }
    output = {
        "type": "object",
        "properties": {
            "version": {"const": QUALIFICATION_EVIDENCE_VERSION},
            "status": {"enum": ["qualified", "complete_unqualified", "incomplete"]},
            "evidence": matrix,
            "digest": {"type": "string", "pattern": "^[0-9a-f]{64}$"},
            "canonical_identity_digest": {"type": "string", "pattern": "^[0-9a-f]{64}$"},
            "diagnostic_only": {"const": True},
            "publication_available": {"const": False},
            "mutation_available": {"const": False},
            "unavailable_gates": {
                "type": "array", "items": {"type": "string", "minLength": 1},
                "minItems": 1,
            },
        },
        "required": [
            "version", "status", "evidence", "digest", "canonical_identity_digest",
            "diagnostic_only", "publication_available", "mutation_available",
            "unavailable_gates",
        ],
        "additionalProperties": False,
    }
    return {"input": matrix, "output": output}


__all__ = [
    "QUALIFICATION_EVIDENCE_VERSION",
    "QualificationContractError",
    "general_boolean_qualification_evidence_contract",
    "qualification_evidence_schemas",
]
