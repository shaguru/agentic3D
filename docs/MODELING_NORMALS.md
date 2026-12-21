# Flip normals

`mesh.flip_normals` reverses the winding of an explicit source face region.
The operation keeps the face and vertex IDs stable, reverses each face's UV
corner order with its vertices, and clears derived corner normals so evaluation
recomputes the new direction. The command is undoable, transactional, and
selects the flipped faces when it succeeds.

```json
{
  "command": "mesh.flip_normals",
  "args": {
    "object_id": 1,
    "face_ids": [9, 10, 11, 12, 13, 14]
  }
}
```

The selected IDs must be a complete consistently oriented surface region. A
region with an unselected shared boundary would leave two incident half-edges
pointing in the same direction, so the candidate is rejected before commit.
For a closed object, pass every face ID to reverse the whole shell. Empty,
duplicate, stale, or malformed selections fail atomically and preserve the
mesh, allocator watermark, selection, revision, and history.

The result is `GeometryChanged` with `face_ids` containing the flipped source
faces. Since no positions change, `vertex_ids` is empty and `pivot` is
`[0, 0, 0]`.

## Recalculate normals

`mesh.recalculate_normals` rebuilds authored per-face-corner normals from the
current source topology using the same deterministic area-weighted rule as the
Weighted Normal modifier. It accepts only an `object_id`:

```json
{
  "command": "mesh.recalculate_normals",
  "args": {"object_id": 1}
}
```

The operation is attribute-only. Face and vertex order, positions, UV0,
component IDs, allocator watermark, and the current selection remain exactly
unchanged. Invalid or zero-area source geometry is rejected atomically before
the authored normal map is replaced. The result is `GeometryChanged` with all
source face IDs, an empty `vertex_ids` list, and a zero pivot; the command is
undoable and replayable.

## Align normals

`mesh.align_normals` aligns explicit source face winding to the geometric
normal of a reference face. Every selected face whose normal points in the
opposite direction is reversed, including its UV corner order. The reference
face does not need to be selected:

```json
{
  "command": "mesh.align_normals",
  "args": {
    "object_id": 1,
    "face_ids": [10, 11],
    "reference_face_id": 9
  }
}
```

The operation preserves component IDs, positions, topology, and the allocator
watermark. If any winding changes, authored corner normals are cleared so
rendering derives directions from the new winding. Empty, duplicate, stale, or
malformed source selections fail atomically. The result is `GeometryChanged`
with the requested face IDs, an empty `vertex_ids` list, and a zero pivot; the
command is undoable and replayable.
