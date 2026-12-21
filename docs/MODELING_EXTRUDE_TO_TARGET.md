# Extrude to target

`mesh.extrude_to_target` is a bounded normal extrusion for one source face.
The command takes an object ID, one face ID, and an object-local target point:

```json
{
  "command": "mesh.extrude_to_target",
  "args": {
    "object_id": 1,
    "face_id": 10,
    "target": [0.0, 0.0, 2.0]
  }
}
```

The face must be planar and have at least three corners. EZEE projects the
target onto the face normal at the face centroid and uses that signed distance
for the extrusion. A small tangential offset is therefore harmless, while a
target on the face plane is rejected. The target is always interpreted in the
object's local coordinates; object transforms are not applied by the mesh
operation.

The operation is atomic. Non-finite targets, non-planar faces, zero projected
distance, missing faces, and distances outside the finite `f32` range leave the
source mesh unchanged. The returned topology change selects the new cap and
retains the existing source face's material and corner UVs through the shared
extrusion path.

This first slice deliberately handles one face and normal distance only. It
does not slide the cap tangentially toward the full three-dimensional target,
infer a face from a screen click, or solve multi-face target fitting.
