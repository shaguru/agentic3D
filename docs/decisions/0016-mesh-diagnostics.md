# 0016: Read-only diagnostics for source, evaluated, and raw meshes

Status: accepted, 2026-10-27.

Expose diagnostics as a read query rather than an undoable edit command.
Collect stable finding codes, severity, affected component IDs, and a suggested
next action. Return both planar editable and renderable validity using the
existing authoritative validators, so warnings do not silently redefine the
kernel's acceptance rules. Do not weaken import/project validation.

Allow exactly one object ID or raw mesh payload. Object queries support Source,
Viewport, and Render; evaluated targets are frame-aware. Raw input permits
preflight of rejected meshes without contaminating the live scene. Derived
evaluated IDs are never presented as editable source references.

Native inspection, CLI, Python, JSON-RPC, and MCP use the same Rust report.
Publish request/result schemas from Rust, with cross-field source constraints.
Cache native reports by project/revision/object/target/frame outside scene
content. Selecting a source finding is an explicit normal selection command;
the diagnostic read itself never creates history or changes selection.

Retain schema 12 and 52 edit commands. Version the report independently as 1.
Document omitted global intersection detection, invalid-input inventory counts,
and existing validator costs. No automatic repair, silent triangulation, or
position-based vertex merge is included.
