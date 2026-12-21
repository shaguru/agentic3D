# Destructive Mirror

`mesh.mirror` mirrors an object's editable source mesh across its object-local
X, Y, or Z plane. It is a topology edit: the source mesh is replaced in one
transaction and the resulting geometry is selected for the next operation.

The command accepts the same bounded plane controls as the non-destructive
Mirror modifier:

- `axis`: `x`, `y`, or `z`.
- `merge`: reuse vertices within `merge_distance` of the plane and avoid
  duplicating faces that lie entirely on the plane.
- `clipping`: snap near-plane vertices to the plane and reject negative-side
  source vertices unless `bisect` is also enabled.
- `bisect`: clip the source to the positive half-space before reflecting it.
- `merge_distance`: finite tolerance in `[0, 1000]` scene units.

The edit is atomic and undoable. Shape-key meshes and objects with a modifier
stack are rejected; use `modifier.add_mirror` when the source must remain
editable through a non-destructive stack. Reflected faces are wound in reverse,
UV corners are reversed with them, and derived corner normals are rebuilt on
future evaluation.

Example JSON command:

```json
{
  "command": "mesh.mirror",
  "args": {
    "object_id": 1,
    "axis": "x",
    "merge": true,
    "clipping": true,
    "bisect": true,
    "merge_distance": 0.001
  }
}
```
