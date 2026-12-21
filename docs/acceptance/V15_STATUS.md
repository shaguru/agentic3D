# V15 acceptance status

Date: 2026-11-01

V15 is the next acceptance and support-preparation pass after the verified V14
source/package integration. It is not a public-alpha release. One exact native
human/agent parity sequence is now evidenced; three-profile workflow, accessibility,
expert review, support, and publication gates remain open.

## What is bound

The native retry plan below remains bound to V14. V15 release binaries are
CLI SHA-256 `11968dd9551f5c272ded8e99c62d396fea6b0cfc2defd09ed9b76e226f8a2983`
and app SHA-256 `385dd3b9e5fb554e215079fa5e11ac200a3ed015813ba42212e6aafa6669d240`.
The final acceptance archive is
`artifacts/ezee-3d-0.1.0-dev-alpha-responsive-v15-acceptance-final-verified-20261101.zip`.
Its archive SHA-256 is
`db9346eb68252a43dd0b73ad878449d2755aa25511e81020ad8b3852d4102c83`.
Fresh-extraction authority is
`artifacts/verify alpha responsive-v15-acceptance-final-verified 20261101/verification.json`
(SHA-256 `7dc8cd3c933776ac328faa087436fb27c9cba0f6abfd6c44aefc71b2a4314383`).
The consolidated validation record is `artifacts/validation-v15-20261101.json`.

- Candidate: `ezee-3d-0.1.0-dev-alpha-responsive-v15-final-verified-20261101`
- Archive SHA-256: `db9346eb68252a43dd0b73ad878449d2755aa25511e81020ad8b3852d4102c83`
- CLI SHA-256: `11968dd9551f5c272ded8e99c62d396fea6b0cfc2defd09ed9b76e226f8a2983`
- Native app SHA-256: `385dd3b9e5fb554e215079fa5e11ac200a3ed015813ba42212e6aafa6669d240`
- Contract: schema 21, 92 commands, 51 native actions, 143 registry entries.
- Fresh extraction authority: `artifacts/verify alpha responsive-v15-acceptance-final-verified 20261101/verification.json`

The source package passed its recorded Rust, Python, package, schema, registry,
sample, and headless-contract checks. Those checks do not close native input,
screen-reader, expert, presentation-FPS, interactive-responsiveness, support,
or publication gates.

## V15 work completed or prepared

- [x] Extend the Windows-input helper to parse balanced modifier chords and to
  release accepted modifiers after a partial dispatch failure.
- [x] Add focused synthetic regression coverage for the helper. The current
  lane records 17 Python tests passing; this validates packet construction and
  conservative failure handling only.
- [x] Bind the keyboard-only retry plan to the V14 binary in
  `artifacts/native-keyboard-run-manifest-v15-20261101.json`.
- [x] Record the failed pre-input computer-use attempt in
  `artifacts/native-cua-attempt-v14-20261101.json`: capture timed out, only
  window chrome was exposed, activation failed, and no keyboard or pointer
  packet reached the editor.
- [x] Record the read-only V14 host/package preparation checks in
  `artifacts/v14-next-run-preparation-20261101/validation.json`.
- [x] Add exact typed state-hash reuse and validation provenance. Workspace
  validation passes 594 tests / 0 failed / 13 ignored; strict formatting and
  Clippy pass. Exact-release Python records 232 tests / 231 passed / 1 opt-in
  native skip.
- [x] Run the dense release fixture with topology, unselected positions,
  selection, digest, undo, and save/reopen preservation. Instrumented median
  is 142.9664 ms → 120.9598 ms; ordinary release median is 125.7964 ms. The
  100 ms target remains open.
- [x] Match V14 and V15 headless contracts under the unchanged version-2
  harness. These are repeatable fixture checks, not user-visible acceptance.
- [x] Run the scripted native probe on the final V15 app for default-cube and
  empty startup. Warm medians are 31.9722 ms / 32.6451 ms, Apply medians are
  827.0060 ms / 832.3906 ms, and Save medians are 1,295.9561 ms / 1,073.5393
  ms. Preservation checks pass; OS input, FPS, and qualified startup remain
  false.
- [x] Run the documented headless agent workflow and map its recovery results
  to the parity sequence in `V15_AGENT_PARITY_PREP.md`.
- [x] Complete one exact native human/agent draft-conflict sequence on the
  target-next release app: visible Extrude draft, read/dry-run, real `ui_busy`,
  human Apply, stale `revision_conflict`, fresh guarded commit, second-client
  undo/redo, and journal replay. Evidence: `artifacts/native-cua-resume-20261128b/final-evidence.json`.

## Open V15 gates

- [ ] Observe semantic Windows pointer/keyboard workflows in 3ds Max, Blender,
  and Maya profiles, including cancellation, failed-save recovery, reopen, and
  human/agent draft conflicts.
- [ ] Observe keyboard-only focus traversal and actual NVDA/Narrator names,
  roles, values, state changes, and status/error announcements.
- [ ] Complete ten-minute expert reviews for the three profiles and disposition
  blocker/high findings with exact-build retests.
- [ ] Measure pointer-to-visible-change latency, presented viewport FPS,
  interactive startup, committed edit latency, save responsiveness, and render
  progress at their user-visible boundaries.
- [ ] Decide minimum Windows/GPU/driver/memory requirements and supported
  backends from tested configurations. The current high-end host is reference
  evidence, not a minimum requirement.
- [ ] Publish issue/security contacts, update/rollback communication, and a
  versioned package decision only after the preceding evidence is reviewed.
- [ ] Keep Boolean coverage and sustained-fuzzing gates open until their own
  requirements have been met.

## Current gate record

```json
{
  "native_os_input_verified": false,
  "keyboard_only_workflow_verified": false,
  "native_screen_reader_verified": false,
  "expert_workflow_acceptance_complete": false,
  "presentation_fps_verified": false,
  "qualified_responsiveness_passed": false,
  "supported_platform_matrix_complete": false,
  "public_support_policy_finalized": false,
  "public_alpha_gates_complete": false
}
```

Use [the V14 next-run plan](V14_NEXT_RUN_PLAN.md) for the frozen-candidate
matrix and evidence sequence. A successful helper dispatch, synthetic UI test,
window screenshot, package extraction, or host inventory is not a semantic
acceptance result by itself.

## Target-next bounded keyboard observation — 2026-11-21

The target-next build now has a bounded native keyboard-only observation with
forward and reverse traversal, command-palette search/activation, primitive
cancellation, unchanged topology, and focus recovery. This does not promote
`keyboard_only_workflow_verified` because the full traversal, save/reopen,
modifier, three-profile, and screen-reader rows remain open. Evidence:
`artifacts/native-keyboard-traversal-target-next-20261121.json`.

## Three-profile bounded keyboard observation — 2026-11-21

The target-next build now has a bounded keyboard-only observation for 3ds Max,
Blender, and Maya. The `keyboard_only_workflow_verified` gate remains false
until the complete traversal and workflow rows are captured; the native
screen-reader gate remains false because no NVDA or Narrator output was
observed. Evidence:
`artifacts/native-keyboard-traversal-three-profiles-target-next-20261121.json`.

## Native keyboard workflow extension — 2026-11-21

- [x] Extend bounded exact-build keyboard evidence through the main focus cycle,
  project save/reopen, failed-save recovery, and modifier-stack navigation on
  the 3ds Max profile. The evidence artifact is
  `artifacts/native-keyboard-workflow-target-next-20261121.json`.
- [ ] Complete the full three-profile keyboard-only workflow, including stable
  render feedback and agent/human draft-conflict handling.
- [ ] Observe actual NVDA or Narrator names, roles, values, state changes, and
  status/error announcements.

## Three-profile keyboard workflow extension — 2026-11-21

- [x] Extend bounded native keyboard evidence to 3ds Max, Blender, and Maya:
  profile selection, F3 Create search, cancellation, and keyboard save/reopen
  are recorded for the target-next build.
- [x] Verify the three profile project files end cleanly with the canonical cube
  (`8 vertices / 6 faces`) and zero modifiers.
- [ ] Complete the full three-profile modifier edit/undo and render-feedback
  protocol, then observe actual NVDA/Narrator output and human-agent draft
  conflicts.

## Native render feedback — 2026-11-21

- [x] Capture stable exact-build native PNG render feedback, including a
  visible progress state, successful completion, output path, and output hash.
- [ ] Complete the broader performance/support matrix: viewport FPS, pointer
  latency, edit latency, save responsiveness, additional render cases, and
  minimum supported hardware/backend decisions.


## Corrected native performance probe — 2026-11-21

- [x] Fix the opt-in native performance probe to wait for asynchronous PNG
  completion and validate the published render output.
- [x] Run fresh target-next debug and release measurements with exact binary
  identity and isolated settings. The release report records 733.3838 ms first
  viewport completion, 45.9420 ms median Apply viewport completion, 116.5565 ms
  median Save viewport completion, and 12.8585 ms median small-render viewport
  completion.
- [ ] Measure compositor presentation FPS, pointer-to-visible-change latency,
  minimum supported hardware, and the complete support policy.

## Screen-reader host attempt — 2026-11-21

- [x] Record the target-next host's bounded screen-reader capability result:
  Narrator installed, NVDA unavailable, and no speech channel observed.
- [ ] Obtain actual NVDA or Narrator utterances for names, roles, values, focus
  changes, and status/error announcements on the native workflow.

## Reference host inventory — 2026-11-21

- [x] Record the exact Windows, CPU, memory, GPU, driver, and Vulkan reference
  configuration used for the target-next benchmark reports.
- [ ] Decide minimum supported Windows/GPU/driver/memory configurations and
  supported rendering backends from tested configurations.

## Native bridge draft conflict — 2026-11-28

- [x] Verify live bridge `ui_busy` behavior against the exact target-next
  release app; reads and dry-runs remain available during a pending draft.
- [x] Complete one human-operated native draft conflict sequence with visible
  Extrude Apply, stale-revision recovery, undo/redo, and journal replay.
- [ ] Repeat the semantic workflow for the 3ds Max, Blender, and Maya profiles
  and complete the remaining native input/accessibility gates.

The compact run record is
`artifacts/native-cua-resume-20261128b/final-evidence.json`.
