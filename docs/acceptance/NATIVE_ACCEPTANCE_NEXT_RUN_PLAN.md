# Next native acceptance run

Prepared 2026-11-04. Status: **ready for a bounded observation retry; full
native acceptance remains open**. This plan complements the historical V14/V15
records rather than assigning their results to a later binary.

The current inventory and artifact checks are in
[`native-os-input-acceptance-audit-20261104.json`](../../artifacts/native-os-input-acceptance-audit-20261104.json).
The empty run template is
[`NATIVE_ACCEPTANCE_NEXT_RUN_MANIFEST.json`](NATIVE_ACCEPTANCE_NEXT_RUN_MANIFEST.json).
No UI capture, activation, keyboard, pointer, or screen-reader action was
performed for this review.

## What the retained evidence establishes

| Evidence | Established result | Remaining boundary |
| --- | --- | --- |
| `native-cua-attempt-v15-final-20261101.json` | Activation failed; capture timed out; the accessibility query exposed window chrome only. No packet was delivered. | No editor workflow or screen-reader result was observed. The record is bound to the historical V15 app. |
| `native-os-input-next-20261101.json` | The discovered editor was visible and foreground during the no-input preflight. | Discovery and foreground state do not establish usable controls or pixels. |
| `native-os-input-dispatch-next-20261101.json` | A separate isolated process accepted one `Esc` chord. | Seven semantic steps remain `not-run`; that process predates the later accessibility rebuild. |
| `BOOLEAN_UI_ACCESSIBILITY.md` | Focused egui/AccessKit tests cover named Boolean controls and keyboard traversal. | These tests do not establish that Windows UIA, NVDA, or Narrator exposed or spoke the controls. |
| `native-semantic-hardening-20261104.json` | The annotation contract passes 32 mocked tests and Python compilation. | No real input or visible semantics were tested by that run. |

The old capture failure does not identify its cause: it could involve the
capture/provider path, desktop configuration, or app behavior. Likewise,
window-chrome-only output cannot establish whether a current screen-reader
session receives the newer AccessKit tree. Fresh observations are required.

## 1. Freeze a candidate before the next input run

The audit found different binaries in `target/release` and the workspace root.
The recorded release app hash is
`3ed572aefc6a13690fe22a086db7e7139d14e492a950e60444e3a01112a4029a`;
the recorded release CLI hash is
`7d93d8cb280aea6e6a2828206e162714140347273044e88ab65e4dcb37d38cab`.
These are inventory observations, not a frozen acceptance package. Builds in
another lane may replace them. Root copies retain the older November 1 hashes.

1. Select one extracted, immutable candidate directory after integration.
2. Record its two executable hashes, package hash, registry/compatibility
   output, helper source hash, SDK source identity, and the UTC start time.
3. Repeat the executable hash check immediately before and after the run.
   Any changed executable requires a fresh run record.
4. Record monitor layout, display scaling, keyboard layout, OS, and actual
   rendering adapter/backend. Enumerated video controllers are inventory;
   their order does not identify the adapter used by the app.

Read-only identity commands, with the selected candidate directory substituted:

```powershell
Get-FileHash -Algorithm SHA256 C:\EZEE-Acceptance\ezee.exe,C:\EZEE-Acceptance\ezee-app.exe
C:\EZEE-Acceptance\ezee.exe registry --json
```

Use a new run directory and a separate settings file for each of `3ds Max`,
`Blender`, and `Maya`. Preserve every failed attempt rather than overwriting it.

## 2. Establish an observation channel before sending a packet

Before any activation or packet, collect a read-only identity snapshot for
the exact window and candidate. This records the HWND/PID pair, window and
client coordinates, client-to-screen bounds, monitor/virtual-desktop metrics,
available per-window DPI, process image identity/hash, helper hash, and any
external capture/accessibility-channel limitation. It never launches,
activates, resizes, or sends input:

```powershell
python tools/verify_native_os_input.py `
  --output artifacts/native-acceptance-RUN/window-diagnostics.json `
  --diagnose-window `
  --binary C:\EZEE-Acceptance\ezee-app.exe `
  --observation-channel artifacts/native-acceptance-RUN/observation-channel.json
```

The optional channel file is observer-supplied JSON with
`schema_version: 1`, `observed_by`, `observed_utc`, a positive `target.hwnd`
and `target.process_id`, and `window_capture`, `accessibility_tree`,
`screen_reader`, and (optionally for older files) `focus_semantics` objects.
Use statuses such as `timed-out`, `chrome-only`, or `no-speech` when a
provider cannot expose the expected result. Include a provider and detail for
each attempted channel. A `speech-observed` screen-reader channel must also
include one to 64 bounded utterance strings. A `controls-observed`
`focus_semantics` channel records one to 64 bounded `before`/`after`/`focus`
transitions, each with a control name and role and optional value, state, and
dispatch event sequence. The helper retains this as an **external unqualified
observation** and records whether its target HWND/PID matches the current
snapshot; it never promotes a semantic, native-input, or screen-reader gate
from these fields.

1. Start one ordinary editor with isolated settings and an explicit bridge
   descriptor. Do not use a synthetic smoke/performance mode for acceptance.
2. Attempt one read-only window capture and one read-only accessibility-tree
   inspection. Record exact results and the capture/provider version.
3. If capture times out, make one fresh read-only retry after reselecting the
   exact window. Retain both failures. Do not reuse old coordinates.
4. If window capture still fails, a local human observer may use an ordinary
   desktop recording to retain the actual display. Record that capture method
   and the window identity. This is a separate observation path, not evidence
   that the failing window-capture provider was repaired.
5. Continue with a bounded input probe only when the observer can see the
   current editor, its selected profile, and the intended control. If neither
   capture nor a local observer can see the result, retain `blocked-before-input`
   for this attempt and continue other engineering work.

For an ordinary bridge-enabled session, the supported launch form is:

```powershell
C:\EZEE-Acceptance\ezee-app.exe --settings G:\DEV\EZEE_3D\artifacts\native-acceptance-RUN\settings.json --agent-bridge G:\DEV\EZEE_3D\artifacts\native-acceptance-RUN\bridge.json
```

The bridge descriptor contains an access token; retain it locally and exclude
its token from shared request/response transcripts. The normal app stays open
for the observer and attached clients.

## 3. Execute the first bounded observation

First use the helper's no-input preflight against that already-open editor:

```powershell
python tools/verify_native_os_input.py --output artifacts/native-acceptance-RUN/preflight.json
```

After capturing the current frame, choose a non-destructive keyboard traversal
step such as one `Tab` within the already observed active panel. Record the
focused control before and after the packet. Run only that measured action:

```powershell
python tools/verify_native_os_input.py --output artifacts/native-acceptance-RUN/focus-probe.json --send-input --key tab
```

This command attaches to the unique open modeling window; it does not create
or close that editor. Confirm the report's process owner and foreground state
match the observer's window. If focus/ownership changes, accept the helper's
withheld sequence and retain the failure. A successful bounded probe establishes
only that specific observed transition. It cannot close the seven-step gate.

For a pointer probe, measure client coordinates from the current image and
record the chosen control and client bounds. No coordinates are prescribed in
this plan because the current layout has not been observed.

## 4. Complete the per-profile workflow with explicit evidence

Use the complete prop/handle/chair exercises in
[`HUMAN_QUICKSTART.md`](../HUMAN_QUICKSTART.md) and the ordered native checklist
in [`V14_NATIVE_HUMAN_AGENT_CHECKLIST.md`](V14_NATIVE_HUMAN_AGENT_CHECKLIST.md).
The seven semantic rows must include these observations:

| Step | Required observation |
| --- | --- |
| `startup` | The correct frozen editor is visible and responsive with the expected clean document and isolated settings. |
| `profile-selection` | The selected profile is visible; its documented navigation/shortcuts work and the saved setting matches the chosen preset. |
| `modeling` | Real OS input creates and edits the fixture with move/rotate/scale, extrude, inset, loop, and bevel; preview/apply results and document state are retained. |
| `cancel` | Cancelling an unapplied draft and exercising popup/dialog Escape preserves committed geometry, revision/history, and expected focus. |
| `failed-save` | A controlled invalid destination produces visible failure, preserves the document, and permits a subsequent valid save. Save/Discard/Cancel are recorded separately. |
| `reopen` | The valid saved project reopens with matching content digest, visible geometry, material, animation, and a completed render. |
| `human-agent-draft-conflict` | A visibly pending human draft permits agent reads/dry-run, rejects commit with `ui_busy`, then a visible human commit makes the old agent revision stale; rediscovery, commit, undo/redo, and journal replay match. |

Attach video time ranges/screenshots and protocol transcripts to every
assertion. Use a named external observer and real event-sequence references;
never replace missing evidence with a packet count or synthetic smoke result.

For keyboard-only and pointer review, a workflow evidence row may also include
an optional bounded `interaction` object. Its `mode` is `keyboard-only`,
`pointer`, or `mixed`, and its one to 64 `actions` identify `key`, `click`, or
`focus` observations with unique nonnegative `event_sequence` values. Key
actions include a bounded key label, click actions include nonnegative client
coordinates, and focus actions include the visible control name and role.
This trace preserves what the observer saw around the step; it does not create
input events or promote the native, expert, or screen-reader gates.

## 5. Record and finalize one resumable input session

The session-recorder prerequisite is now implemented and passes 68 focused
mocked tests plus Python compilation. Use `--session create`, `append`, and
`finalize` as documented in
[`NATIVE_OS_INPUT.md`](../NATIVE_OS_INPUT.md#resumable-input-sessions--2026-11-04).
Create against the ordinary already-open editor, then append bounded chunks
with a fresh `--expect-head` and unique `--chunk-id`. Keep the original JSON and
its checkpoint directory together. Pauses between committed chunks let the
observer inspect outcomes and coordinate the bridge parity sequence while
global event numbering, source hashes, and process/window identity remain
bound to one session.

Do not use the single-shot `--launch` helper for this long-lived session: it
terminates its spawned process and does not forward `--agent-bridge`.
Independently recorded single-shot reports still cannot be imported,
concatenated, or renumbered into an accepted session trace. A stopped/pending
session is retained as failure evidence and cannot automatically replay its
last chunk. Real Windows session recording and visible semantic results are
still open; mocked coverage does not close them.

When a complete trace exists, generate a schema-2 observer template from the
finalized dispatch report. It includes verified event/chunk diagnostics and
the exact session/report hash binding. Complete its seven workflow rows from
observed results, then annotate to a separate output:

```powershell
python tools/verify_native_os_input.py --prepare-observation artifacts/native-acceptance-RUN/dispatch.json --output artifacts/native-acceptance-RUN/semantic.json
python tools/verify_native_os_input.py --output artifacts/native-acceptance-RUN/annotated.json --annotate-report artifacts/native-acceptance-RUN/dispatch.json --observation-file artifacts/native-acceptance-RUN/semantic.json
```

Keep the finalized raw report and checkpoint records unchanged. A missing or
stale `dispatch_binding` rejects session annotation. Template generation is
read-only with respect to dispatch evidence and never supplies observations.

## 6. Keep reader, expert, and performance gates independent

After pixels/focus are observable, inspect the current app with an actual
NVDA or Narrator session and record names, roles, values, state changes, and
status/error speech. The read-only observation channel can retain a provider,
detail, and bounded utterances for that review, but it never promotes the
reader gate. Do not equate AccessKit source tests or a UIA tree with spoken
output. Missing readers remain open limitations.

Repeat keyboard-only traversal and expert review for all three presets. FPS,
pointer-to-visible-change latency, startup/save responsiveness, minimum
support, and publication keep their own acceptance evidence and decision.
No native, reader, expert, performance, support, or public-alpha flag is
promoted by this plan or the read-only artifact audit.
