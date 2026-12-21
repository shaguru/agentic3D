# Modifier workflow

EZEE modifiers are evaluated in object-local coordinates and remain editable
until a user explicitly applies a stack prefix. Viewport and render visibility,
ordering, mute/enabled state, and target evaluation are preserved in the native
project and exposed to Python, JSON-RPC, and MCP.

## XForm

XForm applies position, intrinsic XYZ rotation, and positive scale to the
previous stack result. It preserves component IDs, UVs, and materials and
transforms authored normals with the inverse-transpose matrix. Its order,
enabled state, viewport/render visibility, parameters, and prefix Apply use
the common modifier controls. `modifier.add_transform` and Python
`add_transform` append one explicitly.

Freeze transforms creates a final XForm to keep an object's world-space result
while resetting object TRS. Source geometry, earlier modifiers, and shape
animation remain editable. See [Freeze and reset](TRANSFORM_FREEZE_RESET.md)
for animation gates, pivot behavior, and Reset's distinct placement policy.

## Mirror

The first Mirror slice supports one object-local axis (`x`, `y`, or `z`). It
duplicates the evaluated source across that plane and reverses the mirrored
face winding so normals remain outward. `merge` reuses vertices on the plane
within `merge_distance` (default `0.001` meters). `bisect` keeps the positive
half-space before reflecting it, which is the usual half-model workflow.
`clipping` snaps source vertices on the plane and rejects source geometry on the
negative side unless `bisect` is enabled. This explicit rejection avoids a
silent, visually surprising result when a full mesh is accidentally clipped.

Python convenience call:

```python
mirror = app.add_mirror(
    object_id,
    axis="x",
    merge=True,
    clipping=True,
    bisect=True,
    merge_distance=0.001,
)
```

The generated command is `modifier.add_mirror`; it is available through
`app.commands.modifier_add_mirror`, `command.execute`, and MCP
`ezee_execute`. Read `scene.object` or `ezee_object` to inspect the complete
typed modifier data. Set, move, remove, and prefix-apply use the same modifier
commands as Bevel. Mirror is evaluated independently for viewport and render
visibility, and invalid settings or geometry fail the whole transaction.

This slice does not yet provide a custom mirror object/plane, radial mirrors,
or a separate interactive bisect preview. The native properties inspector
provides axis, merge, clipping, bisect, visibility, and apply/remove controls.

## Array

Array creates repeated copies of the evaluated object-local mesh while keeping
the source cage unchanged. `count` is bounded to 1–1000. `offset` is a
constant local translation added for each successive copy. `object_offset` is
a repeated local `Transform` step, so translation, rotation, and scale can be
combined for a simple radial or transform-driven layout. The two offsets are
composed for each copy in stack order, and generated components receive fresh
IDs while UV0 corners are copied with their faces.

```python
array = app.add_array(
    object_id,
    count=3,
    offset=[2.5, 0.0, 0.0],
)
```

The generated command is `modifier.add_array`; it is also available through
`app.commands.modifier_add_array`, `command.execute`, and MCP `ezee_execute`.
`show_viewport`, `show_render`, and `enabled` are independent controls, and
the native properties inspector exposes count, both offset transforms,
visibility, and apply/remove. Array evaluation accepts the same validated
polygon input as the rest of the stack; geometry caching and linked external
offset objects remain future work.

## Solidify

Solidify creates a constant-thickness shell from the evaluated source. The
source remains editable and the result is triangulated for stable normals and
rendering. `offset=0` centers the original surface, `offset=-1` leaves it on
the outer surface, and `offset=1` leaves it on the inner surface. Open source
boundaries receive connecting side triangles; closed meshes produce inner and
outer shells without introducing boundary edges.

```python
solidify = app.add_solidify(object_id, thickness=0.1, offset=0.0)
assert app.evaluate(object_id)["stats"]["boundary_edges"] == 0
```

The generated command is `modifier.add_solidify`; it is available through
`app.commands.modifier_add_solidify`, `command.execute`, and MCP
`ezee_execute`. The native properties inspector exposes thickness, offset,
visibility, and apply/remove. Robust self-intersection diagnostics and
variable thickness remain future work.

## Subdivision

Subdivision is an initial Catmull-Clark surface modifier. It evaluates one to
four levels in object-local space, keeps the editable source cage unchanged,
uses the standard smooth interior and cubic boundary rules, and creates fresh
derived component IDs at every level. Viewport and render levels are separate
so an interactive scene can stay light while the final render is smoother.
Generated faces remain polygonal quads for stack evaluation; non-planar quads
are accepted as evaluated geometry and triangulated deterministically by the
renderer and glTF exporter.

```python
subdivision = app.add_subdivision(
    object_id,
    levels=1,
    render_levels=2,
)
assert app.evaluate(object_id, target="viewport")["stats"]["faces"] == 24
assert app.evaluate(object_id, target="render")["stats"]["faces"] == 96
```

The generated command is `modifier.add_subdivision`; it is available through
`app.commands.modifier_add_subdivision`, `command.execute`, and MCP
`ezee_execute`. The native properties inspector exposes viewport/render levels,
enabled state, target visibility, reorder, apply, and remove. UV0 corners are
interpolated from each source face, and open boundaries retain their crease
rule. The current slice does not yet include crease weights, adaptive levels,
or a GPU evaluation cache.

## Weighted Normal

Weighted Normal smooths shading without changing the source topology. The
first slice computes area-weighted face normals and stores the result per face
corner, so future sharp boundaries can keep different normals on adjacent
corners without splitting source vertices. `strength` is clamped to `0..=1`:
zero keeps the evaluated face normals and one uses the full weighted result;
intermediate values blend between them. The source cage remains unchanged and
the modifier can be enabled independently for viewport and render targets.

```python
weighted = app.add_weighted_normal(object_id, strength=0.75)
evaluated = app.evaluate(object_id, target="render")
assert evaluated["mesh"]["corner_normals"]
```

The generated command is `modifier.add_weighted_normal`; it is also available
through `app.commands.modifier_add_weighted_normal`, `command.execute`, and MCP
`ezee_execute`. CPU ray hits interpolate the stored corner normals, the GPU
viewport uses the same per-corner data, and glTF export writes the evaluated
normals. Applying the modifier persists the baked corner normals in the native
project while leaving vertex positions and faces intact. Sharp-angle/keep-sharp
thresholds, smoothing groups, and custom weighting modes remain future work.
