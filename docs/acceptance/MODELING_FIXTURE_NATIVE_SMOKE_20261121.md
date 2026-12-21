**Protocol update, 2026-12-08:** [Decision 0053](../decisions/0053-modeling-fixture-undo.md) settles the selection-history question raised below. Separately committed selections remain valid Undo entries. Identify them from history or observed selection, and verify the geometry checkpoints in reverse order. The three aligned native runs are still required. The following dated observations are retained as recorded.

## Release-build Max fixture follow-up — 2026-11-28

A fresh isolated release run used
`I:\EZEE_3D_builds\target-next\release\ezee-app.exe` (SHA-256
`84DC2FD8030C0A3F4A1E78C572057E14B4C9EC3F68F5D91C69DA950C845E347B`) with the
schema-supported Max settings file. The visible profile remained `3ds Max`.
Native Bevel, Extrude, Inset, and Loop Cut each displayed a preview and committed
in one run: **8/6 -> 16/10 -> 20/14 -> 24/18 -> 36/30**. Native Undo returned
the same run to **8/6**; the history panel showed selection-only checkpoints
between geometry checkpoints, and eight toolbar Undo clicks were observed.

The base project was saved, closed, reopened with the same release binary, and
inspected as revision **20**, digest
`b593959588d54cfdefc35800aefc56bf68693c462aa298ec2967b3d7174ffb82`, with
**8 vertices / 6 faces / 12 edges**. Evidence:
`artifacts/native-max-resume-20261128/release-max-fixture-evidence.json`.

The strict one-undo-per-operation wording remains an acceptance-policy decision:
selection-only entries are observable, reversible document state and are
recorded as intermediate checkpoints; the geometry checkpoints still return to
the captured base state. The all-profile row is therefore not checked yet.
# Native modeling fixture smoke — 2026-11-21

This is a bounded real-Windows observation against
`I:\EZEE_3D_builds\target-next\debug\ezee-app.exe`. It records the next
roadmap item without marking the complete-fixture checkbox complete: the three
profiles were exercised with native pointer/keyboard input, and valid Blender
modifier-chord routing is now evidenced. The remaining work is the strict
undo-history acceptance decision plus the exact all-profile acceptance decision.

## Maya clean replay

The editor was restarted before the run and the recovery copy was kept for
later. The status bar showed `Keymap: Maya`.

1. `F8` entered component mode and the top face was selected by pointer.
2. The fresh-cube bevel path was used first through the native operation panel.
   Apply changed the mesh from **8 vertices / 6 faces** to **16 vertices / 10
   faces**.
3. The top face was selected, then native Extrude and Inset were applied.
4. `F10` entered Edge mode. A quad-strip edge was selected by pointer and
   native Insert loop was applied. The final visible topology was **32
   vertices / 26 faces**.
5. Repeated native Undo returned the scene to **8 vertices / 6 faces**.

The Maya replay therefore proves a clean native pointer/keyboard path for the
four modeling operations when bevel is performed on a fresh convex cube edge.

## Blender observations

The profile menu switched to Blender and the status bar showed `Keymap:
Blender`. On a clean cube, native `E` opened Extrude and native `I` opened
Inset; both applied successfully. Native Insert loop opened and applied with a
single selected edge, changing **16/14** to **24/22** after the extrude/inset
stage.

The real Windows modifier chords are accepted when their modeling context is
valid. On a fresh cube in Edge mode with one visible edge selected, native
`Ctrl+R` opened the Loop Cut operation panel and native `Ctrl+B` opened the
Bevel selection operation panel; both previews were visible and left unapplied.
The earlier Rotate/Box Select observations came from object/face context where
Loop Cut is not a valid operation. In the completed same-run replay on the same
build, native Bevel was applied (`8/6` to `16/10`) on one visible convex edge,
the actual top face was selected, and native Extrude was applied (`16/10` to
`20/14`). Native Inset then opened with the default `0.20 m` amount and
committed successfully (`20/14` to `24/18`). A first loop-cut attempt on a
bevel side was rejected as a non-quad strip without mutation; selecting a lower
valid quad-strip edge opened Loop Cut, which committed one cut (`24/18` to
`36/30`). Four native Undo actions returned the same object to the original
`8/6` cube topology. The earlier inset error was therefore a selection-context
observation: the bevel strip face was invalid, while the top cap face is valid.
Full step evidence is recorded in
`artifacts/native-blender-fixture-current-20261121.json`.

## 3ds Max observations

The 3ds Max profile was replayed against the exact candidate build in isolated
fresh sessions. The status bar showed `Keymap: 3ds Max` throughout.

- Fresh run A: native Bevel on a convex cube edge changed the visible topology;
  native Extrude then changed the top face topology; native Inset also applied
  and produced a visible inner top boundary.
- Fresh run B: native Insert loop was opened on the base cube, a visible
  quad-strip edge was chosen by pointer, and the cut committed successfully,
  changing **8 vertices / 6 faces** to **12 vertices / 10 faces**. On that same
  run, native Extrude changed the mesh to **16 vertices / 14 faces**, native
  Inset changed it to **20 vertices / 18 faces**, and repeated native Undo
  returned the mesh to **8 vertices / 6 faces**.

A fresh same-run Max replay committed the requested ordering in one visible
session: **8/6 -> 16/10 -> 20/14 -> 24/18 -> 36/30** for Bevel, Extrude,
Inset, and Loop Cut. Native Undo then returned the same run to **8/6**;
selection-only history entries appeared between geometry checkpoints, so the run
remains partial only for the strict one-undo-per-operation policy. The exact
same-run evidence is recorded in
`artifacts/native-max-fixture-replay-20261121.json`.

## Input-dispatch finding

`tools/verify_native_os_input.py` accepts `b` and `i` key packets in its
supported Windows virtual-key table. The helper sends left-specific modifier
packets for traceability (`VK_LSHIFT`, `VK_LCONTROL`, `VK_LMENU`). The helper
contract suite passes **68 tests**. Valid-edge native semantic observations for
both `Ctrl+B` and `Ctrl+R` are recorded in
`docs/acceptance/MODIFIER_CHORD_NATIVE_SMOKE_20261121.md`.

## Result

- Maya clean fixture: **observed**, including undo back to the base cube.
- Blender fixture: **same-run pass observed**, with native Bevel, Extrude, Inset,
  Loop Cut, and four-step Undo returning to `8/6`; evidence is recorded in
  `artifacts/native-blender-fixture-current-20261121.json`.
- 3ds Max fixture: **same-run four-operation ordering observed**, with native
  Undo returning to `8/6`; selection-only history entries remain between
  geometry checkpoints, so the strict one-undo-per-operation policy is still
  open.
- Roadmap item **5.3 complete modeling fixture remains open**.

## Clean 3ds Max replay protocol

The remaining Max evidence is an undo-history acceptance issue. The fresh
sessions above are valid native observations, and the latest same-run replay
returns to the base state; the open decision is whether selection-only history
entries count as valid intermediate undo checkpoints.

Before starting, stop any existing `ezee-app.exe`, launch the exact candidate
under test, create or reset to the default cube, and confirm the status bar
reads `Keymap: 3ds Max`. Capture the initial topology/statistics and keep the
window at a stable size. Do not reuse a scene, recovery copy, or operation
panel draft from another profile.

Use this sequence, recording one observation after each Apply:

1. Enter component/face selection with the Max-compatible keyboard event and
   select one top face by native pointer input.
2. Return to a fresh convex cube edge selection and open the native Bevel
   operation. Set a small non-zero width, apply it, and record the topology
   change. Bevel must be first because inset or loop-boundary edges may be
   rejected by the guarded bevel validator.
3. Select the top face by pointer, open native Extrude, apply a small positive
   offset, and record the topology change.
4. Keep the resulting top face selected, open native Inset, apply a small
   non-zero thickness, and record the topology change.
5. Enter edge mode with the Max-compatible keyboard event, select a quad-strip
   edge by pointer, open native Insert Loop/Loop Cut, apply one cut, and record
   the topology change.
6. Issue native Undo until the original cube statistics return. Record the
   geometry checkpoints and any selection-only checkpoints so the acceptance
   review can apply the same history policy across all profiles.

The replay is sufficient for the Max row only when every operation produces a
visible preview or committed topology change, the four operation records are
bound to the same fresh-cube run, and undo returns to the captured base state.
If an operation is reached only through a synthetic egui event, a stale scene,
or a non-native command call, record it as partial evidence instead.

The full roadmap item remains open until the same clean-cube protocol is
captured for 3ds Max, Blender, and Maya and the acceptance protocol records
how selection-only history entries are treated. The current evidence is strong
native fixture coverage; it is not yet a final all-profile sign-off. Packet
delivery alone does not prove semantic shortcut acceptance: a chord that routes
to the unmodified key action remains a failed modifier-chord observation.












## Release-build Max preflight — 2026-11-28

A fresh `I:\EZEE_3D_builds\target-next\release\ezee-app.exe` session
(SHA-256 `84DC2FD8030C0A3F4A1E78C572057E14B4C9EC3F68F5D91C69DA950C845E347B`)
was launched with valid isolated settings and the `3ds Max` profile. The clean
project inspected as `8 vertices / 6 faces` with zero modifiers. A native Loop
Cut panel was opened, then Escape cancelled the unapplied draft and returned to
the clean viewport without committing topology. The app was closed cleanly.

This is a setup observation only. It does not claim a Max modeling pass. The
next run should continue from a fresh cube and record Bevel → Extrude → Inset →
Loop Cut, each visible Apply, then Undo checkpoints.
Evidence: `artifacts/native-max-resume-20261128/preflight-evidence.json`.

## Follow-up exact-build Max replay — 2026-11-21

A fresh native run on the retained target-next build completed the same-run
sequence **8/6 → 16/10 → 20/14 → 24/18 → 36/30** and then visibly returned to
**8/6** through the native Undo toolbar. The operation-history panel showed
selection-only checkpoints between some geometry undos, so the strict gate stays
open until the protocol either removes those selection entries or formally
accepts them as valid undo checkpoints. The run is recorded in
`artifacts/native-max-fixture-replay-20261121.json`.




















