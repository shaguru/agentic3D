# Mesh diagnostic fixtures

The EZEE 3D contributors authored these meshes. They are distributed under the
repository's [MIT license](../../LICENSE) and contain no third-party assets.

Run `ezee diagnose-mesh examples/mesh-fixtures/open-box.json` for a human report,
or add `--json` for stable codes, component IDs and repair suggestions. This is
a read-only diagnostic: it can successfully describe invalid input. Check the
editable/renderable flags before using a mesh for modeling.

| Fixture | Expected diagnosis |
| --- | --- |
| `open-box` | Valid manifold with boundary. The five quads have four exposed top edges; each warning locates one. |
| `closed-box` | The same box with the missing top quad restored. Six faces, no boundary and no diagnostic findings. |
| `triangle`, `ngon`, `pole` | Valid meshes with boundary, including a triangle fan around a shared vertex. |
| `non-manifold-edge` | Faces 6, 7 and 8 all meet at edge 1–2. Separate the surfaces or remove the extra face. |
| `bow-tie-vertex` | Two disconnected face fans share vertex 1. Separate the fans so they no longer meet at a point. |
| `degenerate-face` | Face 4 has three collinear corners and zero area. Rebuild it with non-collinear corners. |

The final three fixtures must stay invalid for ordinary edits. These examples
exercise local manifold and face checks; global intersections are not tested.
See [Mesh diagnostics](../../docs/MESH_DIAGNOSTICS.md).
