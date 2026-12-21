## Desktop test queue

**December 12, 2026 checkpoint: 792 of 955 roadmap items checked (82.9%); 163 open.** This count includes only the platform, CI build, learning-project, and rolled-rim items backed by current source or recorded acceptance evidence. Human input, screen-reader, expert-review, broad Boolean qualification, performance targets, and public-alpha publication remain open.

The locked workspace test run completed successfully against the shared
`I:/EZEE_3D_builds/target-next` cache, including the CLI, native app, and core
integration suites. Formatting, strict Clippy, generated API parity, docs
links, learning-project reproduction, and the full Python suite remain green
at this checkpoint.

**Desktop testing preference:** Continue source work, CLI/Python checks and offscreen tests while the workstation is in use. Queue anything that launches a visible editor, sends native input, records the screen, or needs a screen reader. Run that batch only when the user explicitly makes the desktop available; do not start it on a timer.

Next desktop batch, in order:

1. Record the five-minute artist walkthrough using the [four-tool recipe](MODELING_BASICS.md); note where selection, preview, or Undo slows the workflow.
2. Check exact numeric input across the three presets using the [same-build matrix](acceptance/PROFILE_MODELING_MATRIX_20261208.md). Keep the existing functional result.
3. When testing a build with the named Save path field, check keyboard navigation and reader speech in the unsaved-changes dialog. The [existing release's save and recovery behavior](acceptance/NATIVE_DOCUMENT_GUARDS_20261208.md) already passed.
4. On a build containing **Roll boundary edge…**, select one plane edge, preview both sides, Cancel, then Apply with four segments. Check the selected lip, Undo and Redo. The retained release predates the tool.

## December 11, 2026 — rolled sheet edge

The [single-polygon rim](MODELING_BEVEL_BOUNDARY.md#roll-a-single-sheet-edge) passed six Rust geometry tests and two offscreen panel tests. Python verified dry-run parity, Undo/Redo, save/reopen, journal replay, and the same result over MCP. All 121 generated scene commands passed the registry contract. The full Python suite passed (421 passed, 2 skipped) against the debug CLI. Multi-face borders and joined corners remain open; no roadmap box was closed for this narrower feature.

The three editable learning projects are now a completed roadmap item. The
local checker reopened `lesson-beveled-prop.ezee`, `lesson-handle.ezee`, and
`lesson-chair.ezee`, solved their documented edits, and reproduced 76/54,
216/194, and 48/46 vertex/face counts respectively. The same command runs in
CI; it does not modify the supplied lesson files.

## December 9, 2026 — Windows saves, render startup and viewport checks

**789 of 955 roadmap items checked (82.6%); 166 open.** The [Windows document-safety run](acceptance/NATIVE_DOCUMENT_GUARDS_20261208.md) passed on the same release used for the three-preset modeling fixture. Cancel and failed Save preserved the dirty document and journal; correcting the path saved it and opened the queued project. Discard left the destination file unchanged. The subsequent source change names the modal path field for accessibility; native reader speech remains unverified.

The source now returns a queued render receipt with the snapshot camera, sample count and zero progress before the worker starts. The native panel's zero-row test, nine Rust render protocol tests, and the [three GPU pixel checks](acceptance/RENDER_AND_VIEWPORT_20261209.md) passed. The Boolean cycle regression verified that only the actual loop appears in the error. The [sheet-rim workflow](MODELING_BEVEL_BOUNDARY.md#a-rounded-rim-on-a-sheet-with-thickness) passed with the retained release; a direct bevel of a one-face edge remains open.

CI now collects function-style Python cases alongside unittest classes. Against the refreshed debug CLI, **419 passed, 2 opt-in skips**; log: `I:\TEMP\ezee-python-all-20261209.log`. Strict workspace Clippy, formatting, generated API/reference checks and documentation checks passed. No new release binary or package was created. The earlier Rust and Python totals below describe their dated runs. The first vertical slice still needs an inspected five-minute demo; external artist review is a separate gate.

## Wind-down checkpoint — December 8, 2026

**779 of 955 roadmap items checked (81.6%); 176 open.** This is a checklist count, not an estimate of remaining engineering effort. The retained Windows editor passed the [three-preset modeling and Undo fixture](acceptance/PROFILE_MODELING_MATRIX_20261208.md). Use `I:\EZEE_3D_builds\target-next\release\ezee-app.exe` to try it; safe mode is newer than this executable.

The [local Rust quality run](../artifacts/quality-resumed-20261208.json) passed formatting, strict Clippy and 1,423 tests (29 ignored). The focused Boolean cycle test also passed. The initial Python suite exposed a polling timeout in the asynchronous render test; the test now waits for the terminal job state under a ten-second deadline. It passed in isolation and in the full headless Python rerun: 378 passed, 2 opt-in tests skipped, 0 failed. Rerun log: `I:\TEMP\ezee-sdk-ci-20261208-after-render-wait.log`.

**Resume here:** run the [Windows document-safety fixture](acceptance/NATIVE_DOCUMENT_GUARDS_20261208.md) when the editor can keep foreground focus. Its disposable project preflight passed; the native run stopped before sending any input, so confirmation, Cancel and failed Save remain unverified. Reuse the existing I: build cache.

## Same-build native modeling, recovery and learning tools - 2026-12-08

The [native matrix](acceptance/PROFILE_MODELING_MATRIX_20261208.md) passed the four-tool functional fixture on the same retained release for Max, Blender and Maya. All three preserved the committed scene during preview, applied all four tools, and restored the exact original cube and selection in seven native Undo steps. The early numeric-entry driver committed slightly different floating-point inset distances across presets; the resulting counts agree but final mesh digests differ. The stricter runner now requires the reference digest. Exact three-preset numeric parity, document-safety OS checks, screen-reader use and expert workflow reviews remain separate gates.

The [four-tool guide](MODELING_BASICS.md) reproduces four native edit digests via Python and reopens the CLI result. The [offline action search](ACTION_SEARCH.html) covers all 59 registered actions and four shipped presets; Edge filtering and keyboard checks passed. The [three practice files](../examples/LEARNING_PROJECTS.md) reopen and solve against their frozen checkpoints. Their sources and CI check are present locally; the new repository has no initial commit. The [model-to-render walkthrough](MODEL_TO_RENDER.md) and [troubleshooting guide](TROUBLESHOOTING.md) cover the rest of the artist path. The material example and CPU render at frame 24 were exercised.

[Safe mode](SAFE_MODE.md) is implemented and tested in source; the retained editor predates it. The optional [support summary](SUPPORT_POLICY.md) passed a real missing-asset/private-name test and rejection of unknown labels. All 360 [ordinary scene inspection measurements](../benchmarks/README.md#full-scene-inspection) returned under the 200 ms reference budget, including after edits. The modifier taxonomy audit passed for all nine types and all 14 commands. The project UUID and batch transaction contract was also verified directly against the release.

## Pause checkpoint - 2026-12-08

Roadmap: 770 of 955 items checked (80.6%). The existing Windows editor is `I:\EZEE_3D_builds\target-next\release\ezee-app.exe` (SHA-256 `6BE807A4F4C2E3818004BA4149FEEDD8B64A1141F6DAC0D71B978B42094B58B2`). Reuse it for the next native input session. The two earlier evidenced binaries are preserved in `I:\EZEE_3D_builds\retained-native-20261128`.

The [four-tool cube recipe](../examples/four-tool-cube.json) matched the four native Blender geometry checkpoints, ending at 40 vertices and 34 faces. The artist walkthrough is still open. Two [CLI subprocess tests](../crates/ezee-cli/tests/exit_status.rs) passed for validation, missing assets, render write failure and unsupported schema; workspace formatting passed. The CLI fix was verified against source and has not been confirmed in the retained release candidate.

Resume by finishing the native evidence checker and exercising Bevel, Extrude, Inset, Loop Cut and Undo on the same editor build under the 3ds Max, Blender and Maya presets. The same-build three-preset gate remains open.

## Render regressions, starter scenes and modeling acceptance — 2026-12-08

Open either of the two [starter scenes](../assets/samples/README.md) in the existing editor. The public SDK regenerated both, reopened them with matching content digests, and rendered their previews. The twist fixture also verified distinct evaluated meshes at frames 0 and 24. The fixed-reference render regression in `crates/ezee-core/tests/render.rs` passed, including rejection of a deliberately shifted camera.

The [four-operation benchmark](../benchmarks/README.md) records five samples on the retained release CLI; it measures SDK operations and async render submission, not viewport input latency. [Decision 0053](decisions/0053-modeling-fixture-undo.md) resolves the selection-history rule. Same-build Blender and Maya native fixture evidence and the other public-alpha gates remain open.

## Release-build 3ds Max modeling fixture — 2026-11-28

A fresh isolated run against `I:\EZEE_3D_builds\target-next\release\ezee-app.exe`
(SHA-256 `84DC2FD8030C0A3F4A1E78C572057E14B4C9EC3F68F5D91C69DA950C845E347B`)
completed the requested native 3ds Max sequence in one visible session. The
profile selector and status bar showed `3ds Max`, and the saved project used the
schema-supported settings file at
`artifacts/native-max-resume-20261128/settings.json`.

Observed committed topology checkpoints were **8/6 -> 16/10 -> 20/14 ->
24/18 -> 36/30** for Bevel, Extrude, Inset, and Loop Cut. Native toolbar Undo
returned the same run to **8/6**. Eight Undo clicks were needed because the
operation history retained selection-only entries between geometry changes. The
history panel showed the redo order `Bevel Edges`, `Select Faces`, `Extrude`,
`Inset`, `Select Edges`, `Select Edges`, `Select Edges`, `Loop Cut`.

After returning to the base cube, the project was saved, closed, reopened with
the same release binary and settings, and inspected as revision **20**, digest
`b593959588d54cfdefc35800aefc56bf68693c462aa298ec2967b3d7174ffb82`, with
**8 vertices / 6 faces / 12 edges**. The release-run evidence is recorded in
`artifacts/native-max-resume-20261128/release-max-fixture-evidence.json`.

This closes the release-build execution gap for the Max fixture. The all-profile
modeling gate remains open until the acceptance record consolidates Blender and
Maya on the retained build and explicitly adopts the selection-history policy.
## 3ds Max exact-build preflight — 2026-11-28

A fresh release-build Max session was started with valid isolated settings and
profile `3ds Max`. The clean project inspected as `8 vertices / 6 faces` with
zero modifiers. A native Loop Cut panel was opened on the current scene, then
Escape cancelled the pending draft and returned to the clean viewport without a
committed topology change. The session was closed cleanly.

This is preflight evidence only; it does not close the strict Max fixture row.
The required next run remains a fresh same-run Bevel → Extrude → Inset → Loop
Cut sequence with visible Apply and Undo checkpoints. Evidence:
`artifacts/native-max-resume-20261128/preflight-evidence.json`.

## Native human/agent parity sequence completed — 2026-11-28

One exact target-next release app and one attached bridge completed the ordered native
parity sequence: a visible human Extrude draft was readable by the agent, agent
dry-run preserved the committed state, an agent write returned real `ui_busy`, the
human Apply advanced the document, the stale agent guard returned
`revision_conflict`, a fresh guarded rename committed, a second client performed
undo/redo, and the 16-entry command journal replayed into a separate project.
The native final state and replay final state both ended at revision `22` with
digest `63f5aa3754f1fe19effbb54e922b6707ca7c6dc07ab6b014e686b9220455b281`.

Compact evidence: `artifacts/native-cua-resume-20261128b/final-evidence.json`.
The replay-equivalent final project is
`artifacts/native-cua-resume-20261128b/replayed.ezee`; the native process had
already closed when the wind-down pass began, so no second in-memory save was
possible. The unsupported `keyboard_profile` field in the run's `settings.json`
was recorded as a warning; it did not affect this modeling/parity result.

The literal roadmap is now **754/955 checked (78.95%)**. This closes the one-run
native human/agent parity row only. Three-profile semantic acceptance, screen-reader
observation, expert review, support requirements, and publication remain open.

## Asynchronous native performance probe — 2026-11-21

The opt-in native performance probe was corrected to wait for the asynchronous
PNG render worker instead of checking for the output in the same frame that
starts it. The existing target-next debug and release binaries were rebuilt in
place and both fresh reports completed successfully.

The release report records first viewport completion at **733.3838 ms**, dense
warm viewport updates at **3.0230 ms p95**, numeric preview at **12.5329 ms
median viewport-complete**, object Apply at **45.9420 ms median**, native Save at
**116.5565 ms median**, and the small native render stage at **12.8585 ms
median viewport-complete**. The release process exited in **2616.8 ms**. These
are native app/update and viewport-device boundaries; presentation FPS and OS
input latency remain explicitly unclaimed.

Evidence:
`artifacts/native-performance-target-next-fixed-20261121.json` and
`artifacts/native-performance-target-next-release-fixed-20261121.json`.
The code change is in `crates/ezee-app/src/native_performance.rs`;
`cargo test -p ezee-app` passes **470 passed / 24 ignored**.


## Blender same-run modeling fixture — 2026-11-21

Against `I:\EZEE_3D_builds\target-next\debug\ezee-app.exe` (SHA-256
`f2da6451daebdcb2e6856673f2d28a7f5caf973bbc6ace53f58b53d69e7d59e2`), the
Blender profile completed a native same-run Bevel → Extrude → Inset → Loop Cut
replay. Topology checkpoints were `8/6` → `16/10` → `20/14` → `24/18` →
`36/30`; four native Undo actions returned the same cube to `8/6`. The
initial inset failure was traced to selecting a bevel strip face; selecting the
actual top cap made the default `0.20 m` inset valid. Evidence:
`artifacts/native-blender-fixture-current-20261121.json`.


## 3ds Max same-run ordering update — 2026-11-21

Against the retained build `I:\EZEE_3D_builds\target-next\debug\ezee-app.exe`
(SHA-256 `f2da6451daebdcb2e6856673f2d28a7f5caf973bbc6ace53f58b53d69e7d59e2`),
the 3ds Max profile now has one native same-run ordering replay for Bevel →
Extrude → Inset → Loop Cut. Visible topology checkpoints were `8/6` → `16/10`
→ `20/14` → `24/18` → `36/30`. One slow native Undo returned to `24/18`.
Computer Use was stopped by the physical Escape key before the remaining three
Undo checkpoints could be observed, so the fixture remains partial until the
same run visibly returns to `8/6`. Evidence is recorded in
`artifacts/native-max-fixture-current-20261121.json`.

The source change from the bevel-after-recess regression pass is covered by the
current test suites: `cargo test -p ezee-core --lib` passes **151/151** and
`cargo test -p ezee-app` passes **470/470** with 24 ignored.

The roadmap remains **749/951 checked (78.76%)**. Because the latest native Max
run now proves the full four-operation ordering in one session, the dependable
public-alpha estimate is approximately **71%**, still below the literal count
because exact-build native undo, screen-reader observation, expert reviews,
performance/support measurements, and publication remain open.

## Rebuilt target-next parity and regression closure — 2026-11-21

The authoritative target-next build was rebuilt with:

```text
cargo build --target-dir I:\EZEE_3D_builds\target-next -p ezee -p ezee-app
```

The rebuilt CLI is `I:\EZEE_3D_builds\target-next\debug\ezee.exe` (SHA-256
`E017ABC19E7D7A90BEEAB67C736BD33DCB883047CB7D29A0A19229F3B8896752`). Its
native UI companion is `ezee-app.exe` (SHA-256
`F2DA6451DAEBDCB2E6856673F2D28A7F5CAF973BBC6ACE53F58B53D69E7D59E2`). The
public registry now reports **120 scene commands, 59 native actions, and 179
total entries**. Generated Python/CLI/MCP surfaces were regenerated and the
`--check` parity check passes.

The frozen `bevel-after-recess` regression metadata was updated for the current
canonical digest behavior at commands 2–5. The fixture source and topology
statistics are unchanged; the current checkpoint sequence is:

```text
046b8fc2d5ca957b59e2af4b4794f7af5cdd0f2029aeca74f3756b5b22f39cdc
b83b0fb1eb23fb53bf07495024d3f8673d2bad7a8af047fcb1b6e1fe9a47ba10
f62bf2a7a875ec8e95631f1d08948bb0de70520b2f29ef045e8dda22dd4ae803
4a64006b2bbc92cd45d88ce63f60c5742e9afa5d61ac3a11cf10101284710928
14d0a987e6b2f660f95ec3df8a37deb3a7140de9ad9414a27b1d1e084326e7c3
```

Validation is green:

- `python -m unittest discover -s python/tests -p "test_*.py"` — **378 passed, 2 skipped**.
- `cargo test -p ezee-core --lib` — **151 passed**.
- `cargo test -p ezee-app` — **470 passed, 24 ignored**.

The roadmap remains **749/951 checked (78.76%)**. The practical public-alpha
estimate remains approximately **71%** because the remaining work is dominated
by native Windows Undo completion, exact-build keyboard and screen-reader
acceptance, expert workflow reviews, performance/support measurements, and
versioned publication.

The full modeling workflow verifier was rerun after the metadata refresh and now reports `status: passed`: **3 canonical fixtures**, **46 checkpoint comparisons**, **10 regression checkpoint comparisons**, **16 CPU pixel comparisons**, **1,523,712 pixels compared**, and **0 differing pixels**. Native OS input remains intentionally open in that report because this verifier uses the agent/CLI/MCP paths; native Windows evidence is tracked separately in the acceptance fixtures.

## 3ds Max native replay follow-up — 2026-11-21

A fresh exact-build native run completed the full visible operation sequence in
one session: **8/6 → 16/10 → 20/14 → 24/18 → 36/30** for Bevel, Extrude,
Inset, and Loop Cut. Native toolbar Undo then visibly returned the same run to
**24/18 → 20/14 → 16/10 → 8/6**. The operation-history panel exposed
selection-only checkpoints (`mesh.select_edges` and
`selection.modify_components`) between geometry undos, so this is recorded as
stronger partial evidence rather than closing the strict one-undo-per-operation
gate. Evidence: `artifacts/native-max-fixture-replay-20261121.json`.

## Exact-build keyboard-only slice — 2026-11-21

Against the target-next native app (`ezee-app.exe`, SHA-256
`f2da6451daebdcb2e6856673f2d28a7f5caf973bbc6ace53f58b53d69e7d59e2`), a
bounded native keyboard pass now records forward Tab traversal through the
toolbar, profile selector, workspace selector, project path, and Save control;
reverse Shift+Tab movement; F3 command search; typed `Create` filtering; Enter
activation of the Create primitive action; Escape cancellation with the cube
unchanged at **8 vertices / 6 faces**; and focus recovery to the Create opener.
This is a keyboard-only bounded pass, not a screen-reader pass. Evidence:
`artifacts/native-keyboard-traversal-target-next-20261121.json`.

## Three-profile keyboard-only follow-up — 2026-11-21

The same target-next build now has bounded native keyboard evidence for all
three compatibility profiles. 3ds Max, Blender, and Maya each exposed the
same initial toolbar traversal; each opened F3 command search, accepted typed
`Create`, activated the named Create primitive action, exposed the Primitive
name field, and cancelled without changing the cube. The full traversal,
save/reopen, modifier, render-feedback, and human-agent conflict rows remain
open, as does actual NVDA/Narrator observation. Evidence:
`artifacts/native-keyboard-traversal-three-profiles-target-next-20261121.json`.

## Native keyboard workflow extension — 2026-11-21

The exact `target-next` Windows build now has a broader bounded keyboard-only
workflow observation for the 3ds Max profile. Forward Tab traversal reached the
main toolbar, profile and project controls, viewport snapping and display,
object transforms, polygon tools, modifier/material controls, timeline, and
keyframe editor before returning to the start of the focus cycle. The run also
opened F3 command search, activated Create primitive, cancelled with Escape,
and recovered focus with the cube unchanged at `8 vertices / 6 faces`.

The same run saved a project to
`artifacts/native-keyboard-workflow-target-next-20261121.ezee`, reopened it,
observed `Project opened`, and verified the cube remained `8 vertices / 6
faces`. An invalid save path produced the expected structured I/O failure and
a subsequent valid save recovered cleanly. Modifier navigation opened the
Add modifier menu, added `Bevel (#1)`, traversed its Width, Boundary mode,
profile, and Segments controls, and restored the clean cube with the native
Undo control. Evidence: `artifacts/native-keyboard-workflow-target-next-20261121.json`.

This strengthens the bounded native keyboard evidence but does not close the
full keyboard-only gate: complete cross-profile workflow coverage, actual
NVDA/Narrator output, and stable render-progress feedback remain open.

## Three-profile keyboard workflow extension — 2026-11-21

The same exact `target-next` build now has bounded keyboard workflow evidence
for all three compatibility profiles. 3ds Max, Blender, and Maya were each
selected through the native profile control; each opened F3 command search,
activated Create primitive, and cancelled without changing the cube. Blender
and Maya also completed keyboard save/reopen passes with `Saved` and `Project
opened` status observations. The Blender run opened the modifier menu and
exposed the Bevel Width, Boundary mode, profile, and Segments controls. Maya
was switched into Object mode, where the modifier stack and Bevel controls were
visible; the canonical clean file was reopened before ending the run.

The three profile project files were normalized to the canonical clean cube
fixture and verified to contain zero modifiers, `8 vertices / 6 faces`, and no
unsaved changes. Evidence: `artifacts/native-keyboard-workflow-three-profiles-target-next-20261121.json`.

This remains bounded evidence. Actual NVDA/Narrator output, stable render
feedback, a full three-profile modifier edit/undo protocol, human-agent draft
conflict handling, and the complete public-alpha gate remain open.

## Native render feedback — 2026-11-21

The exact target-next native app now has a stable user-visible PNG render
observation in the Maya profile. The Render PNG action showed
`Rendering frame 0: 640x480, 8 samples`, exposed a progress bar at `247/480`
rows (`51%`, Tracing), and completed with `Render ready` while writing
`artifacts/native-keyboard-workflow-target-next-20261121.png`. A timed repeat
completed in `2898 ms`; the output is 38,755 bytes with SHA-256
`116F51737249225B781BA5782647B34F4CB0E8364E54A25A5C3ED65C0354B06D`.
Evidence: `artifacts/native-render-feedback-target-next-20261121.json`.

This closes a bounded render-feedback observation for the exact build. It does
not close the broader performance gate, which still needs reference-machine
measurements for viewport FPS, input latency, edit latency, save responsiveness,
and additional render cases.

## Screen-reader host attempt — 2026-11-21

A bounded Windows Narrator attempt was made against the target-next acceptance
line. Narrator is installed at `C:\Windows\System32\Narrator.exe`; NVDA is not
installed. The only exposed UI was Narrator's startup dialog, which stated that
touch input was unavailable and that keyboard/mouse could continue. No Narrator
utterances, names, roles, values, focus announcements, or status/error speech
were observable through the available capture channel. After dismissal, the
Narrator window disappeared from the targetable inventory. Evidence is recorded
as `no-speech` in
`artifacts/native-screen-reader-attempt-target-next-20261121.json`.

This is a host limitation record, not screen-reader acceptance. The native
screen-reader gate remains open.

## Reference host inventory — 2026-11-21

The measured target-next performance reports are now bound to an explicit
reference host: Windows 10 Pro 64-bit build 19045, Intel i9-10980XE (18 cores /
36 logical processors), 63.71 GB RAM, NVIDIA GeForce RTX 3090 Ti, NVIDIA driver
572.47, and Vulkan. WMI reports the same GPU as driver `32.0.15.7247`; two Meta
Virtual Monitor devices are also present. Evidence:
`artifacts/reference-host-inventory-target-next-20261121.json`.

This is reference evidence only. It does not promote a minimum supported
configuration or close the support-policy gate.

## Native bridge draft-conflict evidence — 2026-11-21

The rebuilt target-next release app now passes the opt-in real native bridge
conflict test. While a live native draft was pending, committed agent and MCP
writes returned structured `ui_busy`; reads and dry-runs succeeded, and the
committed digest stayed unchanged. The exact release app hash is
`84DC2FD8030C0A3F4A1E78C572057E14B4C9EC3F68F5D91C69DA950C845E347B`.
Evidence: `artifacts/native-agent-draft-conflict-bridge-target-next-20261121.json`.

This closes a bridge-level parity gap. It is still agent-driven native action
evidence, not human pointer/keyboard acceptance, screen-reader speech, or
expert workflow review.

## Archived integration records

The October 31, 2026 integration records now live in the changelog. Earlier
release and accessibility reports link to the entries below.

<a id="v13-source-integration--2026-10-31"></a>
[V13 source integration, October 31, 2026](../CHANGELOG.md#v13-source-integration--2026-10-31)

<a id="v12-source-integration--2026-10-31"></a>
[V12 source integration, October 31, 2026](../CHANGELOG.md#v12-source-integration--2026-10-31)

<a id="v11b-source-integration--2026-10-31"></a>
[V11b source integration, October 31, 2026](../CHANGELOG.md#v11b-source-integration--2026-10-31)

<a id="v11-source-integration--2026-10-31"></a>
[V11 source integration, October 31, 2026](../CHANGELOG.md#v11-source-integration--2026-10-31)

<a id="v10-source-integration--2026-10-31"></a>
[V10 source integration, October 31, 2026](../CHANGELOG.md#v10-source-integration--2026-10-31)
