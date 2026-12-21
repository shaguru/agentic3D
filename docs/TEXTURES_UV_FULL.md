# Deterministic UV layout and packing

EZEE now includes a small, explicit UV layout primitive in the core mesh API:
`Mesh::pack_uv0_grid(face_ids, padding)`. It is intended for predictable
agent-authored layouts and simple human workflows while a full interactive UV
editor remains on the roadmap. A bounded planar projection for selected mapped
faces is available as a small authoring step; it does not replace a
topology-aware unwrap.

## Named UV sets

The native **UV Layout → Named UV Sets** section lists each additional set with
its mapped-face and seam counts. Enter a name and choose **Copy UV0 to set** to
create or replace an attribute set from the current per-corner UV0 values;
choose **Clear selected** to remove it. The same section now exposes numeric
translation, rotation, scale, and pivot fields plus **Apply named-set
transform**. The transform can target the selected mapped faces or the whole
set and issues the atomic `mesh.named_uv_transform` command. All three
commands (`mesh.named_uv_set`, `mesh.named_uv_transform`, and
`mesh.named_uv_clear`) are exposed to Python, CLI, and MCP. UV0 remains the
interactive preview surface; named-set transforms update the persisted
additional set directly while preserving its seam table and unselected faces.

The operation sorts selected source face IDs, allocates a square row-major
grid, and scales each face's existing UV rectangle to fit its cell. The
rectangle keeps its aspect ratio and each face's corner values remain
independent, so UV seams are never merged. `padding` is the fraction of each
cell reserved on all four sides and must be in `[0, 0.5)`.

An empty `face_ids` list packs every mapped UV0 face. Supplying IDs packs only
those mapped faces and leaves all other faces unchanged. The operation does
not unwrap geometry, infer seams, rotate islands, or move unmapped faces. It
also does not alter topology, material slots, vertex positions, or component
IDs. Stable ID ordering makes the result independent of the input order.

Example Rust use:

```rust
mesh.pack_uv0_grid(&[], 0.04)?;
```

The persisted, undoable command `mesh.uv_pack_grid` now wraps this API. Its
`object_id` is required; `face_ids` defaults to every mapped face and `padding`
defaults to `0.04` with the same `[0, 0.5)` validation. It participates in
revision guards, undo/redo, save/reopen, digest, command-log replay, and the core
command metadata. Generated Python/CLI/MCP surfaces are synchronized. The core
UV suite covers **26/26** tests. Interactive work now includes island
translation, the staged quarter-turn control, bounded planar projection, staged
arbitrary-angle island rotation, and bounded seam authoring. Core unwrap
support now provides deterministic connected-chart projection through the
native **Unwrap islands** draft. The native **Corners** selection mode now
supports independent corner selection, dragging, and numeric editing through
explicit `mesh.uv_set` drafts. Curved open disk charts can now be flattened by
the separate conformal solver described below. Arbitrary topology, automatic
seam inference, optimal packing and further interactive UV tools remain open.

## Whole-island packing

`Mesh::pack_uv0_islands(face_ids, padding)` and the undoable command
`mesh.uv_pack_islands` pack connected UV charts as units. The existing
`mesh.uv_pack_grid` command keeps its original per-face behavior for compatibility.
Island packing requires `object_id`; `face_ids` defaults to `[]` (all mapped
faces), and `padding` defaults to `0.04`. Explicit IDs must be unique, mapped,
and include every mapped face in each selected source island. A partial island
is rejected instead of separating its faces or expanding the selection.

An island follows shared source mesh edges only when both vertex-matched
endpoint UV pairs agree within `0.000001` on each axis. Unmapped faces stop
traversal, and geometric vertices or UV points that merely coincide do not
connect charts. Chart order follows each island's lowest source face ID.
With `n` selected charts, packing uses `ceil(sqrt(n))` columns and
`ceil(n / columns)` rows, filled from top left to right, then downward.

Each island receives one positive uniform scale and translation, without
rotation. Its UV bounds are centered in the assigned cell and scaled by
`min(usable_cell_width / chart_width, usable_cell_height / chart_height)`.
Padding reserves the specified fraction of **each cell side** at both ends;
it must be finite and in `[0,0.5)`. For example, two charts use two columns and
one row; padding `0.04` reserves `0.02` UV units horizontally and `0.04`
vertically on each side of a cell. Chart aspect ratio and all internal affine
relationships are preserved within representable UV precision. Different
charts can receive different scales, so relative texel density between charts
is not preserved. Self-overlap within a chart is retained.

Packing uses f64 bounds and transformation arithmetic before storing f32 UVs.
Zero-width or zero-height charts, invalid source coordinates, or output that
collapses distinct source coordinates at f32 precision reject atomically.
The candidate must preserve every source edge's UV continuity classification:
if scaling would enlarge a near-continuous mismatch into a seam, close an
existing seam, or join separate islands at zero padding, packing rejects without
welding or adjusting the authored coordinates. This also protects seams inside
charts that have another connected path. Positive-area tiny and extreme valid
UV ranges are supported when their transformed coordinates remain representable.

Only the selected charts change. Unselected and unmapped faces, topology,
materials, vertex positions, corner normals, and IDs remain unchanged. Packing
a subset can overlap unchanged UVs on other charts; it does not move them to
make room. Invalid scopes and candidates leave the source, allocator,
selection, history, digest, and command log untouched. Dry run, undo/redo,
save/reopen, and command-log replay use the normal scene transaction lifecycle.

In native **UV Layout**, choose **Islands**, then **Pack islands**. Leave
**Selected faces only** off for every mapped chart, or select complete islands
in the canvas. Explicit face selections must include whole charts, and an empty
selected scope never falls back to all faces. Edit **Island cell padding** and
inspect the gray source and teal candidate. **Apply UV Island Pack** commits
one undo step; **Reset UV Layout** discards the candidate, and Save includes it
atomically. Failed validation or disk writes retain the editable draft. Other
drafts, stale-source checks, history, and agent guards work as for the other UV
modes. **Grid pack** remains available for deliberately separating each face.

## Bounded planar unwrap

Choose **Planar unwrap** in the native **UV Layout** panel after selecting one
or more mapped source faces; a canvas island selection counts as an explicit
selection. The operation computes a deterministic dominant-axis projection
from the current object geometry and stages an explicit `mesh.uv_set` payload.
Only the selected faces are replaced; unselected faces, unmapped faces,
topology, and corner seams are preserved. Empty selections, unknown faces,
duplicate IDs, and unmapped selections are rejected without changing the
source mesh or history. Apply, Save, Reset, stale-source checks, preview, and
undo use the same guarded draft lifecycle as transform and grid-pack edits.

This is deliberately bounded: it projects each face independently with the
existing object-local one-tile-per-meter convention and validates finite UV
values in `[-1000000,1000000]`. It does not cut or infer seams, stitch
adjacent faces, flatten a connected chart, normalize charts into the 0–1 tile,
or perform automatic packing. Connected-chart projection is available through
the separate **Unwrap islands** mode described below.

## Bounded seam authoring

Switch the native **UV Layout** panel to **Mark seams** after selecting one or
more source edges in Edge mode. Only interior edges with two mapped incident
faces are accepted. The staged operation keeps topology unchanged and emits
an explicit `mesh.uv_set` payload that nudges the two endpoint corners on the
higher-ID incident face by a fixed, bounded offset. That deterministic UV
discontinuity feeds the existing seam-safe island traversal and survives
Apply, Save, undo/redo, and command-log replay. Boundary, duplicate,
unmapped, empty, and already-separated edges reject atomically.

This is a deliberately small seam contract: it records the cut in UV0 corner
data and persists a canonical `mesh.uv0_seams` edge table alongside those
corners. The table is derived after every UV0 edit and is also reconstructed
when opening older schema-22 projects, so agents can inspect chart boundaries
without comparing floating-point UVs. It does not yet offer arbitrary seam
weights. **Clear seams**
accepts only edges whose higher-ID face still differs by the exact bounded
authoring offset, then stages the inverse `mesh.uv_set` payload. Hand-edited
UV mismatches are rejected instead of being overwritten. The seam table is
UV0-specific. Additional named UV sets now persist independent corner values
and seam tables through `mesh.named_uv_set` and `mesh.named_uv_clear`; richer
per-set seam policies and the native multi-set editor remain future work.

## Deterministic connected-island unwrap

The core `Mesh::unwrap_uv0_islands(face_ids)` helper computes an explicit
`FaceUv` payload for mapped faces. An empty scope unwraps every mapped face;
explicit IDs are sorted, deduplicated, and validated. Faces connect through
source edges only when both endpoint UV pairs currently match, so authored
seams remain chart boundaries. Each chart gets one dominant object-local
projection, stable ordering by its lowest face ID, and a deterministic
two-tile U offset between charts. Shared vertices within a chart therefore
receive matching UVs, while separate charts remain visibly distinct.

The helper is non-mutating and rejects empty meshes, unknown or unmapped IDs,
duplicates, and non-finite or out-of-range output atomically. Apply the
returned payload through `mesh.uv_set` for normal scene undo, Save, and journal
replay behavior. This projection tool does not flatten curved charts; use the
**Conformal curved-chart unwrap** described below for supported open disk charts.
Use the separate **Pack islands** command for a deterministic 0–1 layout.
Broader distortion optimization, arbitrary topology and optimal automatic
packing remain future work.

The native panel exposes **Unwrap islands**. With **Selected faces only**
enabled it stages the explicit mapped-face scope from the current face or
canvas-island selection; with that option disabled it uses the core default-all
mapped-face scope. The candidate is previewed through the normal UV draft and
committed with **Apply UV Island Unwrap** or Save. Empty selected scopes,
unknown or unmapped targets, stale sources, and invalid output leave the
source, history, and draft guards unchanged.

## Conformal curved-chart unwrap

`Mesh::unwrap_uv0_conformal(&mut self, face_ids)` and the undoable
`mesh.uv_unwrap_conformal` command flatten curved mapped charts with an actual
least-squares conformal map (LSCM). This differs from the dominant-axis
**Planar unwrap** and **Unwrap islands** projection tools: triangles contribute
their intrinsic local geometry to a sparse conformal least-squares problem.
A polygonal cylinder with a longitudinal seam develops into a rectangle while
preserving its triangle angles and intrinsic edge lengths within numeric
precision. A chart with nonzero Gaussian curvature generally needs distortion;
LSCM minimizes conformal energy rather than promising an isometric result.

```json
{
  "command": "mesh.uv_unwrap_conformal",
  "args": { "object_id": 1, "face_ids": [] }
}
```

`object_id` is required. An omitted or empty `face_ids` means every mapped UV0
face. Explicit face IDs must be unique and mapped, and must include **every
face in each selected source chart**. Partial charts reject with a whole-chart
selection message; the operation never expands a selection silently. Unmapped
and unselected charts retain their exact authored UVs.

Source chart connectivity uses the existing UV island rule: two mapped faces
connect over a shared geometric edge only when both vertex-matched endpoint UV
pairs agree within `0.000001` on each axis. Discontinuous edges cut corner
wedges, including distinct copies of the same geometric vertex on opposite
sides of a cylindrical seam. Coincident points alone do not join charts.
Source UV coordinates otherwise do not guide the solve; a distorted or
collapsed source layout can describe a valid chart to be flattened.

Each selected chart must become an orientable, connected open disk after these
cuts. The solver checks edge incidence and winding, Euler characteristic,
vertex fans, and one simple boundary loop. A closed surface needs a seam; an
annulus needs a cut joining its boundaries; a seam terminating in an uncut
vertex fan may need extending. Pinched boundaries, handles, unusable triangles
and disconnected fans reject with repair or seam advice. Mark suitable seams
before retrying. The operation does not infer or add seams.

The two fixed boundary pins are deterministic. The first uses the lowest
source vertex ID and stable face/corner tie order. The second is the farthest
boundary vertex in object-local Euclidean distance, with stable ties. The pins
map to `(0,0)` and `(1,0)` during the solve. Source polygons use the same fan
triangles as rendering; topology and polygon storage are preserved.

For each triangle, two area-weighted Cauchy–Riemann residual rows enter a sparse
least-squares system. Arithmetic is f64. Diagonally preconditioned conjugate
gradients evaluate sparse normal-matrix products without allocating a dense
matrix. Acceptance requires a freshly recomputed relative normal-equation
residual at most `1e-10`; it does not rely only on the iterative recurrence.
Ill-conditioned or nonconverging systems reject rather than publishing a
fallback projection or an unfinished iterate.

The current explicit bounds are:

- At most 128 selected charts and 8192 source fan triangles per command.
- At most 2048 cut vertices and 4096 source fan triangles per chart.
- At most 2048 solver iterations per chart and 64,000,000 sparse coefficient
  visits across the complete command, including residual recomputation.
- Source triangle doubled area must exceed `1e-10` times its longest squared
  edge. Output triangles must retain positive doubled area above the same
  relative threshold in UV space.

Every chart receives one positive uniform scale so total UV triangle area
matches its object-local surface area. Its bounds are translated to nonnegative
coordinates; charts follow lowest source face ID order and sit horizontally
with two UV units between their bounds. This is an inspectable flattening
layout, without a 0–1 or relative density optimization promise. Use **Pack
islands** afterward for a tile layout. Large object-local geometry can exceed
the existing `[-1000000,1000000]` UV coordinate bound and will reject.

The full f64 map and the stored f32 map must both have finite coordinates,
positive triangle areas and no foldovers or self-intersections in the boundary.
This disk and boundary validation prevents an overlapping chart from being
accepted merely because least squares converged. UV rounding must preserve
the map. The candidate must also retain every source edge's continuity/seam
classification; it cannot erase a seam, join unchanged charts or introduce a
new split on an existing continuous edge. No epsilon welding changes the
source mesh.

All charts are staged on a clone and committed together only after the final
mesh validation. A later chart failure leaves earlier solved charts untouched
in the live source. Vertex positions, topology, component allocators, material
slots and corner normals remain exact. Command preview, revision guards,
undo/redo, Save/reopen and command-log replay use the usual scene transaction.

In native **UV Layout → Islands**, choose **Conformal unwrap**. With **Selected
faces only** off and no explicit canvas selection, the default scope is all
mapped charts. An active canvas island selection supplies explicit complete
charts. **Selected faces only** never turns an empty selection into all faces.
Inspect the source/candidate preview, then **Apply Conformal UV Unwrap** or Save
to commit the shared command. **Reset UV Layout** discards the draft. Invalid
charts clear the older valid preview while retaining the editable draft;
failed Save writes retain it too. Source-staleness, other draft, agent busy and
history guards are shared with the existing UV tools.

Verification independently compares 3D and UV triangle angles, edge lengths and
total areas on a bent strip, a seam-cut cylindrical surface, and a curved cap.
It also checks stable results under face/vertex storage and scope order changes,
seam wedge separation, attributes, whole-chart selection, closed/annular
rejection, budgets, atomic multi-chart failure, command preview/history/replay,
and the native staged Apply/Reset/Save lifecycle. These bounds cover useful
curved disk charts; arbitrary topological cuts, user pins, stronger distortion
optimization and automatic packing remain broader roadmap work.

## Native grid layout

Open **UV Layout** in the active object's properties and choose **Grid pack**.
Adjust **Cell padding** and inspect the source/candidate layout. Use **Selected
faces only** before staging an edit to restrict it to selected mapped faces;
an empty selection never falls back to all faces. All selected faces must have
UV0 coordinates.

**Apply UV Grid Pack** commits one undo step. **Reset UV Layout** discards the
candidate. Saving commits the candidate atomically with other document drafts;
a failed save retains it. Switching back to **Transform** resets the packing
candidate. Existing UV-draft guards prevent concurrent scene edits, and stale
source meshes cannot apply. Native UV panel regressions cover transform,
packing, planar projection, arbitrary rotation, seam previews, selection scope,
failed saves, invalid inputs, stale targets, save/reopen, history, and replay.
The native smoke flag `--smoke-uv-transform` checks transform and corner draft
workflows across every hotkey profile, then presents an individual corner preview.

## UV layout interaction

The source/candidate canvas supports bounded UV-island selection and translation
while a transform draft is open. Click a mapped face to replace the layout
selection; **Shift-click** adds and **Ctrl-click** subtracts. An island follows
shared source edges whose two endpoint UV corner pairs match; a mismatch at
either endpoint is a seam and stops traversal. Dragging a selected island
translates all of its UV corners through the existing `mesh.uv_transform` draft.
The Transform controls provide **Rotate selected island** after a canvas island
has been selected. Enter any finite angle in the Rotation field and activate
the button to use the selected island's finite UV bounds as its pivot. The
existing **Rotate island 90°** shortcut accumulates deterministic
counterclockwise quarter turns through the same staged `mesh.uv_transform`
command. Arbitrary-angle and quarter-turn rotation remain preview-only until
Apply or Save and never change the source mesh while the draft is open.
The interaction is source-local and seam-safe: it never welds corners or changes
topology, and remains preview-only until Apply or Save. Empty, unmapped, stale,
and invalid targets leave the committed mesh, history, and command log unchanged.
Selection and hit testing are deterministic in UV bottom-left coordinates; the
canvas remains capped at 20,000 displayed corners per layer. The source mesh,
candidate mesh, and layout selection reset when the target object or committed
source changes.

## Individual UV corners

In **UV Layout**, choose **Corners** under **Selection**. Apply or Reset an
existing island-operation draft before switching modes. **Islands** retains the
existing transform, rotation, grid-pack, planar, seam, and connected unwrap tools.
Corner selection is local to the UV panel and does not change the scene's mesh
selection or create an undo step.

Every handle is identified by its **face ID and zero-based corner index** in
that face's vertex order. Two corners may have the same UV coordinate or refer
to the same mesh vertex while remaining independent. Click a corner to select
it, Shift-click to add, or Ctrl-click to subtract. Repeated clicks at coincident
corners cycle through their handles in stable face-ID/corner-index order. Drag
an already-selected corner to move the current corner selection together;
dragging an unselected corner replaces the selection. Ctrl-drag only subtracts.
Picking and movement use the displayed candidate coordinates, and the canvas
scale stays fixed during each drag.

The scrollable **face/corner handle list** exposes each mapped corner separately,
including coincident handles. Select a row to inspect its exact identity and
coordinates without a precise canvas click; Shift and Ctrl use the same
selection rules as the canvas. Rows and numeric controls participate in normal
keyboard focus traversal. The **Active U/V** fields change only the active
corner. **Selected delta U/V** offsets all selected handles from the start of
that numeric edit. Changing the selection starts a fresh delta while retaining
the accumulated staged edits. Double-click a numeric field to type a value.

Corner edits accumulate in an explicit `mesh.uv_set` payload. Only the touched
faces are included, with unchanged values retained for their other corners;
all other faces, vertex positions, topology, materials, and IDs stay intact.
Moving one side of a seam never moves or welds its coincident neighbor. An empty
corner selection never falls back to editing the full object.

The gray source and teal candidate stay separate until **Apply UV Corners** or
Save commits the draft as one undo step. **Reset UV Layout** discards the edits.
Save/reopen, undo/redo, command-log replay, source-staleness checks, history
guards, and live-agent busy guards use the same UV draft lifecycle as the island
tools. Invalid coordinates remain in the editable draft and clear any older
valid candidate, blocking Apply and Save until corrected or Reset. Each U/V
value must be finite and within `[-1000000,1000000]`; out-of-range entries are
reported rather than silently clamped.

Focused native regressions cover overlap cycling, candidate-space pointer
dragging, modifier selection, independent seam corners, numeric edits and repair,
mode switching, stale targets, cancellation, failed Save, undo/redo, reopen, and
replay. These deterministic UI and runtime checks do not establish native OS
pointer delivery. The canvas draws and hit-tests at most 20,000 corners per
layer; the virtualized handle list remains available for all mapped corners.
