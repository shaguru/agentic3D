"""Portable native-project packing for local agents and human handoff.

The native scene keeps external texture references project-relative and imported
managed PNGs embedded in the document. This module bundles
the saved ``.ezee`` file and every referenced texture into a deterministic ZIP
container without changing the native scene schema. It intentionally uses only
the Python standard library so it is available in the portable Windows build.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import shutil
from pathlib import Path, PurePosixPath
import sys
import tempfile
from typing import Any
import zipfile


PACK_FORMAT = "ezee-project-pack"
PACK_VERSION = 1
MANIFEST_NAME = "manifest.json"
MAX_UNPACK_FILE_BYTES = 256 * 1024 * 1024
MAX_UNPACK_TOTAL_BYTES = 512 * 1024 * 1024


class PackError(ValueError):
    """A project pack is invalid, incomplete, or would overwrite a file."""


def _safe_member(path: str) -> str:
    """Return a canonical relative ZIP member path or reject it."""
    if not isinstance(path, str) or not path or "\\" in path or "\x00" in path:
        raise PackError(f"invalid pack path: {path!r}")
    candidate = PurePosixPath(path)
    if candidate.is_absolute() or any(part in {"", ".", ".."} for part in candidate.parts):
        raise PackError(f"pack path must be relative and normalized: {path!r}")
    return candidate.as_posix()


def _sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def _texture_paths(document: dict[str, Any]) -> list[str]:
    contents = document.get("contents")
    materials = contents.get("materials", {}) if isinstance(contents, dict) else {}
    if not isinstance(materials, dict):
        raise PackError("project contents.materials must be an object")
    managed_images = contents.get("managed_images", {}) if isinstance(contents, dict) else {}
    if not isinstance(managed_images, dict):
        raise PackError("project contents.managed_images must be an object")
    paths: set[str] = set()
    for name, material in materials.items():
        if not isinstance(material, dict):
            raise PackError(f"material {name!r} is not an object")
        for slot in ("base_color_texture", "normal_texture", "height_texture"):
            texture = material.get(slot)
            if texture is None:
                continue
            if not isinstance(texture, dict) or not isinstance(texture.get("path"), str):
                raise PackError(f"material {name!r} has an invalid {slot}")
            raw_path = texture["path"]
            if raw_path.startswith("ezee-managed://"):
                if raw_path not in managed_images:
                    raise PackError(f"material {name!r} references a missing managed PNG")
                continue
            path = _safe_member(raw_path)
            paths.add(path)
    return sorted(paths)


def pack_project(
    project: str | Path,
    output: str | Path,
    *,
    overwrite: bool = False,
    allow_missing: bool = False,
) -> dict[str, Any]:
    """Pack a saved project and its referenced textures.

    The output is refused when it exists unless ``overwrite`` is explicit.
    Missing textures fail the pack by default; ``allow_missing`` records them
    in the manifest for intentional incomplete handoffs.
    """
    project_path = Path(project).resolve()
    output_path = Path(output).resolve()
    if not project_path.is_file():
        raise PackError(f"project does not exist: {project_path}")
    if project_path.suffix.lower() != ".ezee":
        raise PackError("project must have an .ezee extension")
    if output_path.exists() and not overwrite:
        raise PackError(f"pack already exists; pass overwrite=True: {output_path}")
    try:
        document = json.loads(project_path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as error:
        raise PackError(f"cannot read project: {error}") from error
    if not isinstance(document, dict) or not isinstance(document.get("project_id"), str):
        raise PackError("project is missing a valid project_id")
    root = project_path.parent
    files: list[dict[str, Any]] = []
    missing: list[str] = []
    project_member = _safe_member(project_path.name)
    source_files = [(project_member, project_path)]
    for relative in _texture_paths(document):
        source = (root / Path(*PurePosixPath(relative).parts)).resolve()
        if not source.is_file() or not source.is_relative_to(root):
            missing.append(relative)
            continue
        source_files.append((relative, source))
    if missing and not allow_missing:
        raise PackError("missing referenced assets: " + ", ".join(missing))
    for member, source in source_files:
        files.append({
            "path": member,
            "size": source.stat().st_size,
            "sha256": _sha256(source),
        })
    manifest = {
        "format": PACK_FORMAT,
        "version": PACK_VERSION,
        "project": project_member,
        "project_id": document["project_id"],
        "schema_version": document.get("schema_version"),
        "files": files,
        "missing": missing,
    }
    output_path.parent.mkdir(parents=True, exist_ok=True)
    try:
        with zipfile.ZipFile(output_path, "w", compression=zipfile.ZIP_DEFLATED) as archive:
            archive.writestr(MANIFEST_NAME, json.dumps(manifest, indent=2, sort_keys=True) + "\n")
            for item in files:
                archive.write(dict(source_files)[item["path"]], item["path"])
    except (OSError, zipfile.BadZipFile) as error:
        output_path.unlink(missing_ok=True)
        raise PackError(f"cannot write project pack: {error}") from error
    return {"path": str(output_path), **manifest}


def unpack_project(
    pack: str | Path,
    output_directory: str | Path,
    *,
    overwrite: bool = False,
) -> dict[str, Any]:
    """Verify and extract a project pack into a new directory."""
    pack_path = Path(pack).resolve()
    destination = Path(output_directory).resolve()
    if not pack_path.is_file():
        raise PackError(f"pack does not exist: {pack_path}")
    if destination.exists() and not destination.is_dir():
        raise PackError(f"output path is not a directory: {destination}")
    if destination.exists() and any(destination.iterdir()) and not overwrite:
        raise PackError(f"output directory is not empty; pass overwrite=True: {destination}")
    destination.mkdir(parents=True, exist_ok=True)
    try:
        with zipfile.ZipFile(pack_path) as archive:
            try:
                manifest_info = archive.getinfo(MANIFEST_NAME)
                if manifest_info.file_size > MAX_UNPACK_FILE_BYTES:
                    raise PackError("pack manifest exceeds the per-file size limit")
                manifest = json.loads(archive.read(MANIFEST_NAME))
            except (KeyError, json.JSONDecodeError) as error:
                raise PackError(f"pack has no valid manifest: {error}") from error
            if not isinstance(manifest, dict):
                raise PackError("pack manifest must be a JSON object")
            if (manifest.get("format") != PACK_FORMAT
                    or manifest.get("version") != PACK_VERSION):
                raise PackError("unsupported project-pack format or version")
            manifest_project_id = manifest.get("project_id")
            if not isinstance(manifest_project_id, str) or not manifest_project_id:
                raise PackError("pack manifest has no valid project_id")
            project_member = _safe_member(manifest.get("project", ""))
            entries = manifest.get("files")
            if not isinstance(entries, list) or not entries:
                raise PackError("pack manifest has no files")
            names = {info.filename for info in archive.infolist()}
            if len(names) != len(archive.infolist()):
                raise PackError("pack contains duplicate ZIP members")
            manifest_paths: set[str] = set()
            with tempfile.TemporaryDirectory(prefix="ezee-pack-", dir=destination.parent) as staging_name:
                staging = Path(staging_name)
                extracted: list[dict[str, Any]] = []
                project_data: bytes | None = None
                total_size = 0
                for entry in entries:
                    if not isinstance(entry, dict):
                        raise PackError("pack manifest contains an invalid file entry")
                    member = _safe_member(entry.get("path", ""))
                    if member in manifest_paths:
                        raise PackError(f"pack manifest repeats {member}")
                    manifest_paths.add(member)
                    if member == MANIFEST_NAME or member not in names:
                        raise PackError(f"pack is missing {member}")
                    size = entry.get("size")
                    checksum = entry.get("sha256")
                    if not isinstance(size, int) or size < 0 or not isinstance(checksum, str):
                        raise PackError(f"pack has invalid metadata for {member}")
                    if size > MAX_UNPACK_FILE_BYTES:
                        raise PackError(f"pack member exceeds the per-file size limit: {member}")
                    total_size += size
                    if total_size > MAX_UNPACK_TOTAL_BYTES:
                        raise PackError("pack exceeds the total uncompressed size limit")
                    target = staging / Path(*PurePosixPath(member).parts)
                    target.parent.mkdir(parents=True, exist_ok=True)
                    digest = hashlib.sha256()
                    written = 0
                    project_bytes = bytearray() if member == project_member else None
                    try:
                        with archive.open(member, "r") as source, target.open("wb") as output:
                            for chunk in iter(lambda: source.read(1024 * 1024), b""):
                                written += len(chunk)
                                if written > size or written > MAX_UNPACK_FILE_BYTES:
                                    raise PackError(f"pack member exceeds its declared size: {member}")
                                digest.update(chunk)
                                output.write(chunk)
                                if project_bytes is not None:
                                    project_bytes.extend(chunk)
                    except KeyError as error:
                        raise PackError(f"pack is missing {member}") from error
                    if written != size or digest.hexdigest() != checksum:
                        raise PackError(f"checksum mismatch for {member}")
                    if project_bytes is not None:
                        project_data = bytes(project_bytes)
                    extracted.append({"path": member, "size": written, "sha256": checksum})
                if project_member not in {item["path"] for item in extracted}:
                    raise PackError("manifest project is not included in files")
                if project_data is None:
                    raise PackError("manifest project could not be read")
                try:
                    project_document = json.loads(project_data)
                except json.JSONDecodeError as error:
                    raise PackError(f"packed project is not valid JSON: {error}") from error
                if not isinstance(project_document, dict):
                    raise PackError("packed project is not a JSON object")
                if project_document.get("project_id") != manifest_project_id:
                    raise PackError("packed project_id does not match the manifest")
                if project_document.get("schema_version") != manifest.get("schema_version"):
                    raise PackError("packed schema_version does not match the manifest")

                # Stage all files before touching the destination. This keeps a bad
                # archive from leaving a partially extracted handoff behind.
                for item in extracted:
                    member = item["path"]
                    source = staging / Path(*PurePosixPath(member).parts)
                    target = destination / Path(*PurePosixPath(member).parts)
                    if target.exists() and not overwrite:
                        raise PackError(f"output file exists; pass overwrite=True: {target}")
                    target.parent.mkdir(parents=True, exist_ok=True)
                    shutil.copyfile(source, target)
            return {
                "path": str(destination),
                "project": str(destination / Path(*PurePosixPath(project_member).parts)),
                "project_id": manifest_project_id,
                "schema_version": manifest.get("schema_version"),
                "files": extracted,
                "missing": manifest.get("missing", []),
            }
    except zipfile.BadZipFile as error:
        raise PackError(f"invalid project pack: {error}") from error


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    subparsers = parser.add_subparsers(dest="action", required=True)
    pack_parser = subparsers.add_parser("pack")
    pack_parser.add_argument("project")
    pack_parser.add_argument("output")
    pack_parser.add_argument("--overwrite", action="store_true")
    pack_parser.add_argument("--allow-missing", action="store_true")
    unpack_parser = subparsers.add_parser("unpack")
    unpack_parser.add_argument("pack")
    unpack_parser.add_argument("output_directory")
    unpack_parser.add_argument("--overwrite", action="store_true")
    args = parser.parse_args(argv)
    try:
        result = pack_project(args.project, args.output, overwrite=args.overwrite,
                              allow_missing=args.allow_missing) if args.action == "pack" else \
            unpack_project(args.pack, args.output_directory, overwrite=args.overwrite)
    except (OSError, PackError) as error:
        print(json.dumps({"code": "pack_error", "message": str(error)}), file=sys.stderr)
        return 1
    print(json.dumps(result, indent=2, sort_keys=True))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

