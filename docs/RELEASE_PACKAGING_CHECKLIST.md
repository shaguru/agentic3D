# Windows package checklist

Use this checklist for an EZEE roadmap milestone after the parent integration
lane has serialized the generated API and release build. The package script
refuses to overwrite an existing package, so use a new `PackageName` for each
run.

## Preflight

- [ ] Run `cargo fmt --all`.
- [ ] Run the focused core and native tests for the milestone.
- [ ] Run the generated-surface check and the Python registry/MCP tests after
      rebuilding the CLI.
- [ ] Run a serialized `cargo check --workspace --locked` and the release build
      using the same source revision. Keep Cargo target/cache writes out of
      parallel agent lanes.
- [ ] Confirm `target/release/ezee.exe` and `target/release/ezee-app.exe` are
      present and are the binaries intended for the archive.

## Build and package

```powershell
$target = "E:\Codex\EZEE_3D_target_release"
$env:CARGO_TARGET_DIR = $target
cargo build --workspace --release --locked

./tools/package_windows.ps1 `
  -BinaryDirectory "$target/release" `
  -PackageName "ezee-3d-roadmap-YYYYMMDD-feature-final"
```

The script copies the binaries, top-level release docs, `docs/`, `examples/`,
`python/`, assets, selected tools, and available sample projects into a
self-contained folder, then writes launchers and `BUILD_INFO.json`. It skips
Python bytecode and temporary backup files.

## Fresh extraction

- [ ] Generate the adjacent `.sha256` file from the final ZIP.
- [ ] Extract into a new, never-used verification directory.
- [ ] Run `tools/verify_windows_package.py` with the milestone's sample,
      launcher, feature document, and native smoke flag.
- [ ] Confirm the verification report records the packaged schema, registry
      counts, binary hashes, sample assets, Python workflow, and native smoke
      capture.
- [ ] Record the archive path, SHA-256, and verification report in `ROADMAP.md`,
      `docs/PROGRESS.md`, and `CHANGELOG.md` only after those checks pass.

The current workspace has no packaging blocker in `tools/package_windows.ps1`
or `tools/verify_windows_package.py`. The next archive should wait for the
serialized generated-surface rebuild and full integration results; packaging
parallel to those writes risks stale registry metadata or a mixed CLI/native
binary pair.
