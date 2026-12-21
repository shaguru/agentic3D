"""Audit the modifier category ownership table against a public EZEE registry.

The audit intentionally consumes data rather than building or importing the
Rust workspace. Give it a built CLI (``--cli``) or a previously captured JSON
document (``--registry``). The ownership table is the JSON manifest embedded in
``docs/MODIFIER_CATEGORIES.md`` between its marker comments.
"""
from __future__ import annotations

import argparse
import copy
import json
import re
import subprocess
import sys
from pathlib import Path
from typing import Any


ROOT = Path(__file__).resolve().parents[1]
DOCS = ROOT / "docs" / "MODIFIER_CATEGORIES.md"
START = "<!-- modifier-category-manifest:start -->"
END = "<!-- modifier-category-manifest:end -->"


class AuditFailure(ValueError):
    """A registry or ownership table violates the category contract."""


def load_manifest(path: Path = DOCS) -> tuple[dict[str, Any], str]:
    try:
        text = path.read_text(encoding="utf-8-sig")
    except (OSError, UnicodeError) as error:
        raise AuditFailure(f"cannot read manifest {path}: {error}") from error
    if text.count(START) != 1 or text.count(END) != 1 or text.find(END) < text.find(START):
        raise AuditFailure(f"manifest must have one ordered pair of markers in {path}")
    try:
        body = text.split(START, 1)[1].split(END, 1)[0]
    except IndexError as error:
        raise AuditFailure(f"manifest markers not found in {path}") from error
    left = body.find("```")
    right = body.rfind("```")
    if left < 0 or right <= left:
        raise AuditFailure(f"manifest JSON fence not found in {path}")
    payload = body[left + 3 : right].lstrip()
    if payload.startswith("json"):
        payload = payload[4:].lstrip()
    try:
        manifest = json.loads(payload)
    except json.JSONDecodeError as error:
        raise AuditFailure(f"invalid manifest JSON in {path}: {error}") from error
    if not isinstance(manifest, dict):
        raise AuditFailure("manifest root must be an object")
    return manifest, text


def load_registry(*, cli: Path | None, registry: Path | None) -> dict[str, Any]:
    if bool(cli) == bool(registry):
        raise AuditFailure("provide exactly one of --cli or --registry")
    if registry:
        try:
            data = json.loads(registry.read_text(encoding="utf-8-sig"))
        except (OSError, UnicodeError, json.JSONDecodeError) as error:
            raise AuditFailure(f"cannot read registry JSON {registry}: {error}") from error
    else:
        assert cli is not None
        try:
            completed = subprocess.run(
                [str(cli), "registry", "--json"],
                cwd=ROOT,
                capture_output=True,
                text=True,
                encoding="utf-8",
                check=True,
            )
            data = json.loads(completed.stdout)
        except (OSError, subprocess.CalledProcessError, json.JSONDecodeError) as error:
            raise AuditFailure(f"cannot obtain registry from {cli}: {error}") from error
    if not isinstance(data, dict):
        raise AuditFailure("registry root must be an object")
    return data


def _list_of_objects(value: Any, field: str) -> list[dict[str, Any]]:
    if not isinstance(value, list) or not all(isinstance(item, dict) for item in value):
        raise AuditFailure(f"manifest field {field!r} must be an array of objects")
    return value


def _duplicates(values: list[str]) -> list[str]:
    seen: set[str] = set()
    duplicates: set[str] = set()
    for value in values:
        if value in seen:
            duplicates.add(value)
        seen.add(value)
    return sorted(duplicates)


def _registry_entries(registry: dict[str, Any]) -> list[dict[str, Any]]:
    entries = registry.get("entries")
    if entries is None:
        entries = registry.get("commands")
    if not isinstance(entries, list) or not all(isinstance(item, dict) for item in entries):
        raise AuditFailure("registry must contain an entries or commands array of objects")
    return entries


def _metadata(entry: dict[str, Any]) -> dict[str, Any] | None:
    for key in ("modifier_metadata", "modifierMetadata"):
        value = entry.get(key)
        if value is not None:
            return value if isinstance(value, dict) else {}
    return None


def _docs_target_exists(reference: Any) -> bool:
    if not isinstance(reference, str) or not reference:
        return False
    file_name, _, fragment = reference.partition("#")
    path = ROOT / file_name
    if not path.is_file():
        return False
    if not fragment:
        return True
    try:
        contents = path.read_text(encoding="utf-8-sig")
    except (OSError, UnicodeError):
        return False
    if f'id="{fragment}"' in contents or f"id='{fragment}'" in contents:
        return True
    # Also accept ordinary Markdown heading anchors. Current stack contracts
    # use explicit anchors, so duplicate-heading suffixes are not required.
    for heading in re.findall(r"^#{1,6}\s+(.+?)\s*#*\s*$", contents, re.MULTILINE):
        slug = re.sub(r"[^\w\- ]", "", heading.lower()).replace(" ", "-")
        if slug == fragment:
            return True
    return False


def audit(
    registry: dict[str, Any],
    manifest: dict[str, Any],
    docs_text: str,
    *,
    require_metadata: bool = False,
) -> dict[str, Any]:
    categories = _list_of_objects(manifest.get("categories"), "categories")
    types = _list_of_objects(manifest.get("types"), "types")
    commands = _list_of_objects(manifest.get("commands"), "commands")
    category_ids = [item.get("id") for item in categories]
    type_ids = [item.get("id") for item in types]
    command_names = [item.get("name") for item in commands]
    errors: list[str] = []
    warnings: list[str] = []
    if type(manifest.get("version")) is not int or manifest["version"] != 1:
        errors.append("manifest version must be the supported integer 1")

    for field, values in (("category IDs", category_ids), ("type IDs", type_ids), ("command names", command_names)):
        bad = sorted({repr(value) for value in values if not isinstance(value, str) or not value})
        if bad:
            errors.append(f"manifest has invalid {field}: {', '.join(bad)}")
        duplicate = _duplicates([value for value in values if isinstance(value, str)])
        if duplicate:
            errors.append(f"manifest has duplicate {field}: {', '.join(duplicate)}")

    category_map = {
        item.get("id"): item for item in categories if isinstance(item.get("id"), str)
    }
    type_map = {
        item.get("id"): item for item in types if isinstance(item.get("id"), str)
    }
    command_map = {
        item.get("name"): item for item in commands if isinstance(item.get("name"), str)
    }

    for item in categories:
        docs_id = item.get("docs_id")
        if not isinstance(docs_id, str) or f'<a id="{docs_id}">' not in docs_text:
            errors.append(f"category {item.get('id')!r} has missing docs_id {docs_id!r}")
        if type(item.get("order")) is not int:
            errors.append(f"category {item.get('id')!r} has non-integer order")
        if not isinstance(item.get("label"), str) or not item["label"].strip():
            errors.append(f"category {item.get('id')!r} has no label")
    for item in types:
        category = item.get("category")
        docs_id = item.get("docs_id")
        if not isinstance(category, str) or category not in category_map:
            errors.append(f"type {item.get('id')!r} has unknown category {category!r}")
        if not isinstance(docs_id, str) or f'<a id="{docs_id}">' not in docs_text:
            errors.append(f"type {item.get('id')!r} has missing docs_id {docs_id!r}")
        if type(item.get("order")) is not int:
            errors.append(f"type {item.get('id')!r} has non-integer order")
        if not isinstance(item.get("label"), str) or not item["label"].strip():
            errors.append(f"type {item.get('id')!r} has no label")
    for item in commands:
        scope = item.get("scope")
        category = item.get("category")
        modifier_type = item.get("modifier_type")
        docs_id = item.get("docs_id")
        if not isinstance(scope, str) or scope not in {"type", "stack"}:
            errors.append(f"command {item.get('name')!r} has invalid scope {scope!r}")
        if category is not None and (not isinstance(category, str) or category not in category_map):
            errors.append(f"command {item.get('name')!r} has unknown category {category!r}")
        if modifier_type is not None:
            type_item = type_map.get(modifier_type) if isinstance(modifier_type, str) else None
            if type_item is None:
                errors.append(f"command {item.get('name')!r} has unknown modifier_type {modifier_type!r}")
            elif category != type_item.get("category"):
                errors.append(f"command {item.get('name')!r} category does not match modifier type")
        if scope == "type" and modifier_type is None:
            errors.append(f"type command {item.get('name')!r} must name modifier_type")
        if scope == "stack" and item.get("name") in ("modifier.set", "modifier.remove", "modifier.move"):
            if category is not None or modifier_type is not None:
                errors.append(f"stack command {item.get('name')!r} must have null category and modifier_type")
        if item.get("name") == "modifier.apply" and category != "output":
            errors.append("modifier.apply must be assigned to the output category")
        if not isinstance(docs_id, str) or f'<a id="{docs_id}">' not in docs_text:
            errors.append(f"command {item.get('name')!r} has missing docs_id {docs_id!r}")
        docs_path = item.get("registry_docs")
        if not _docs_target_exists(docs_path):
            errors.append(f"command {item.get('name')!r} has missing registry_docs target {docs_path!r}")

    for type_id in type_map:
        if not any(item.get("scope") == "type" and item.get("modifier_type") == type_id for item in commands):
            errors.append(f"type {type_id!r} has no creation command")

    registry_entries = _registry_entries(registry)
    modifier_entries = [
        entry for entry in registry_entries
        if isinstance(entry.get("name"), str) and entry["name"].startswith("modifier.")
    ]
    names = [entry["name"] for entry in modifier_entries]
    duplicate_runtime = _duplicates(names)
    if duplicate_runtime:
        errors.append(f"registry contains duplicate modifier commands: {', '.join(duplicate_runtime)}")
    expected = set(command_map)
    actual = set(names)
    missing = sorted(expected - actual)
    unknown = sorted(actual - expected)
    if missing:
        errors.append(f"registry is missing modifier commands: {', '.join(missing)}")
    if unknown:
        errors.append(f"registry contains unknown modifier commands: {', '.join(unknown)}")

    metadata_missing: list[str] = []
    metadata_mismatch: list[str] = []
    for entry in modifier_entries:
        name = entry["name"]
        expected_item = command_map.get(name)
        if expected_item is None:
            continue
        broad_category = manifest.get("registry_category", "modifier")
        if entry.get("category") != broad_category:
            errors.append(
                f"registry broad category mismatch for {name}: "
                f"{entry.get('category')!r} != {broad_category!r}"
            )
        expected_docs = expected_item.get("registry_docs")
        if entry.get("docs") != expected_docs:
            errors.append(f"registry docs mismatch for {name}: {entry.get('docs')!r} != {expected_docs!r}")
        metadata = _metadata(entry)
        if metadata is None:
            metadata_missing.append(name)
        else:
            if type(metadata.get("taxonomy_version")) is not int or metadata.get("taxonomy_version") != manifest.get("version"):
                metadata_mismatch.append(f"{name}.taxonomy_version")
            for key in ("scope", "category", "modifier_type", "docs_id"):
                if key not in metadata or metadata.get(key) != expected_item.get(key):
                    metadata_mismatch.append(f"{name}.{key}")
    if metadata_missing:
        message = "runtime modifier_metadata absent for: " + ", ".join(sorted(metadata_missing))
        (errors if require_metadata else warnings).append(message)
    if metadata_mismatch:
        errors.append("runtime modifier_metadata mismatch: " + ", ".join(sorted(metadata_mismatch)))

    legacy_stack_docs = sorted(
        entry["name"]
        for entry in modifier_entries
        if entry["name"] in {"modifier.set", "modifier.remove", "modifier.move", "modifier.apply"}
        and entry.get("docs") == "docs/MODELING_BEVEL.md"
    )
    if legacy_stack_docs:
        warnings.append(
            "shared stack commands still link to the Bevel guide: "
            + ", ".join(legacy_stack_docs)
        )

    status = "fail" if errors else "pass"
    return {
        "status": status,
        "manifest": {"version": manifest.get("version"), "categories": len(categories), "types": len(types), "commands": len(commands)},
        "registry": {"version": registry.get("version"), "modifier_commands": len(modifier_entries), "source_counts": registry.get("counts")},
        "assignments": [
            {
                "name": item.get("name"),
                "scope": item.get("scope"),
                "category": item.get("category"),
                "modifier_type": item.get("modifier_type"),
                "docs_id": item.get("docs_id"),
            }
            for item in commands
        ],
        "coverage": {"expected": sorted(expected), "actual": sorted(actual), "missing": missing, "unknown": unknown, "duplicates": duplicate_runtime},
        "metadata": {"required": require_metadata, "missing": sorted(metadata_missing), "mismatches": sorted(metadata_mismatch)},
        "warnings": warnings,
        "errors": errors,
    }


def _valid_registry(manifest: dict[str, Any], *, metadata: bool = False) -> dict[str, Any]:
    entries = []
    for item in manifest["commands"]:
        entries.append(
            {
                "name": item["name"],
                "docs": item["registry_docs"],
                "kind": "scene_command",
                "category": manifest.get("registry_category", "modifier"),
            }
        )
        if metadata:
            entries[-1]["modifier_metadata"] = {
                "taxonomy_version": manifest["version"],
                **{key: item[key] for key in ("scope", "category", "modifier_type", "docs_id")},
            }
    return {"version": 1, "entries": entries}


def self_test() -> int:
    manifest, docs_text = load_manifest()
    valid = audit(_valid_registry(manifest), manifest, docs_text)
    if valid["status"] != "pass" or not valid["warnings"]:
        raise AssertionError(f"valid legacy registry did not pass as expected: {valid}")
    strict = audit(_valid_registry(manifest, metadata=True), manifest, docs_text, require_metadata=True)
    if strict["status"] != "pass" or strict["warnings"]:
        raise AssertionError(f"valid strict registry did not pass: {strict}")
    strict_legacy = audit(_valid_registry(manifest), manifest, docs_text, require_metadata=True)
    if strict_legacy["status"] != "fail" or not strict_legacy["metadata"]["missing"]:
        raise AssertionError("strict audit accepted absent runtime metadata")
    cases = []
    duplicate = _valid_registry(manifest)
    duplicate["entries"].append(dict(duplicate["entries"][0]))
    cases.append((duplicate, "duplicate modifier"))
    unknown = _valid_registry(manifest)
    unknown["entries"].append({"name": "modifier.unknown", "docs": "docs/MODELING_BEVEL.md"})
    cases.append((unknown, "unknown modifier"))
    missing = _valid_registry(manifest)
    missing["entries"] = missing["entries"][1:]
    cases.append((missing, "missing modifier"))
    wrong_version = _valid_registry(manifest, metadata=True)
    wrong_version["entries"][0]["modifier_metadata"]["taxonomy_version"] = True
    cases.append((wrong_version, "taxonomy_version"))
    wrong_category = _valid_registry(manifest, metadata=True)
    wrong_category["entries"][0]["modifier_metadata"]["category"] = "deformation"
    cases.append((wrong_category, "modifier_metadata mismatch"))
    missing_null = _valid_registry(manifest, metadata=True)
    shared = next(entry for entry in missing_null["entries"] if entry["name"] == "modifier.move")
    del shared["modifier_metadata"]["category"]
    cases.append((missing_null, "modifier.move.category"))
    malformed = _valid_registry(manifest, metadata=True)
    malformed["entries"][0]["modifier_metadata"] = "geometry"
    cases.append((malformed, "modifier_metadata mismatch"))
    wrong_docs = _valid_registry(manifest, metadata=True)
    wrong_docs["entries"][0]["docs"] += "#missing-anchor"
    cases.append((wrong_docs, "registry docs mismatch"))
    for registry, phrase in cases:
        result = audit(registry, manifest, docs_text)
        if result["status"] != "fail" or not any(phrase in error for error in result["errors"]):
            raise AssertionError(f"self-test case {phrase!r} did not fail: {result}")

    command_only = _valid_registry(manifest, metadata=True)
    command_only["commands"] = command_only.pop("entries")
    if audit(command_only, manifest, docs_text, require_metadata=True)["status"] != "pass":
        raise AssertionError("command-only runtime registry did not pass")
    for field, value, phrase in [
        ("category", ["invalid"], "unknown category"),
        ("modifier_type", {"id": "bevel"}, "unknown modifier_type"),
        ("scope", ["type"], "invalid scope"),
        ("registry_docs", "docs/MODIFIER_CATEGORIES.md#missing-anchor", "missing registry_docs"),
    ]:
        broken_manifest = copy.deepcopy(manifest)
        broken_manifest["commands"][0][field] = value
        result = audit(_valid_registry(manifest), broken_manifest, docs_text)
        if result["status"] != "fail" or not any(phrase in error for error in result["errors"]):
            raise AssertionError(f"invalid manifest {field!r} did not fail: {result}")
    if not _docs_target_exists("docs/MODIFIER_CATEGORIES.md#modifier-command-apply"):
        raise AssertionError("explicit shared stack documentation anchor did not resolve")
    return 3 + len(cases) + 1 + 4 + 1


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    source = parser.add_mutually_exclusive_group()
    source.add_argument("--cli", type=Path, help="EZEE executable to invoke with registry --json")
    source.add_argument("--registry", type=Path, help="captured registry JSON")
    parser.add_argument("--report", type=Path, help="write the JSON report to this path")
    parser.add_argument("--require-metadata", action="store_true", help="fail if runtime modifier_metadata is absent")
    parser.add_argument("--self-test", action="store_true", help="run tool self-tests without a registry source")
    args = parser.parse_args(argv)
    if args.self_test:
        cases = self_test()
        print(json.dumps({"status": "pass", "self_test": True, "cases": cases}, indent=2))
        return 0
    try:
        manifest, docs_text = load_manifest()
        registry = load_registry(cli=args.cli, registry=args.registry)
        report = audit(registry, manifest, docs_text, require_metadata=args.require_metadata)
    except AuditFailure as error:
        report = {"status": "fail", "errors": [str(error)], "warnings": []}
    rendered = json.dumps(report, indent=2, sort_keys=True) + "\n"
    if args.report:
        args.report.write_text(rendered, encoding="utf-8", newline="\n")
    print(rendered, end="")
    return 0 if report["status"] == "pass" else 1


if __name__ == "__main__":
    sys.exit(main())
