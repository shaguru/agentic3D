"""Metadata-only scope for bounded exact Boolean proof fixtures.

The Rust kernel still has open general CSG proof obligations.  This contract
lets agents distinguish exact evidence for bounded integer/rational fixtures
from those general gates without treating a fixture proof as publication or
mutation authorization.
"""
from __future__ import annotations

import hashlib
import json
from typing import Any, Mapping


PROOF_SCOPE_VERSION = 1
PROOF_SCOPE = "bounded_integer_fixture"
_DOMAINS = ("predicate", "construction_root", "volume", "output")
_GENERAL_GATES = (
    "robust_predicate_enclosure",
    "exact_construction_root_enclosure",
    "represented_output_proof",
    "scene_dependency_qualified",
    "transactional_apply",
)


class ProofScopeContractError(ValueError):
    """Deterministic malformed or unavailable proof-scope input."""


def _bool(value: Any, label: str) -> bool:
    if not isinstance(value, bool):
        raise ProofScopeContractError(f"{label} must be boolean")
    return value


def _non_negative_int(value: Any, label: str) -> int:
    if isinstance(value, bool) or not isinstance(value, int) or value < 0:
        raise ProofScopeContractError(f"{label} must be a non-negative integer")
    return value


def _sorted_strings(value: Any, label: str) -> list[str]:
    if not isinstance(value, list) or any(
        not isinstance(item, str) or not item.strip() for item in value
    ):
        raise ProofScopeContractError(f"{label} must be an array of non-empty strings")
    canonical = sorted(set(item.strip() for item in value))
    if canonical != value:
        raise ProofScopeContractError(f"{label} must be sorted and duplicate-free")
    return canonical


def _domain(value: Any, expected: str) -> dict[str, Any]:
    if not isinstance(value, Mapping):
        raise ProofScopeContractError(f"{expected} proof must be an object")
    allowed = {"domain", "proven", "checks", "notes"}
    unknown = sorted(set(value) - allowed)
    if unknown:
        raise ProofScopeContractError(
            f"{expected} proof has unknown fields: {', '.join(unknown)}"
        )
    if value.get("domain") != expected:
        raise ProofScopeContractError(f"{expected} proof domain is not canonical")
    proven = _bool(value.get("proven"), f"{expected}.proven")
    checks = _non_negative_int(value.get("checks"), f"{expected}.checks")
    notes = _sorted_strings(value.get("notes"), f"{expected}.notes")
    if proven and checks == 0:
        raise ProofScopeContractError(f"{expected} proven state requires checks")
    return {"domain": expected, "proven": proven, "checks": checks, "notes": notes}


def _digest(identity: Mapping[str, Any]) -> str:
    encoded = json.dumps(identity, sort_keys=True, separators=(",", ":")).encode("utf-8")
    return hashlib.blake2b(encoded, digest_size=32).hexdigest()


def general_boolean_proof_scope_contract(scope: Mapping[str, Any]) -> dict[str, Any]:
    """Canonicalize bounded proof evidence while keeping general gates closed."""
    if not isinstance(scope, Mapping):
        raise ProofScopeContractError("proof scope must be an object")
    allowed = {
        "version",
        "scope",
        "domains",
        "open_general_gates",
        "digest",
        "certified",
        "publication_ready",
        "mutation_ready",
    }
    unknown = sorted(set(scope) - allowed)
    if unknown:
        raise ProofScopeContractError(
            f"proof scope has unknown fields: {', '.join(unknown)}"
        )
    if scope.get("version") != PROOF_SCOPE_VERSION:
        raise ProofScopeContractError(
            f"unsupported proof scope version {scope.get('version')}"
        )
    if scope.get("scope") != PROOF_SCOPE:
        raise ProofScopeContractError(f"scope must be {PROOF_SCOPE}")
    raw_domains = scope.get("domains")
    if not isinstance(raw_domains, Mapping):
        raise ProofScopeContractError("domains must be an object")
    unknown_domains = sorted(set(raw_domains) - set(_DOMAINS))
    if unknown_domains:
        raise ProofScopeContractError(
            f"domains has unknown fields: {', '.join(unknown_domains)}"
        )
    domains = {
        name: _domain(raw_domains.get(name), name)
        for name in _DOMAINS
    }
    open_general_gates = _sorted_strings(
        scope.get("open_general_gates"), "open_general_gates"
    )
    missing_required = sorted(set(_GENERAL_GATES) - set(open_general_gates))
    if missing_required:
        raise ProofScopeContractError(
            "open_general_gates must retain: " + ", ".join(missing_required)
        )
    for field in ("certified", "publication_ready", "mutation_ready"):
        if scope.get(field) is not False:
            raise ProofScopeContractError(f"{field} must remain false")
    digest = scope.get("digest")
    if not isinstance(digest, str) or len(digest) != 64:
        raise ProofScopeContractError("digest must be a 64-character hexadecimal string")
    try:
        int(digest, 16)
    except ValueError as error:
        raise ProofScopeContractError("digest must be hexadecimal") from error

    bounded_complete = all(item["proven"] for item in domains.values())
    identity = {
        "version": PROOF_SCOPE_VERSION,
        "scope": PROOF_SCOPE,
        "domains": domains,
        "open_general_gates": open_general_gates,
        "certified": False,
        "publication_ready": False,
        "mutation_ready": False,
    }
    unavailable = sorted(set(open_general_gates) | {"bounded_fixture_only"})
    canonical = {**identity, "digest": digest}
    return {
        "version": PROOF_SCOPE_VERSION,
        "scope": PROOF_SCOPE,
        "status": "bounded_complete" if bounded_complete else "bounded_incomplete",
        "domains": domains,
        "digest": digest,
        "canonical_identity_digest": _digest(identity),
        "bounded_proof_complete": bounded_complete,
        "certified": False,
        "diagnostic_only": True,
        "publication_available": False,
        "mutation_available": False,
        "open_general_gates": open_general_gates,
        "unavailable_gates": unavailable,
        "evidence": canonical,
    }


def proof_scope_schemas() -> dict[str, Any]:
    """Return MCP-compatible schemas for bounded proof scope metadata."""
    domain = {
        "type": "object",
        "properties": {
            "domain": {"enum": list(_DOMAINS)},
            "proven": {"type": "boolean"},
            "checks": {"type": "integer", "minimum": 0},
            "notes": {"type": "array", "items": {"type": "string", "minLength": 1}},
        },
        "required": ["domain", "proven", "checks", "notes"],
        "additionalProperties": False,
    }
    input_schema = {
        "type": "object",
        "properties": {
            "version": {"const": PROOF_SCOPE_VERSION},
            "scope": {"const": PROOF_SCOPE},
            "domains": {
                "type": "object",
                "properties": {name: domain for name in _DOMAINS},
                "required": list(_DOMAINS),
                "additionalProperties": False,
            },
            "open_general_gates": {
                "type": "array", "items": {"type": "string", "minLength": 1},
                "minItems": len(_GENERAL_GATES),
            },
            "digest": {"type": "string", "pattern": "^[0-9a-f]{64}$"},
            "certified": {"const": False},
            "publication_ready": {"const": False},
            "mutation_ready": {"const": False},
        },
        "required": [
            "version", "scope", "domains", "open_general_gates", "digest",
            "certified", "publication_ready", "mutation_ready",
        ],
        "additionalProperties": False,
    }
    output_schema = {
        "type": "object",
        "properties": {
            "version": {"const": PROOF_SCOPE_VERSION},
            "scope": {"const": PROOF_SCOPE},
            "status": {"enum": ["bounded_complete", "bounded_incomplete"]},
            "domains": input_schema["properties"]["domains"],
            "digest": {"type": "string", "pattern": "^[0-9a-f]{64}$"},
            "canonical_identity_digest": {
                "type": "string", "pattern": "^[0-9a-f]{64}$"
            },
            "bounded_proof_complete": {"type": "boolean"},
            "certified": {"const": False},
            "diagnostic_only": {"const": True},
            "publication_available": {"const": False},
            "mutation_available": {"const": False},
            "open_general_gates": input_schema["properties"]["open_general_gates"],
            "unavailable_gates": {
                "type": "array", "items": {"type": "string", "minLength": 1},
                "minItems": 1,
            },
            "evidence": input_schema,
        },
        "required": [
            "version", "scope", "status", "domains", "digest",
            "canonical_identity_digest", "bounded_proof_complete", "certified",
            "diagnostic_only", "publication_available", "mutation_available",
            "open_general_gates", "unavailable_gates", "evidence",
        ],
        "additionalProperties": False,
    }
    return {"input": input_schema, "output": output_schema}


__all__ = [
    "PROOF_SCOPE_VERSION",
    "PROOF_SCOPE",
    "ProofScopeContractError",
    "general_boolean_proof_scope_contract",
    "proof_scope_schemas",
]
