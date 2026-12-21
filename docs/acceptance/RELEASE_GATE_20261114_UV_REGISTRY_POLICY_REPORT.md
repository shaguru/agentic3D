# UV, registry, and policy slice — 2026-11-14

This report records the next verified source slice after the alpha-readiness
candidate. It does not replace or modify the existing portable package.

## Delivered

- `Mesh.uv0_seams` is persisted as canonical `EdgeRef` values. UV0 edits
  rebuild the table, topology and attach paths prune retired references, and
  schema-22 files without the field reconstruct it on open. UV island
  connectivity consults the persisted table.
- CLI `--help` reports command and native-action counts from the shared Rust
  registries. Rust integration tests compare help, combined registry, named
  command, and named action surfaces.
- Generated Python command/action facades and command, registry, and MCP
  references are synchronized from the current CLI registry.
- Component-transform controls expose semantic names and visible keyboard
  focus outlines for axes, numeric channels, custom pivot, Apply, and Reset.
- Decisions 0048–0051 establish the candidate platform floor, color contract,
  topology refusal boundary, and local diagnostic/redaction policy.

## Verification

All commands used the existing serialized Cargo target directory
`I:\EZEE_3D_builds\target-next` and created no package or extraction.

- `cargo fmt --all -- --check`
- `cargo test -p ezee-core --lib uv -- --nocapture`: **9 passed**
- `cargo test -p ezee-core --test uv -- --nocapture`: **26 passed**
- `cargo test -p ezee --test registry_contract -- --nocapture`: **3 passed**
- `cargo test -p ezee-app --bin ezee-app operation_panel -- --nocapture`:
  **55 passed**
- `python tools/generate_commands.py --binary ... --check`: passed
- Python registry/UV subset with plugin autoload disabled: **19 passed**

The remaining acceptance boundaries are real Windows OS input, screen-reader
speech, expert Max/Maya/Blender review, presented-FPS and interactive-startup
evidence, supported-platform policy execution, additional named UV sets, and
public-alpha publication.
