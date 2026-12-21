# Compact agent scene snapshots

Date: 2026-10-28

## Decision

Add read-only `scene.summary` and `scene.snapshot` methods to the existing
local JSON-RPC service. Preserve `scene.inspect`, object inspection, and full
mesh evaluation for clients that need complete editing data. Expose the new
methods through CLI, synchronous/asynchronous Python, MCP, and the native
editor bridge using Rust-generated input and output schemas.

`scene.summary` returns object/material/selection counts, compact per-object
metadata, sampled geometry statistics, and exact world bounds. `scene.snapshot`
adds polygon-edge wireframes with object-local component IDs and world-space
positions. Both accept source/viewport/render targets, a frame, explicit object
IDs, active-object selection filtering, and hidden-object filtering.

Object metadata is limited to 64 rows by default and 1024 at most. Wireframes
default to 4096 vertices and 8192 edges across the entire response, with hard
caps of 32768 and 65536. Stable ID ordering determines which rows fit. Zero
geometry budgets are valid. Every emitted edge has both endpoints in the same
object's returned vertex list.

Bounds and geometry totals describe all matching objects, including those
omitted by payload limits. Explicit returned/omitted counts and truncation
flags disclose the partial result. Budgets bound output size; computing exact
totals and bounds still requires evaluating every matching object. Geometry
is reduced per object, rather than retaining every complete evaluated mesh.

Source snapshots use editable source IDs. Evaluated snapshots identify their
IDs as evaluated and require source rediscovery before component editing.
Snapshots expose all polygon edges, including hidden edges; they do not
perform occlusion removal or promise a surface-render preview.

Native reads use committed scene data and remain available during drafts and
document dialogs. Editor metadata reports the pending state. Reads never
commit a preview, move the playhead, change selection, increment revision, or
append history. Existing write guards remain authoritative.

## Alternatives

Extending `scene.inspect` would make existing output contracts depend on new
optional geometry and caps. New methods keep that contract stable and let an
agent request compact data explicitly. Returning only a PNG would conceal
component references and require a render for basic geometric inspection.
Returning entire evaluated meshes would defeat prompt and transport budgets.

## Verification

Core regressions cover deterministic ordering, animation/evaluation branches,
exact bounds despite truncation, a budget sweep, strict schemas, and
save/reopen/history preservation. CLI tests compare subprocess output with
core results while checking that the project bytes do not change. Python/MCP
tests validate actual payloads against Rust schemas and exercise both client
modes. Native bridge regressions read through draft/dialog guards, and a
native smoke fixture records unchanged revision/history. The portable build
ships a saved review scene, JSON, shaded PNG, and an isometric SVG; fresh ZIP
verification compares the shipped SDK snapshot with both CLI queries.
