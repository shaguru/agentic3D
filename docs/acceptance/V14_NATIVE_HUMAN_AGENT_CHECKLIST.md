# V14 native, human, and agent acceptance checklist

Status: **proposal and evidence template**. Every gate starts unchecked. This
document does not promote a development build to public-alpha status.

V14 is the next acceptance milestone after the v12 source/package integration.
It closes the evidence gaps that source tests and scripted native probes cannot
close: real Windows input delivery, observed screen-reader behavior, expert
workflow friction, and parity between a human editing the native document and
an agent using the bridge.

## Evidence rules

- Use one frozen build for a complete run. Record the package name, CLI SHA-256,
  app SHA-256, archive SHA-256, Windows version, GPU, display scale, and keymap
  profile before the first action.
- Keep raw JSON, screenshots, screen-reader notes, command logs, and any saved
  projects beside the run manifest. Do not replace a failed record; create a
  new run directory.
- A dispatched packet is not a semantic pass. A check passes only when the
  visible application state, document revision/digest, or spoken announcement
  is observed and recorded.
- Leave `public_alpha_gates_complete` false until every required gate below is
  independently reviewed.

Recommended run directory:

```text
artifacts/v14-acceptance-YYYYMMDD-HHmm/
```

The run manifest should contain at least:

```json
{
  "milestone": "v14",
  "package": "",
  "archive_sha256": "",
  "cli_sha256": "",
  "app_sha256": "",
  "host": {
    "windows_version": "",
    "gpu": "",
    "driver": "",
    "display_scale_percent": 100,
    "monitor_layout": ""
  },
  "profiles": ["3ds Max", "Blender", "Maya"],
  "input_method": "real Windows pointer and keyboard",
  "reviewer": "",
  "started_utc": "",
  "finished_utc": "",
  "gates": {
    "native_input": false,
    "screen_reader": false,
    "expert_workflow": false,
    "agent_human_parity": false,
    "performance": false
  },
  "open_reasons": [],
  "artifacts": []
}
```

## 1. Freeze the candidate and prepare the desktop

- [ ] Select a fresh V14 package and verify its archive checksum.
- [ ] Verify `BUILD_INFO.json` contains both executables and the expected
  schema/registry counts.
- [ ] Capture the binary hashes with `Get-FileHash` and copy them into the
  manifest before launching the app.
- [ ] Use a dedicated Windows desktop. Close other EZEE windows, terminals,
  screen overlays, and applications that could steal foreground focus.
- [ ] Record the monitor resolution, display scale, keyboard layout, GPU and
  driver, Windows version, and selected EZEE profile.
- [ ] Confirm the run has a clean output directory and that every screenshot,
  project, and command log has a unique name.

Suggested read-only identity commands:

```powershell
Get-FileHash -Algorithm SHA256 .\ezee.exe, .\ezee-app.exe
Get-Content .\BUILD_INFO.json
Get-CimInstance Win32_OperatingSystem | Select-Object Caption,Version,BuildNumber
Get-CimInstance Win32_VideoController | Select-Object Name,DriverVersion
```

## 2. Native Windows pointer and keyboard delivery

The recorder is an evidence tool, not an acceptance oracle. It must be run
against the frozen app and its event order must remain visible in the report.

### 2.1 Startup and profile selection

- [ ] Launch the isolated app with a new bridge descriptor and capture the
  startup window state.
- [ ] Use real keyboard input to open the profile selector and choose each of
  the 3ds Max, Blender, and Maya profiles in separate clean runs.
- [ ] Record the profile shown in the UI, the resulting keymap, and the saved
  settings digest. A packet count alone is insufficient.
- [ ] Confirm the app remains responsive after profile selection and that no
  unrelated window received input.

Example delivery attempt (replace coordinates with coordinates measured from
the current layout):

```powershell
python tools/verify_native_os_input.py `
  --binary target/release/ezee-app.exe `
  --output artifacts/v14-acceptance-YYYYMMDD-HHmm/native-input-max.json `
  --launch --send-input `
  --key f3 --key tab --key enter `
  --click X,Y --key enter
```

For each event record:

- [ ] requested event and sequence number;
- [ ] target process ID/window handle, visibility, foreground state, and bounds;
- [ ] `SendInput` return count and any Win32 error;
- [ ] screenshot before and after the event;
- [ ] semantic result observed by the reviewer;
- [ ] whether the remaining sequence was withheld after a failure.

### 2.2 Modeling and document workflow

Run the same sequence once in each profile. Start from a new document and use
real pointer/keyboard input for all actions in this section.

- [ ] Create a cube or equivalent primitive and verify the object name and
  dimensions visually.
- [ ] Enter component mode; select vertices, edges, and faces.
- [ ] Perform move, rotate, scale, extrude, inset, loop cut, and bevel.
- [ ] Open the operation panel, enter a numeric value, preview, apply, and
  cancel a second operation.
- [ ] Save, deliberately exercise a failed-save path using a controlled invalid
  destination, recover the document, then save to a valid path.
- [ ] Reopen the saved project and compare the visible mesh, selection, and
  canonical digest with the pre-close record.
- [ ] Capture evidence of Escape behavior for an open popup, an operation
  dialog, and a document dialog. The global modeling shortcut must not fire
  while the focused dialog owns Escape.

Required native-input workflow fields:

```json
{
  "profile": "3ds Max",
  "startup": {"status": "pass", "screenshot": ""},
  "modeling": {"status": "pass", "before": "", "after": "", "screenshot": ""},
  "cancel": {"status": "pass", "revision_before": 0, "revision_after": 0},
  "failed_save": {"status": "pass", "error_visible": true, "screenshot": ""},
  "reopen": {"status": "pass", "digest_before": "", "digest_after": ""},
  "foreground_and_owner_checks": "pass",
  "reviewer_notes": ""
}
```

### 2.3 Human/agent draft conflict

- [ ] Start the native editor with `--agent-bridge` and record the descriptor
  path without publishing its token.
- [ ] Make a native numeric or operation-panel draft and leave it unapplied.
- [ ] From Python or MCP, issue a read and a dry run. Both must succeed and
  leave the committed digest, revision, history, and journal unchanged.
- [ ] From Python or MCP, issue a committed write. It must return `ui_busy`.
- [ ] Apply or reset the human draft. Commit a native change so the previous
  agent revision becomes stale.
- [ ] Retry the original agent write. It must return `revision_conflict` and
  leave content/history unchanged.
- [ ] Inspect again, retry with the new revision, and commit the write.
- [ ] Undo and redo from the other client. Export and replay the command journal
  and compare final scene/state digests.
- [ ] Capture the human-visible result and the complete Python/MCP request and
  response transcript.

The expected evidence is a sequence, not just a final success:

```json
[
  {"step":"read_during_draft", "result":"success", "revision_unchanged":true},
  {"step":"dry_run_during_draft", "result":"success", "revision_unchanged":true},
  {"step":"commit_during_draft", "error":"ui_busy"},
  {"step":"stale_commit_after_human_edit", "error":"revision_conflict"},
  {"step":"rediscover_and_commit", "result":"success"},
  {"step":"undo_redo_and_replay", "result":"success", "digest_equal":true}
]
```

## 3. Screen-reader and keyboard-only acceptance

Test both NVDA and Narrator when available. A synthetic AccessKit tree or a
named control in a source test is useful preflight evidence, but it does not
complete this section.

### 3.1 Keyboard-only traversal

- [ ] Start each profile from a clean document and use only Tab, Shift+Tab,
  arrows, Enter, Space, Escape, and documented shortcuts.
- [ ] Reach the profile selector, Create, Save, Open, Import, Render, viewport
  mode controls, component mode, operation parameters, Apply, Cancel, timeline,
  and the diagnostics panel without a pointer.
- [ ] Record the focused control after every transition and verify visible focus
  remains inside the active dialog or panel.
- [ ] Verify popup-first Escape and close-focus return for Create Primitive,
  Operation, Import, Diagnostics, and the command palette.
- [ ] Record any control that is unreachable, unnamed, duplicated, or reached in
  an unexpected order.

### 3.2 Observed announcements

For every required control, capture:

- [ ] screen reader name and role;
- [ ] value, checked/selected state, and enabled/disabled state;
- [ ] announcement after opening, changing, applying, cancelling, and receiving
  an error;
- [ ] screenshot or screen-reader speech history reference;
- [ ] pass/fail and severity if the announcement is missing or misleading.

Minimum controls:

```text
profile selector; Create; Save; Open; Import; Render PNG; command search;
selection mode; Move/Rotate/Scale; operation name; numeric parameter;
preview status; Apply; Cancel; diagnostics finding; timeline frame;
Auto-key; key-transform; material assignment; modifier visibility.
```

## 4. Expert preset workflow review

Use one reviewer experienced with each of 3ds Max, Blender, and Maya, or record
which expertise is unavailable. Do not mark a missing review as a pass.

- [ ] Give the reviewer only the matching profile and the short guide.
- [ ] Run a ten-minute task: create a primitive, edit components, bevel or
  extrude/inset, assign a PBR material, set a keyframe, save, reopen, and render.
- [ ] Measure time to first primitive, first component edit, first saved project,
  and first render.
- [ ] Record every workaround, terminology mismatch, shortcut conflict,
  unexpected focus move, and error-recovery failure.
- [ ] Assign severity (`blocker`, `high`, `medium`, `low`) and attach a
  screenshot or command log to each finding.
- [ ] Fix blocker/high findings, rerun the same task, and record before/after
  times. Keep the original review immutable.

Suggested review row:

```json
{
  "reviewer_experience": "3ds Max",
  "profile": "3ds Max",
  "task_run": 1,
  "time_to_first_primitive_s": null,
  "time_to_first_component_edit_s": null,
  "time_to_first_save_s": null,
  "time_to_first_render_s": null,
  "findings": [
    {"severity":"high", "step":"bevel", "description":"", "artifact":"", "fixed_in_run":null}
  ],
  "review_status": "open"
}
```

## 5. Performance acceptance boundary

Run scripted measurements only after the native/input and reader runs have
finished, so machine load is explicit.

- [ ] Run `tools/benchmark_alpha.py` with the exact release CLI and preserve
  before/after records from the same harness.
- [ ] Run `tools/benchmark_native.py` for empty and default startup, recording
  app hash, harness hash, GPU/backend, and all five preservation checks.
- [ ] Measure real pointer-to-visible-change latency separately if a frame-time
  tool is available. Do not substitute action CPU or synchronous viewport waits.
- [ ] Record presentation FPS with a defined scene, resolution, camera, and
  frame-pacing method. State whether compositor and GPU timestamps are included.
- [ ] Keep the 100 ms committed-edit target and 2 s warm interactive-startup
  target false unless their exact acceptance fixtures pass.

## 6. V14 exit review

- [ ] Every required gate has a fresh artifact path and a reviewer.
- [ ] Every artifact identifies the exact binary and host.
- [ ] Native input reports contain semantic observations, not only packet counts.
- [ ] Screen-reader records contain observed speech or an explicit unavailable
  environment reason.
- [ ] Expert reviews include all available presets and severity disposition.
- [ ] Agent/human parity includes read, dry-run, `ui_busy`, stale revision,
  rediscovery, undo/redo, and replay evidence.
- [ ] Performance reports retain conservative boundaries and do not imply FPS or
  OS-input acceptance from scripted timings.
- [ ] The consolidated manifest is independently reviewed.
- [ ] Only after all required items pass may a release record set
  `public_alpha_gates_complete: true`.

## Open-gate record

Until the exit review is complete, use this form in the run manifest:

```json
{
  "public_alpha_gates_complete": false,
  "open_reasons": [
    "native semantic observation pending",
    "NVDA/Narrator traversal pending",
    "expert Max/Blender/Maya review pending",
    "qualified responsiveness and FPS pending"
  ]
}
```

