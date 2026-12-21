# Portable project packs

EZEE native projects keep external texture references relative to the `.ezee`
file. Imported glTF base-color images use `ezee-managed://<blake3>.png` content
keys and are already inside the native document. The dependency-free Python SDK
can bundle the project and every referenced external PNG/JPEG into a single
`.ezee-pack` ZIP for handoff to another human or agent; managed payloads do not
create duplicate ZIP members.

Pack a complete project:

```powershell
$env:PYTHONPATH = "python"
python -m ezee.project pack artifacts/model.ezee artifacts/model.ezee-pack
```

The pack contains `manifest.json`, the original project file, and the exact
relative external texture paths. The manifest records the project ID, native schema,
file sizes, SHA-256 checksums, and any intentionally missing references. A
missing texture fails the command by default; use `--allow-missing` when an
incomplete handoff is deliberate.

Extract and verify a pack into a new directory:

```powershell
python -m ezee.project unpack artifacts/model.ezee-pack artifacts/model-handoff
```

Extraction rejects unsupported formats, absolute or traversal paths, missing
members, checksum mismatches, and accidental overwrites. Managed images survive
extraction without the source glTF or image files. The extracted project opens
through the normal UI,
CLI, Python SDK, or MCP adapter. `python/ezee/project.py` is standard-library
only and is included in the portable Windows package.

