# Chair inset and bevel

The canonical chair fixture now uses inset, extrusion, and a rounded
selected-edge bevel to form a raised central seat. Its existing four legs,
backrest, outer rails, material, and frozen camera stay intact.

Continue the [chair exercise](MODELING_WORKFLOWS.md#exercise-3-simple-chair)
after the backrest extrusion, using these numeric values:

1. In Face mode select central seat face **62**. Inset **0.08 m**.
2. Select cap **139**. Extrude upward **0.10 m**; use region mode and disable
   custom direction.
3. In Edge mode select **140–141, 141–142, 142–143, 140–143**. Bevel width
   **0.025 m**, segments **3**, profile **0.5**.
4. Assign **Chair Paint** and use the frozen camera/render setup from the main
   exercise.

This is one connected closed chair mesh. Only the four convex top edges of the
raised seat are rounded. The outer rails, legs, and backrest retain square
edges. Selecting every chair edge also selects concave joints and is outside
this recipe.

The plain command array is `examples/modeling-fixtures/chair.json`. Its first
22 commands are unchanged. New checkpoints in `metadata.json` were captured
from the actual command engine:

| After command | State | Vertices | Edges | Faces | Triangles |
| --- | --- | ---: | ---: | ---: | ---: |
| 22 | Backrest and four legs | 56 | 108 | 54 | 108 |
| 24 | Central seat inset | 60 | 116 | 58 | 116 |
| 26 | Central seat raised | 64 | 124 | 62 | 124 |
| 28 | Raised seat rim rounded | 76 | 148 | 74 | 148 |
| 31 | Material and frozen render setup | 76 | 148 | 74 | 148 |

All five states have zero boundary edges. The final scene digest is
`5f88068d663d8432314733f337b16f7db5a3c5abe5dbb11c117138d95d9a72d6`.

Run the common verifier to generate final/base/source projects, journals,
renders, and Python/CLI/MCP/replay/save-reopen evidence:

```powershell
$env:PYTHONPATH = "python"
python tools/verify_modeling_workflows.py --binary target/debug/ezee.exe `
  --output artifacts/chair-inset-bevel-verification --overwrite --skip-regression
```

The three-fixture run passes **46 checkpoint comparisons**, **12 PNG
comparisons**, and **294,912 compared pixels with zero differences**. The chair
itself passes all 11 frozen checkpoints on Python, CLI, and MCP, and its four
render comparisons match exactly. Diagnostics report editable/renderable mesh
validity; they do not perform a global self-intersection proof.

`crates/ezee-core/tests/chair_inset_bevel.rs` adds geometric checks beyond the
frozen counts: each edge has two opposite incidences, the mesh has Euler
characteristic two and positive volume, the inset preserves volume, the raised
1.4 m square adds **0.196 m³**, and the rounded rim removes a small positive
volume with two intermediate height levels. It also checks that every original
support vertex, unedited face, and associated UV remains unchanged, and that
undo/redo restores attributes and component allocation. Native OS input remains
a separate acceptance gate.
