# Reverse-order bevel regression

`examples/bevel-after-recess.json` is a frozen five-command passing regression
for rounding the original convex outer edges after an inset and recess. It
keeps the canonical bevel-first prop fixture unchanged.

The exact command sequence is:

1. Create **Recessed beveled prop**, cube size **2.0**.
2. Select vertices **1–8** and component-scale by **(1.4, 0.9, 0.35)**.
3. Inset source face **10** by **0.16**. The selected cap is **23**.
4. Extrude face **23** by **-0.08**. The selected recessed cap is **32**.
5. Select the twelve original outer edges and run `mesh.bevel_edges` with width
   **0.06**, segments **3**, profile **0.5**.

The final command explicitly selects these original convex perimeter edges:

```json
[
  {"from":1,"to":2}, {"from":2,"to":3}, {"from":3,"to":4}, {"from":1,"to":4},
  {"from":5,"to":6}, {"from":6,"to":7}, {"from":7,"to":8}, {"from":5,"to":8},
  {"from":1,"to":5}, {"from":2,"to":6}, {"from":3,"to":7}, {"from":4,"to":8}
]
```

The plain `mesh.bevel` command is outside this regression: it selects cavity
edges as well as the outer perimeter, and those concave/coplanar derived edges
remain a separate unsupported path.

The historical prefix digests below predate persisted object-mode selection.
Current verification metadata includes the persisted `selected_objects` field,
so its prefix and final digests are authoritative for the current schema.

## Baseline gate

Before the core solver fix, the first four prefixes are valid and deterministic:

- Prefix 1: 8 vertices, 12 edges, 6 faces, 12 triangles; digest
  `1afddf999a37b98635e3d2196893215e88f71d82eb4210ac62fc4663eb4d5ff5`.
- Prefix 2: the component scale changes positions only; digest
  `4ba0d8b7cc6d31fcc1699fb901f5982dc6fd4ef20705d89a8f69381ace65ad61`.
- Prefix 3: 12 vertices, 20 edges, 10 faces, 20 triangles; digest
  `7681bb948760b3af3aa0f032195242965b57e5db09451b20edb6f1a13e245dca`.
- Prefix 4: 16 vertices, 28 edges, 14 faces, 28 triangles; digest
  `afefa914acf18e73323d98e31e788169ddac0afc605ef2aecfa7a87eb4022be0`.

The pre-fix fifth command failed atomically with:

```text
invalid_mesh: invalid mesh: face 118 must be convex without collinear corners
```

The baseline expected-failure gate was exercised through Python, CLI, and MCP;
it checked that failure preserved the valid prefix and that its saved scene,
journal replay, and CPU pixels matched. The metadata retains that historical
failure under `failure`, while `expected_status: "passed"` and
`expected_final` now define the required result.

## Run the gate

The ordinary modeling verifier runs the three canonical fixtures and this
regression together:

```powershell
$env:PYTHONPATH = "python"
python tools/verify_modeling_workflows.py `
  --binary target/debug/ezee.exe `
  --output artifacts/modeling-workflows-verification `
  --overwrite
```

`verification.json` requires `regressions[0].status: "passed"`,
`expected_failure_gate: false`, and `reverse_order_gate: "passed"`. The
verifier executes all five commands and checks all five checkpoints through
independent Python, CLI, and MCP sessions. It also saves and reopens the final
project, replays its command journal, and compares the raw CPU pixels from
each result.

Generate the standalone review artifacts with:

```powershell
$env:PYTHONPATH = "python"
python examples/bevel_after_recess_model.py --binary target/debug/ezee.exe `
  --output artifacts/bevel-after-recess-model.ezee --overwrite
```

This writes the empty base, prefix-four recessed source, final project, command
journal, JSON report, and PNG. The five-command fixture itself contains no
material or rendering appendix. Its CPU render uses the saved default camera,
lighting, resolution, samples, and seed so the exact model digest remains
independent of a presentation setup.

## Frozen passing result

The final source and evaluated mesh both contain **72 vertices, 124 edges,
54 faces, 140 triangles**, and **0 boundary edges**. Source diagnostics report
valid editable/renderable geometry without local findings. The current required final
digest is:

```text
02352132044b92550c55ee0836f40c83b4b9632ea3b0ad1d2ed0e76ee6999235
```

That exact result is frozen as the fifth checkpoint and `expected_final` in
`examples/bevel-after-recess.metadata.json`. The five-command JSON bytes remain
unchanged from the original failure artifact.

The native smoke sibling writes `capture.bevel-after-recess.json`. Its report
must retain `native_os_input: false` until real OS input is captured, while
checking the canonical prefix-four digest, selected edge set, invalid drafts,
cancel, failed-save preservation, Apply, Undo/Redo, and save/reopen behavior.
Pass it to the verifier with `--bevel-after-recess-native-report
artifacts/native/capture.bevel-after-recess.json`.

## Human operation

Create the cube and use the Vertex picker to select all eight vertices before
typing the component scale. In Face mode select the top source face, type
**0.16** in Inset, Apply, then select the new cap and type **-0.08** in Extrude.
In Edge mode choose the twelve original perimeter entries in the Edge picker;
leave cavity edges unselected. Type **0.06**, **3**, and **0.5** in the Bevel
panel, inspect the preview, and Apply. Cancel must leave the prefix-four scene
unchanged. The native harness's scripted ID setup is labeled separately from
human viewport/Properties selection and injected egui key events.

Portable builds include `START_BEVEL_AFTER_RECESS_DEMO.cmd`. The `samples/`
folder contains the exact final model, prefix-four source, empty base,
command journal, and CPU reference PNG.

## Verification evidence

The core and independent release checks cover widths **0.02, 0.04, 0.06,
0.08** and every exposed segment count **1–16**, with profile **0.5**. All
64 combinations preserve the inner cavity vertices, faces, and UVs and pass
strict closed-topology checks. Comparing the signed volume to the same inset
rim without the recess removes exactly the rectangular cavity prism. The
reference retains the same top-corner valence and miter policy.

`artifacts/bevel-after-recess-release-verified/verification.json` records 50
cross-client checkpoint comparisons and 16 CPU image comparisons, with zero
differing pixels across 1,523,712 pixels. It includes the 12 original native
fixture/profile cases and four reverse-order cases. The independent geometry
record is `artifacts/bevel-after-recess-final-geometry.json`.

![Native rounded outer edges after inset and recess](images/bevel-after-recess-native.png)

![CPU regression render](images/bevel-after-recess-render.png)
