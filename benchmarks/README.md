# Interactive operation benchmarks

From the repo root, point the benchmark at an existing release CLI:

```powershell
python benchmarks/interactive_operations.py --binary .\ezee.exe --samples 5
```

Use `--output path.json` for a new report. Each sample starts a fresh headless document with the same [cube fixture](../tests/fixtures/interactive_operations.json). Only the named SDK call is timed; the interval includes transport, engine work until the response, and response decoding. Process startup, fixture creation, correctness checks, and waiting for render completion are outside those intervals.

| Measurement | Work performed and checked |
| --- | --- |
| `select_one_face` | Replace an empty face selection with one source face; inspect its committed ID. |
| `extrude_one_face` | Extrude 0.25 m; verify the new cap, 12 vertices and 10 faces, then undo back to the selected cube's content digest. |
| `evaluate_bevel_viewport` | Request evaluated geometry after adding a two-segment bevel. Verify more faces and unchanged source mesh. Includes returning the mesh, not just the kernel. |
| `render_job_ack` | Submit a 48 × 32, seeded render and receive its job ID. Check completion, dimensions and matching PNG hashes afterwards. This measures acknowledgment, not time to first pixel or entire render duration. |

The JSON retains individual samples, medians, and binary, fixture, harness and image hashes. These small-scene measurements describe one machine; they set no performance threshold. See [performance evidence](../docs/PERFORMANCE.md) for dense meshes and native observations. The [December 8 run](../artifacts/interactive-operations-20261208.json) used the existing Windows x64 release CLI.

## Full scene inspection

`python benchmarks/scene_inspection.py --binary path/to/ezee.exe --output inspection.json` times the full public `scene.inspect` RPC in a running headless session, including JSON transport and Python decoding. It uses the three modeling lessons, two lit starter scenes, and a generated 12-object assembly with 24,576 triangles. Thirty times per fixture it moves an object, inspects immediately, inspects again, checks the returned transform, revision and unchanged second response, then undoes the move and verifies the original content digest. Setup, edits and Undo are outside the timer. Results include raw samples and require **every** measured reply to stay below 200 ms to pass. Output paths must be fresh.

On the Windows 10 build 19045 reference host (Core i9-10980XE), the [December 8 release run](../artifacts/scene-inspection-20261208.json) recorded 360 responses. The five artist scenes peaked at **2.08 ms**. The assembly peaked at **97.08 ms**; its post-edit and repeated-read p95s were **91.82 ms** and **94.69 ms**. This measures inspection in a connected session. Startup, native redraw, larger scenes and slower hardware have separate budgets.
