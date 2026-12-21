# Modeling acceptance workflows

This guide is the human companion to the executable fixtures in
`examples/modeling-fixtures/`. They are plain JSON command arrays consumed by
the CLI, Python SDK, MCP adapter, and native smoke runner. Each checkpoint in
`metadata.json` freezes its digest and source/evaluated mesh statistics.

Headless command parity does not prove mouse, keyboard, or viewport focus
behavior. Native OS input remains a separate gate; the native smoke report
records whether input was injected through egui or came from the OS.

The verifier also runs the separately frozen five-command
[bevel-after-recess regression](MODELING_BEVEL_AFTER_RECESS.md). Its explicit
twelve-edge selection keeps the canonical bevel-first prop unchanged. Use
`--skip-regression` to run only the three original fixtures.

To practice just one step in the native editor, start with the [three editable project files](../examples/LEARNING_PROJECTS.md). Each opens directly before a documented edit.

## Run the scripted acceptance check

```powershell
$env:PYTHONPATH = "python"
python tools/verify_modeling_workflows.py `
  --binary target/debug/ezee.exe `
  --output artifacts/modeling-workflows-verification `
  --overwrite
```

The verifier reports chunk timings, checkpoint statistics, journal entry
counts, save/reopen parity, and raw CPU pixel differences. A successful
`verification.json` has `status: "passed"`, matching Python/CLI/MCP/replay
digests, and `differing_pixels: 0`.

To include native smoke evidence, add `--native-report
artifacts/native/capture.workflows.json`. The report must contain every
fixture/profile pair for 3ds Max, Blender, and Maya. `native_os_input: false`
is valid evidence of the scripted/native action path and leaves the OS-input
gate open.

The updated chair recipe passes 46 cross-client checkpoint comparisons and
12 raw CPU PNG comparisons (294,912 pixels, zero differences). Evidence is
recorded in `artifacts/chair-inset-bevel-verification/verification.json`.
The earlier release run and native smoke used the square-edged chair; their
40-checkpoint and 12-fixture/profile results remain historical evidence at
`artifacts/modeling-workflows-release-verified/verification.json` and
`artifacts/modeling-workflows-native.workflows.json`. A fresh native run must
use the updated fixture digest before claiming native acceptance of the seat.

![Earlier native workflow with the square-edged chair](images/modeling-workflows-native.png)

To generate packageable projects, source/base scenes, journals, and renders:

```powershell
python examples/modeling_workflows.py --binary target/debug/ezee.exe `
  --output artifacts/modeling-workflows-model.ezee --overwrite
```

The prefix creates `modeling-workflows-model-{id}.ezee`, `.png`,
`-{id}-source.ezee`, `-{id}-base.ezee`, and `-{id}.command-log.json` for each
of `beveled-prop`, `handle`, and `chair`, plus a JSON example report.

## Human setup and numeric controls

Open a generated **base** project to create the primitive yourself, or open a
generated **source** project to continue after primitive creation. EZEE's
ordinary startup scene and `ezee new` contain a default cube. Deleting it and
creating another object does not restart stable IDs, so use the empty base if
you need the exact machine IDs below.

The native Create Primitive panel exposes cylinder radius, depth, radial
segments, height segments, capped, and plane width, length, X/Y segments. In
component mode, select in the viewport or choose **Vertex N**, **Face N**, or
**Edge A/B** entries in Properties. The ID pickers use checkboxes and do not
accept a pasted list. IDs are object-local and change when topology changes.

Use an operation panel to enter each numeric value, inspect its preview, and
choose Apply. Test Cancel once before final Apply; Cancel must preserve the
committed scene. For a profile without a bound shortcut, use F3, Properties,
or the viewport context action and record that route. Native smoke counts
scripted selection/setup and injected key events separately.

## Exercise 1: beveled recessed prop

Create **Beveled recessed prop**, a cube of size **2.0**. In Vertex mode select
vertices **1–8** and component-scale them by **(1.4, 0.9, 0.35)** with zero
translation and rotation. This makes a **2.8 × 1.8 × 0.7 m** source while the
object transform remains identity. Return to Object mode and bevel all edges:
width **0.06**, segments **3**, profile **0.5**.

In Face mode select top descendant **378**, inset **0.16**, then select cap
**555** and extrude it by **-0.08**. Box-project UV0 at **1 tile per meter**.
Create **Prop Paint**, base color **(0.12, 0.32, 0.42, 1.0)**, metallic
**0.35**, roughness **0.28**, and assign it to object **1**. The finished mesh
has **80 vertices, 136 edges, 58 faces, 156 triangles**, and no boundary
edges.

The canonical recipe keeps its frozen bevel-first order. The separate
five-command regression now also rounds the twelve original convex outer
edges after inset and recess. Plain all-edge bevel would include cavity and
concave rims and remains outside that supported explicit selection.

## Exercise 2: hard-surface handle

Create a capped **Hard surface handle** cylinder with radius **0.35**, depth
**3.0**, **24** radial segments, and **2** height segments. Select edge **1–25**
and loop-cut at position **0.5**; repeat on edge **25–49** at **0.5**. Select
end caps **121** and **122**, inset each by **0.08**, then select resulting caps
**315** and **364** and extrude **individually** by **0.18** along their own
normals (custom direction disabled).

Return to Object mode and bevel all edges: width **0.025**, segments **1**,
profile **0.5**. Set rotation **(0, 90, 0)** degrees and translation
**(0, 0, 0.5)** with scale **(1, 1, 1)**. Create **Handle Metal**, base color
**(0.12, 0.16, 0.20, 1.0)**, metallic **0.70**, roughness **0.28**, and assign
it. The finished mesh has **984 vertices, 2,304 edges, 1,322 faces, 1,964
triangles**, and no boundary edges.

The two centered loop cuts add support rings; the inset and individual
extrusion form the axle shoulders. The final bevel is a flat machined chamfer.
Rounded all-edge bevel does not traverse the coplanar support-loop edges, and
rounded selected-end-rim bevels reject derived faces on this cylinder.

## Exercise 3: simple chair

Create a **2.0 × 2.0** **Simple chair** plane with X/Y segments **1**. Select
face **5**, extrude **0.18**, then select boundary edges **1–2, 2–4, 3–4,
1–3** and fill the hole with triangulation **off**. On edge **1–2**, perform
**2** loop cuts at slide **0.0**; on edge **1–3**, perform **2** more at slide
**0.0**.

Move each selected vertex group with rotation zero and scale one:

| Vertices | Component translation |
| --- | --- |
| 16, 18, 20, 22, 44, 45, 48, 49 | (-0.44666666, 0, 0) |
| 17, 19, 21, 23, 46, 47, 50, 51 | (0.44666666, 0, 0) |
| 36, 38, 40, 42, 44, 46, 48, 50 | (0, -0.44666666, 0) |
| 37, 39, 41, 43, 45, 47, 49, 51 | (0, 0.44666666, 0) |

These translations place rails at **±0.78 m**. Select faces **67, 69, 73, 75**
and use individual extrusion, distance **0.8**, direction **(0, 0, -1)**.
Select faces **58, 61, 64** and region-extrude upward **1.25** for the backrest.

Select central seat face **62** and inset **0.08**. Select its new cap **139**
and extrude **0.10** upward, with individual mode and custom direction off.
The raised seat's four top edges are **140–141, 141–142, 142–143, 140–143**.
In Edge mode select these edges and bevel width **0.025**, segments **3**,
profile **0.5**. This rounds the raised seat lip while retaining the legs,
backrest, and surrounding rails. Keep the explicit four-edge selection;
the fixture does not use an all-edge chair bevel.

Create **Chair Paint**, base color **(0.28, 0.12, 0.055, 1.0)**, metallic
**0.12**, roughness **0.58**, and assign it. The finished chair has **76
vertices, 148 edges, 74 faces, 148 triangles**, and no boundary edges.

The chair starts open and is closed explicitly with Fill Holes after its first
extrusion. It covers loops, component transforms, fill, region and individual
extrusion, inset, and a three-segment selected-edge bevel. The unselected legs,
backrest, and outer seat rails keep their square edges. The focused
`chair_inset_bevel` Rust test checks independent oriented edge incidence,
Euler characteristic, volume, preservation of support geometry/UVs, and
undo/redo of each added modeling operation. See
[Chair inset and bevel](MODELING_CHAIR_INSET_BEVEL.md) for checkpoints.

## Frozen render setup

For all three fixtures, use camera position **(4, -5, 3)**, target
**(0, 0, 0.1)**, up **(0, 0, 1)**, field of view **42°**, image size
**192 × 128**, samples **2**, maximum bounces **2**, and seed **42**. The
canonical settings leave the default environment and key light in place.
These small renders are fast deterministic references.

## Acceptance checklist

- [ ] Complete each exercise with typed numeric fields.
- [ ] Confirm bevel, inset, loop, and extrude previews before Apply.
- [ ] Cancel a preview and confirm the committed scene is unchanged.
- [ ] Undo and redo every modeling operation.
- [ ] Save, close, reopen, and confirm the final digest/materials.
- [ ] Render the saved scene and compare the fixture image.
- [ ] Repeat activation through 3ds Max, Blender, and Maya profiles where a
      native binding exists.
- [ ] Record native OS mouse/keyboard evidence separately from scripted setup
      and egui key-event evidence.

Compatibility profiles change activation bindings and labels; they do not
change numeric arguments or expected geometry. If a profile has no bound
shortcut, use its documented action catalog entry and record that no shortcut
event was claimed.

## Agent and journal workflows

Agents should read `metadata.json`, execute each JSON prefix, and compare its
digest plus source/evaluated statistics to that prefix's `expected` checkpoint.
Python users can call `Client.batch(commands)`; MCP users call `ezee_execute`
with inspected `project_id` and `expected_revision`. Inspect after each
checkpoint rather than guessing component IDs.

The command journal is an audit artifact, not a second fixture format. The
verifier saves it beside the projects, replays it into a fresh empty base with
`ezee replay`, and checks the final digest. Existing outputs are preserved
unless `--overwrite` is explicitly supplied.
