# Bevel contract

This page describes the implemented Bevel slice. The contract stays bounded and
deterministic so it is predictable for a person and for an automation agent.

## All-edge operation

`mesh.bevel` replaces an object's editable source mesh with an all-edge bevel.
`modifier.add_bevel` keeps the source mesh and evaluates the same construction
non-destructively. Edge bevel accepts 1–16 segments and a scalar profile; both
take:

```json
{
  "object_id": 1,
  "width": 0.1,
  "segments": 6,
  "profile": 0.5
}
```

Width is a positive face-plane setback in meters. With one segment the evaluator
offsets each source face boundary, bridges the edges, and closes vertex fans.
A cube becomes 24 vertices, 48 edges, and 26 faces.

With multiple segments the evaluator clips each convex source-edge neighborhood
along chords of a rational quadratic profile. Profile `0.5` samples a circular
cross-section, including non-right dihedrals; lower values flatten toward the
straight chamfer and higher values retain more of the original edge. One segment
is flat regardless of profile. Strips are faceted and corner patches are planar;
there is no smoothing or spherical corner patch yet.

Rounded all-edge bevel requires every source edge to be convex and non-coplanar.
The one-segment path retains the earlier support for coplanar modeling edges.
The original source-face descendants remain first in source order for lineage.

The kernel rejects empty/open/boundary meshes, non-manifold fans, collapsed or
overlapping face offsets, non-finite values, segment counts outside `1..=16`,
and profiles outside `0.05..=0.95`. One segment is a flat chamfer; profile
`0.5` is the circular midpoint for rounded strips. Rounded all-edge evaluation
uses the same closed convex topology contract and keeps source face lineage.
A failed command does not consume IDs or change the selection.

## Selected-edge operation

`mesh.bevel_edges` destructively chamfers explicit source edges. It is also
available as `Client.bevel_edges` and through MCP `ezee_execute`:

```json
{
  "command": "mesh.bevel_edges",
  "args": {
    "object_id": 1,
    "edges": [{"from": 2, "to": 6}],
    "width": 0.3,
    "segments": 6,
    "profile": 0.7
  }
}
```

The input must be a nonempty closed manifold mesh. Selected edges must be
convex and non-coplanar. Connected edge runs and complete three-edge corners are
processed from the original topology; duplicate or stale edges reject. Edge
order and endpoint orientation do not change the result.
Each one-segment cut uses the incident face-normal bisector. Multiple segments
use planes through successive profile samples, with the same width endpoints.
Only the selected endpoints in the original incident face fans may lie beyond
a cut plane. Another vertex in those fans touching or crossing it rejects.
Unrelated distant geometry stays intact.

Connected strips meet at sharp intersections. Where all three edges of a
three-edge corner are selected, a planar miter closes through the three inset
face points. In a one-segment cube this is a triangle; in a rounded bevel the
patch can have more boundary vertices. A one-segment bevel of all twelve cube
edges therefore matches the 24-vertex/26-face all-edge chamfer. The additive
options commands expose `auto` (legacy behavior), `patch` (explicit planar
corner patch), and `sharp` (omit that patch where the clipped result validates).
General rounded corner patches remain planned.

The kernel clips the incident face fans, shares intersection vertices, and
closes each new boundary with a planar strip. One cube edge at one segment
produces 10 vertices, 15 edges, and 7 faces, with no boundary edges. Source faces retain
their IDs when untouched; clipped faces receive new IDs. Results report created
and removed vertices/faces, retired edges, original-to-final face lineage, and
the new chamfer-face selection. Rediscover edges afterward; this operation does
not return loop-cut-style split-edge mappings.

Existing UV islands interpolate within each clipped source face, retaining
separate face corners at seams. New chamfer faces receive dominant-axis UVs at
one tile per meter if the source has any UV0. Untouched faces preserve their UVs;
partial UV coverage remains explicit. Across multiple cuts, lineage points to
the final surviving faces rather than intermediate IDs. Construction polygons
with collinear boundary corners are explicitly triangulated before final strict
validation; lineage and selection include their children.

An inset rim or recess can introduce coplanar subdivisions into an otherwise
convex outer edge fan. Explicitly selecting the original convex perimeter edges
is supported when the bevel clears those inner vertices. Intermediate cap
boundaries can then contain nominally collinear points rounded independently by
clipping. If a generated polygon fails the convex-corner check only along an
almost straight boundary, the evaluator validates an explicitly triangulated
copy during construction. The certificate requires forward boundary segments,
a sine of their turning angle no greater than `0.0001`, and a middle-point
distance to the neighbor span no greater than `0.00001 × max(1, span length)`.
This construction window covers accumulated intersection rounding; it does not
change the editable polygon validator. Near a shallow profile chord, the
evaluator also certifies the boundary against an immutable source face plane:
all three points must be within four coordinate ULPs of that plane, and their
line residual must fit the existing clipping/snap budget divided by the sine of
the angle between the source and construction planes. This accounts for the
conditioning of almost parallel planes at higher segment counts. The evaluator preserves the shared
boundary positions and commits the usual construction-face triangles at the
end. Source polygon checks and final strict validation are unchanged; triangles,
substantial concavity, and overlapping cuts do not qualify for this repair.

The regression fixture `examples/bevel-after-recess.json` scales a cube to
`2.8 × 1.8 × 0.7`, insets its top by `0.16`, recesses it by `0.08`, then bevels
the twelve original perimeter edges with width `0.06`, three segments, and
profile `0.5`. Its cavity geometry remains unchanged. The same setup is covered
at widths `0.02`, `0.04`, `0.06`, `0.08` and every segment count `1..=16`:
64 cases, each with cavity positions, faces, UVs, closed topology, and missing
prism volume checked against the same inset rim without the recess. This does
not make `mesh.bevel` consume the rim's coplanar or recess's
concave edges. Top corners with a subdivided, four-face source fan retain the
existing sharp strip intersection; the explicit corner patch still requires a
fully selected three-edge, three-face corner.

Finite width greater than `0.000001` meters is required. Edge bevel accepts
`segments=1..=16` and `profile=0.05..=0.95`; profile `0.5` is circular and one
segment is a flat chamfer. Vertex bevel remains a one-segment midpoint operation.
Open meshes, concave/coplanar selected edges, and open
boundaries remain unsupported. Objects with shape keys reject
destructive topology edits. Both modifier targets must still evaluate after the
edit. A failed cut, later cut, batch, or
modifier evaluation preserves the scene, selection, revision, IDs, and history.
Dry runs, undo/redo, and save/reopen use the standard command transaction path.

`mesh.bevel_options` and `mesh.bevel_edges_options` add `miter` (`auto`,
`patch`, or `sharp`) and `clamp_overlap` (default `false`) to the same width,
segment, and profile inputs. Clamping retries from the immutable source and
uses deterministic width reduction to find a valid candidate when a local
overlap occurs. The `BevelApplied` result includes `requested_width`,
`effective_width`, and `clamped` alongside the ordinary topology change.
Non-overlap validation errors still fail atomically. This is local construction
clamping, not a proof against intersections between distant geometry.

The synchronous and asynchronous helpers accept the options directly:

```python
change = cube.bevel(2.0, segments=4, miter="patch", clamp_overlap=True)
print(change["requested_width"], change["effective_width"], change["clamped"])
change = cube.bevel_edges(edges, .2, miter="sharp")
modifier = cube.add_bevel(.2, edge_mask=edges, miter="sharp", clamp_overlap=True)
```

Default helper calls keep using the legacy commands and result shape. A
non-default miter/clamp setting or supplied curve selects the additive options command. To request
width metadata with explicit defaults, use generated
`app.commands.mesh_bevel_options(...)` or
`app.commands.mesh_bevel_edges_options(...)`.

## Custom profile curves

The three additive options commands accept `profile_curve`, an optional list
of normalized `[a, b]` coefficients. The point is constructed from the two
incident-face setback vectors as `a * setback_a + b * setback_b`. Width still
sets the distance in meters; these factors set the cross-section within that
width. Omitting the field or passing `null` keeps the exact scalar solver.

The list has 2 through 17 samples, starts exactly at `[1, 0]`, ends exactly at
`[0, 1]`, and contains `segments + 1` points. Both factors must be finite in
`[0, 1]`. The first factor must strictly decrease and the second strictly
increase, with more than `0.000001` separation. Consecutive segments must make
strictly clockwise turns (2D cross product below `-0.000001`); collinear,
concave, repeated, out-of-range or self-crossing profiles reject atomically.
No curve fitting or convex-hull replacement silently changes authored samples.

The source edge is resolved in canonical endpoint order. The first factor uses
the incident face whose boundary traverses the lower-ID endpoint to the higher;
the second uses the opposite face. Reversing endpoint arguments or selection
order does not mirror an asymmetric profile. A two-sample profile is flat.
The scalar `profile` remains validated but is ignored for curve construction.

```python
curve = [[1, 0], [.50, .08], [.18, .33], [.04, .66], [0, 1]]
modifier = cube.add_bevel(.3, segments=4, profile_curve=curve,
                          edge_mask=edges, miter="sharp")
```

Modifiers preserve the source cage, UVs, material slots and shape-key data;
the curve evaluates after the animated source shape. All-edge/selected-edge
destructive calls return the same `BevelApplied` width metadata and topology
mapping. Miter and local overlap-clamp policies apply to custom profiles too.
Vertex masks require no curve. Nonconvex profiles, open boundaries, arbitrary
concave/saddle miters and global surface-intersection prevention remain open.

Schema 17 persists curves; schemas 1–16 gain `None` in memory. The registry
still contains 76 commands and 46 actions. Run
`examples/bevel_profile_model.py` for editable round/asymmetric modifiers and a
clamped custom source edit, with save/reopen, journal replay and CPU rendering.

## Selected-vertex operation

`mesh.bevel_vertices` / `app.bevel_vertices(object_id, vertex_ids, width)`
truncates one or more convex vertices of a closed manifold source mesh. Each
incident source edge receives a new point at `width` meters from the selected
vertex. Width here is an edge distance, unlike the face-plane setback used by
edge bevel. The source edge must be longer than `width + 0.000001`; if both
endpoints are selected it must be longer than `2 * width + 0.000001`.

Adjacent selections are evaluated together. Unmodified faces and their UVs keep
their IDs and values, clipped source faces inherit their UV islands, and new cap
faces receive box-projected UVs if the source has any UV0. A single cube corner
produces 10 vertices, 15 edges, and 7 faces. Two adjacent corners produce 12
vertices, 18 edges, and 8 faces. Planar caps remain ngons; non-planar caps of
higher-valence vertices are triangulated around a new center vertex so every
editable face remains planar.

The result is `{object_id, change}` with created/removed vertices and faces,
retired source edges, face lineage, and the cap-face selection. There can be
multiple cap faces per selected vertex when triangulation is needed. Empty,
duplicate, missing, loose, concave, or saddle vertex selections reject. The
shape-key, modifier, dry-run, history, and save/reopen rules are the same as
selected-edge bevel. Vertex bevel still requires `segments=1`, `profile=0.5`. Unsupported overlaps and exhausted IDs
leave the entire operation unchanged.

## Modifier behavior

The modifier lives in an ordered source-object stack. `enabled` gates both
targets; `show_viewport` and `show_render` gate their target independently.
`modifier.move` uses a zero-based destination index. `modifier.apply` evaluates
the prefix through a modifier ID for an explicit `viewport` or `render` target,
replaces the source with that result, removes that prefix, and clears source
component selection. Every edit is one undoable transaction.

The native UI exposes Width, Segments, Profile, and mask controls in Properties. Object mode
draws evaluated geometry. Vertex, Face, and Edge modes draw the editable source cage and use
source component IDs. In Vertex mode, select one or more corners and use
**Chamfer selected vertices** or `Ctrl+B`. In Edge mode, select edges and use
**Bevel selected edges** or `Ctrl+B` with Width, Segments, and Profile. Success selects the new
chamfer faces and switches to Face mode. **Bevel all edges** remains an explicit
separate button. **Add Bevel from selection** stores a mask from the active Edge or
Vertex mode without changing the source. The inspector shows the mask count;
**Use selected edges** or **Use selected vertices** replaces the mask draft and
clears the other mask. Vertex masks reset segments/profile to `1`/`0.5`.
**Clear mask** restores all-edge behavior. **Update settings** or Save commits the
draft; **Reset settings** discards it. Failed updates preserve the draft for correction.
These initial Max/Blender/Maya bevel bindings are EZEE conveniences, not a claim
of complete shortcut compatibility.

### Explicit modifier masks

`modifier.add_bevel` accepts optional `edge_mask` and `vertex_mask` arrays.
Both empty means all edges. Populate exactly one to target explicit components;
the saved mask is independent of the live selection. Edges use endpoint pairs
and vertices use positive component IDs. Commands sort masks and canonicalize
edge endpoints; duplicates, zero IDs, self-edges, and mixed masks reject.
Persisted masks must already be canonical and sorted. Vertex masks require
`segments=1`, `profile=0.5`; edge masks support the full bounded segment/profile range.

`modifier.add_bevel_options` accepts the same masks plus `miter` and
`clamp_overlap`; schema 17 also persists optional `profile_curve` values. Vertex masks intentionally
require `miter="auto"`, `clamp_overlap=False` and no curve because their one-segment
corner construction has no edge miter policy.

These are the default `boundary_mode="closed_only"` rules. Schema 18 adds
`boundary_vertices` for planar convex open-border fans and
`open_interior_edges` for selected two-face edges on open meshes. Each requires
the matching explicit mask. Boundary vertex mode supports rounded/custom
profiles and local overlap clamping with Auto miter. See
[Open-surface bevel](MODELING_BEVEL_BOUNDARY.md) for its geometry and agent contract.

Each mask resolves in the mesh entering its stack position, after shape keys
and earlier enabled modifiers for the chosen target. Source selections are
convenient for the first modifier; a later modifier can only use references
that survive the preceding stack. No automatic remapping occurs when the
source or stack order changes. Invalid active masks fail the whole transaction
with `modifier_evaluation_failed`; mute/edit/remove the affected modifier first.
An inactive modifier retains its mask and revalidates when enabled. Both targets
are validated before a commit, including render-only stacks. Clear both masks
explicitly to switch to all edges.

Schema 9 introduced masks; schemas 1–8 migrate in memory with empty masks.
Schema 16 introduces miter/clamp values; schemas 1–15 gain `auto`/`false`
defaults in memory and retain their original behavior. Schema 17 adds optional
profile curves; schemas 1–16 default to no curve. Schema 18 adds the explicit
boundary policy; schemas 1–17 default to `closed_only`. Opening never rewrites
the source file.
See [decision 0008](decisions/0008-modifier-masks.md) for the stack identity contract.

## Agent verification

```python
with Client(binary="target/debug/ezee.exe") as app:
    object_id = app.create_cube("Bevel test")
    modifier_id = app.add_bevel(object_id, 0.1)
    assert len(app.object(object_id)["mesh"]["vertices"]) == 8
    assert app.evaluate(object_id)["stats"]["vertices"] == 24
    app.modifier_apply(object_id, modifier_id, target="viewport")

    masked = app.create_cube("Masked modifier")
    app.add_bevel(masked, 0.2, segments=6,
                  edge_mask=[{"from": 2, "to": 6}])
    assert len(app.object(masked)["mesh"]["vertices"]) == 8
    assert app.evaluate(masked)["stats"]["boundary_edges"] == 0

    local = app.create_cube("One edge")
    result = app.bevel_edges(local, [{"from": 2, "to": 6}], width=0.3)
    assert len(result["change"]["selected_faces"]) == 1
    assert len(app.object(local)["mesh"]["faces"]) == 7

    corners = app.create_cube("Adjacent corners")
    result = app.bevel_vertices(corners, [2, 6], width=0.3)
    assert len(result["change"]["selected_faces"]) == 2
    assert len(app.object(corners)["mesh"]["faces"]) == 8
```

Import `Client` from `ezee` and build the CLI before running the snippet.

Always inspect the current revision before a write, and rediscover source
component edges after topology edits. Evaluated component IDs are derived data,
not source-editing handles. See `docs/AGENT_API.md` for the complete command
and failure contract.

## Limits and validation evidence

The one-segment all-edge implementation chamfers all topology edges, including
edges between coplanar faces. Rounded all-edge evaluation uses the selected-edge
profile path and therefore requires convex non-coplanar source edges. Vertex fans with valence above three are triangulated to preserve
the planar-polygon invariant. There is no smoothing/weighted-normal pass or
edge-angle filter yet. Rediscover edges after either destructive bevel operation.
Both rounded edge paths share the same profile kernel. See
`docs/decisions/0007-rounded-edge-profiles.md` for its construction and bounds.

Face offset checks catch local collapse; they do not prove absence of
intersections between distant geometry. Global intersection detection remains
an explicit roadmap item. Geometry tolerance is finite, so
very small faces or extreme width/scale combinations can reject safely.

`crates/ezee-core/tests/bevel.rs` checks outward cube normals, closed manifold
counts, distance width, size sweeps, invalid settings, source immutability,
selected-edge UV/lineage across multiple cuts, triangles/higher-valence corners,
overlap rollback, stale edges, dry runs, history, save/reopen, shape-key guards,
render-only modifier failures, and an inset/extrude/loop-cut fixture.
`tests/selected_bevel.rs` checks all 4,095 nonempty cube edge selections, all
255 nonempty cube vertex selections, original UV seams through successive cuts,
connected runs, corner miters, all-edge cube parity, warped higher-valence caps,
disconnected distant geometry, concave/coplanar rejection, and ID exhaustion.
`tests/modifiers.rs` checks visibility, stack
order, prefix apply, migrations, history, dependency keys, and failure rollback.
Python and MCP tests execute selected-edge and selected-vertex bevel against real
Rust subprocesses.
`ezee-app --smoke artifacts/native-smoke-connected-bevel.png --smoke-bevel`
uses the native Edge-mode action; `--smoke-vertex-bevel` exercises adjacent
Vertex-mode cuts. The inspected captures are `docs/images/connected-bevel.png`
and `docs/images/vertex-bevel.png`. Native screenshots are viewport smoke checks,
not proof of full input-profile compatibility.


`tests/rounded_bevel.rs` checks exact circular radii, non-right dihedrals,
2/3/4/8/16 segment and 0.05/0.2/0.5/0.8/0.95 profile sweeps, deterministic
closed output, UV junctions, invalid settings, modifier/destructive parity, and
the 64-case inset/recessed outer-edge sweep at widths 0.02/0.04/0.06/0.08 and
every segment count 1–16, including cavity and volume invariants.
`examples/rounded-bevel.json` exercises CLI commands on an `ezee new` cube.
`examples/rounded_bevel_model.py --overwrite` builds three profile examples,
saves/reopens them, and renders `artifacts/rounded-bevel-model.png`.
`--smoke-rounded-bevel` produces the inspected native capture
`docs/images/rounded-bevel.png`.

`tests/bevel_options.rs` covers legacy geometry/ID/error parity, distinct
Patch/Sharp corners, deterministic local clamping, allocator/target failure
rollback, preview width metadata, dry-run/history/save/replay, animated sparse
shape cages, modifier Apply parity, render-only failure rollback, and schema-15
migration. The Python options suite checks synchronous/asynchronous helpers and
CLI/MCP contracts. `--smoke-bevel-options` checks native preview feedback,
Cancel/Apply, atomic Save/reopen and Undo/Redo. The release comparison example
is `examples/bevel_options_model.py`.

![Bevel miter controls and overlap feedback](images/bevel-options.png)

The deterministic CPU comparison render is archived as
`images/bevel-options-render.png`.

`tests/modifier_masks.rs` covers edge/vertex evaluation parity, canonicalization,
invalid mixed/duplicate/stale masks, visibility, reorder/apply, dry-run, history,
save/reopen, and schema-8-to-9 migration. Python/MCP subprocess tests discover and
execute both mask types. `--smoke-modifier-masks` exercises native mask creation
and an edge-to-vertex switch; its capture is `docs/images/modifier-masks.png`.
