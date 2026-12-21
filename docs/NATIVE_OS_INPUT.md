# Native Windows input evidence

## Fresh Windows observation retry — 2026-11-11

An ordinary isolated editor from the immutable
`20261111-island-keys-orientation` package exposes its full named control tree
through the computer-use plugin's `@oai/sky` Windows provider. The observation
includes the first-run profile chooser, toolbar/document actions, viewport
controls, transform fields, and timeline/key selectors. The app SHA-256 is
`61cdbc62e46e3f3887eae2e2723ab8435cf8d83611bd3f2af490a1f6dbeec4f3`.

The initial window capture timed out. A fresh window selection and second
capture also timed out with `window capture timed out: timed out waiting on
channel`. No input was sent, and no screen-reader speech was observed. This
improves the observation-channel evidence beyond the historical chrome-only
tree but does not establish native input, visible workflow, or reader
acceptance. It is bound to that verified package, not later source changes.
Exact window identity, retained control tree, capture attempts, and binary hash:
`artifacts/native-observation-20261111-island-keys/observation-report.json`.

EZEE has deterministic native smoke modes that inject egui events inside the
application. Those tests cover behavior and rendering, but they do not prove
that Windows delivered a real mouse or keyboard packet to the editor. The
separate release gate is exercised with `tools/verify_native_os_input.py`.

## Current source input recorder — 2026-10-31

The recorder now preserves the command-line order of interleaved `--click`
and `--key` flags. Earlier source versions grouped all keys before all clicks,
which could change a requested workflow. The JSON records `requested_events`,
zero-based event `sequence`, event kind/time, target process ID, and window
state before and after each attempted event. It checks foreground state,
visibility, and the original process owner before each event. If the window
changes owner, loses focus, or Windows rejects a packet, the remaining
sequence is withheld and `withheld_from_event` identifies where it stopped.

Evidence is atomically checkpointed after each attempted event. Invalid click
bounds or other input errors retain preceding events and error details, and
return a nonzero exit code. A launched editor that exits before its window is
found cannot fall back to another already-open editor. Requested keys and
finite, nonnegative timing values are validated before dispatch.

## Semantic observer manifest — schema 2

OS packet delivery and application semantics are separate evidence. The
recorder can annotate a completed dispatch report from a structured observer
manifest. Observation files are accepted only with `--annotate-report`, after
the actual input trace exists:

```powershell
python tools/verify_native_os_input.py `
  --output artifacts/native-os-input-annotated.json `
  --annotate-report artifacts/native-os-input-dispatch.json `
  --observation-file artifacts/native-os-input-semantic.json
```

The observation file contains a `workflow` array with these exact IDs:
`startup`, `profile-selection`, `modeling`, `cancel`, `failed-save`, `reopen`,
and `human-agent-draft-conflict`. Each entry has a status of `observed`,
`passed`, `failed`, or `blocked` (a template may use `not-run`), plus an
`evidence` object. A `passed` entry must include `observed_by`, a non-empty
visible `result`, a non-empty list of explicit `assertions`, and non-empty
`event_sequences` referring to successful dispatch events; free-form notes and
packet counts are insufficient. For promotion, the seven passed steps must
cite disjoint event sequences in workflow order. This prevents one successful
packet from being reused as evidence for every step.
Unknown or duplicate IDs, duplicate event references, and Boolean event indices
are rejected. Each manifest is a complete observation snapshot: omitted steps
reset to `not-run`, so partial manifests cannot inherit a previous pass.

The annotated report records the merged entries under `workflow` and
`semantic_observation.source`. It also records promotion checks for dispatch
coverage and the ordered event trace. Exact SHA-256 values for both input files
are recorded under `source_sha256` and `dispatch_source_sha256`.
`native_os_input_verified` becomes true only when every workflow entry is
`passed`, every requested input event was successfully dispatched in order,
and every step cites its own successful event sequence. The trace must retain
its interactive Windows desktop, target process, and per-event foreground and
window-owner evidence. Truncated traces, dispatch errors, withheld events,
or missing/mismatched key/click payloads keep the gate open. A fully passed
semantic manifest without dispatch evidence, a failed/blocked step, or an
empty preflight therefore keeps `gate: "open"`. This prevents an observer
record or a successful `SendInput` call from being reported as a semantic pass
by itself.

The deterministic contract is covered by
`python/tests/test_native_os_input_tool.py`, including malformed manifests,
duplicate/unknown steps, successful annotation with dispatch evidence, the
no-dispatch guard, and failed semantic outcomes.

The earlier semantic-hardening slice recorded **32 tests**, including deterministic
validation of semantic observer manifests, annotation of dispatch reports,
the no-dispatch gate guard, stale/cached status rejection, reused or reordered
event references, truncated/stopped traces, owner/foreground evidence,
snapshot replacement, and failed semantic outcomes. The tests mock
dispatch; this source change does not establish any native workflow
observation or alter the immutable v9b package evidence below.

The 2026-11-04 hardening run is recorded in
`artifacts/native-semantic-hardening-tests-20261104.log` and
`artifacts/native-semantic-hardening-20261104.json`. The checked-in manifest
continues to contain seven `not-run` steps and a false native-input gate.

The next executable retry is specified in
[`NATIVE_ACCEPTANCE_NEXT_RUN_PLAN.md`](acceptance/NATIVE_ACCEPTANCE_NEXT_RUN_PLAN.md).
It starts with a frozen candidate and a read-only observation-channel check,
then a bounded focus probe against an ordinary bridge-enabled session. The
recorder now supports verified pauses between chunks through the session mode
below; independently recorded probe files still cannot be concatenated into a
complete seven-step trace.

## Resumable input sessions — 2026-11-04

Session mode keeps one ordinary editor open while an observer reviews each
chunk and an agent performs the ordered bridge requests. The recorder never
launches or terminates this editor. Use a background/agent shell while the
observer keeps the intended editor in the foreground; session mode withholds
input when the target is not already visible and foreground. Its
`interactive_desktop` flag records only that visible foreground-window
observation, not desktop/session, remote-desktop, or screen-reader qualification.

Create a new session path against the exact running image:

```powershell
python tools/verify_native_os_input.py --session create --binary target/release/ezee-app.exe --output artifacts/native-session-RUN.json
```

Creation sends no packet. It pins the HWND, PID, process creation time, image
path, executable SHA-256, and recorder source path/SHA-256. Append a measured
chunk using the current optimistic head guard and a unique caller label:

```powershell
$head = (Get-Content artifacts/native-session-RUN.json -Raw | ConvertFrom-Json).session.head_hash
python tools/verify_native_os_input.py --session append --output artifacts/native-session-RUN.json --expect-head $head --chunk-id startup-focus --send-input --key tab
```

After observing the result, repeat with the new head and a new chunk label.
Event sequences continue from the previous chunk rather than restarting at
zero. A stale head, reused chunk label, changed source/binary, or changed
window/owner/process creation identity is rejected before dispatch. This mode
does not import independently recorded report files.

Every chunk has a hash of its requests, source/session/target identity, and
previous chunk head. Intent is checkpointed before input and each attempted
event is checkpointed afterward. An exclusive writer lock prevents concurrent
appenders. Snapshot replacement is atomic, while checkpoint records are
created with exclusive new filenames under
`.native-session-RUN.json.<session-id>.records/`. Preserve that directory beside
the original session JSON: resume and annotation verify the entire record
chain and its final dispatch projection. Altered, missing, extra, reordered,
failed, or truncated records cannot resume.

A stopped/pending/aborted chunk cannot be replayed. Keep the failed session and
start a new path after inspection; the tool cannot know whether a packet was
delivered immediately before a process interruption. A lock left by an
interrupted writer is not cleared automatically. The bounded session limits
are 512 events, 128 chunks, and 8 MiB per snapshot/checkpoint.

Finalize after the last successful chunk, then generate an observer template
bound to that exact finalized raw report:

```powershell
$head = (Get-Content artifacts/native-session-RUN.json -Raw | ConvertFrom-Json).session.head_hash
python tools/verify_native_os_input.py --session finalize --output artifacts/native-session-RUN.json --expect-head $head
python tools/verify_native_os_input.py --prepare-observation artifacts/native-session-RUN.json --output artifacts/native-session-RUN-semantic.json
```

The preparation command reads existing evidence and sends no input. It creates
seven `not-run` workflow rows, verified event/chunk ranges, and blockers for an
incomplete or altered trace. An external observer completes those rows from
visible results before annotation:

```powershell
python tools/verify_native_os_input.py --output artifacts/native-session-RUN-annotated.json --annotate-report artifacts/native-session-RUN.json --observation-file artifacts/native-session-RUN-semantic.json
```

Finalization sends no packet and never promotes the gate. It prevents further
appends; annotation must write a separate output and retain all seven ordered,
non-reused semantic step references. JSON evidence rejects duplicate fields,
non-finite values, malformed hashes/paths, and Boolean values used as integer
metadata. Session annotations also require the template's `dispatch_binding`:
the raw report SHA-256, session ID, checkpoint/chunk heads, and app/recorder
hashes must match. Retain the finalized raw report and records unchanged.
The focused helper suite now passes **61 tests**, including the
complete mocked create/append/finalize/annotation path, stale/duplicate input,
identity changes, writer locks, crashes, disk-checkpoint failure, corrupted
archives, resource bounds, observer templates, and stale observation rejection.
See [the semantic preparation note](acceptance/NATIVE_SEMANTIC_NEXT_NOTE.md).
Python compilation also passes. These are
mocked Win32 results; real session input, visible semantics, and reader
acceptance remain unobserved.

The focused log is `artifacts/native-os-input-ordered-tests-20261031.log`.
[Progress](PROGRESS.md#v10-source-integration--2026-10-31) records the v10
source integration and external package-acceptance requirements. Final-release
Python validation passes **213 cases: 212 passed / 1 opt-in native skipped**
(`artifacts/python-v10-full.log`), including these 13 mocked helper cases.
Final-source Rust validation passes 551 tests / 13 ignored, including 171
native-app tests / 10 ignored; formatting, strict Clippy, generated references,
and release compilation pass.

The v10 scripted native probe is
`artifacts/native-performance-v10-20261031.json`, identified by app SHA-256
`f33387c413929c3709244d3d9d8f271d2fb3fc5314be141d74ff5acf99c4ee76`.
Its five content-preservation checks pass. It sends no OS pointer/keyboard
packets and keeps `native_os_input_verified: false`,
`presentation_fps_verified: false`, and `public_alpha_gates_complete: false`.

The v9b computer-use retry is
`artifacts/native-cua-attempt-v9b-20261031.json`. The unique editor was found,
but initial capture returned `FrameArrived timed out`; refreshed capture
returned `window capture timed out`. The accessibility query exposed window
chrome only. No OS key or click was sent and no semantic result was observed;
the native-input and screen-reader gates remain open.

## Current workspace probe — 2026-11-01

The workspace app was launched in the Windows desktop before the later
accessibility rebuild, and its target window was found in the foreground. The
accessibility query again exposed only window chrome, and framebuffer capture
timed out. A separate isolated launch through `verify_native_os_input.py`
successfully dispatched one `Esc` packet (`dispatch_ok: true`) and terminated
the probe process afterward. The records
are [`native-os-input-next-20261101.json`](../artifacts/native-os-input-next-20261101.json)
and [`native-os-input-dispatch-next-20261101.json`](../artifacts/native-os-input-dispatch-next-20261101.json).
They intentionally retain `native_os_input_verified: false`: packet delivery
does not establish semantic modeling, Save/Discard/Cancel, reopen, mixed
human/agent conflict, or screen-reader behavior.

Example ordered sequence on a dedicated test desktop:

```powershell
python tools/verify_native_os_input.py `
  --output artifacts/native-os-input-ordered.json `
  --send-input --click 40,50 --key tab --click 60,70 --key enter
```

Coordinates must come from the current editor layout. No input is sent unless
`--send-input` is present. `native_os_input_verified` remains false even when
every dispatch succeeds; semantic observation and the full workflow acceptance
record are still required.

## Historical v9b evidence

The historical v9b development build adds no semantic acceptance claim to this helper. Its source
validation is recorded in `artifacts/python-v9b-full.log` (207 cases: 206 passed,
one opt-in native case skipped); the seven focused helper tests continue to
cover preflight, foreground guards, window discovery, and client-coordinate
click packets. Native-input workflow acceptance remains an open release gate. The exact app
binary is identified by SHA-256
`4d91cbe83a2e221c5cb2bb02e5d60724b175a68c272daf84ddc76fb3cbd3a5f0`;
`artifacts/native-performance-v9b-20261031.json` uses scripted native calls and
provides no OS-input or screen-reader acceptance. Source validation and binary
identities are consolidated in `artifacts/validation-v9b-20261031.json`; the
[alpha-readiness record](ALPHA_READINESS.md) defines external fresh-package
acceptance. No performance probe marks the input gate complete.

The tool is deliberately conservative:

- Running it with only `--output` performs a read-only preflight. It records the
  platform, interactive-desktop state, and whether an EZEE window is visible.
- `--launch --binary <path>` starts an isolated editor process and finds the
  window owned by that process. It does not send input unless `--send-input` is
  also present.
- `--send-input --key <key>` dispatches only the explicitly listed keyboard
  packets after checking that the EZEE window is foreground. Every packet
  records the target window handle, foreground state, and `SendInput` return
  count.
- `--send-input --click x,y` uses EZEE client coordinates, checks the client
  bounds, converts them to virtual-desktop coordinates, and sends left-button
  packets only while the EZEE window is foreground.
- Key and click flags run in the order written. A failed packet, lost
  foreground/visibility, or changed process owner stops the sequence. Each
  attempted event checkpoints the report, including its sequence number and
  before/after window state.
- Dispatch is not semantic acceptance. The report keeps
  `native_os_input_verified: false` until an observer records the visible
  result of startup, profile selection, modeling, cancellation, failed Save,
  reopen, and the mixed human/agent draft-conflict exercise.

Example preflight:

```powershell
python tools/verify_native_os_input.py `
  --output artifacts/native-os-input-preflight.json
```

Example interactive run on a dedicated Windows desktop:

```powershell
python tools/verify_native_os_input.py `
  --binary target/release/ezee-app.exe `
  --output artifacts/native-os-input-run.json `
  --launch --send-input --key esc
```

The output is evidence of delivery attempts, not a claim that the public-alpha
gate passed. A human reviewer should keep the application visible, record each
workflow result in the report's `workflow` entries, and retain the capture and
screen-reader notes alongside the JSON. Do not run the interactive mode while
another user is working in the foreground EZEE window.

The historical v9b regression contract was covered by seven tests in
`python/tests/test_native_os_input_tool.py`: a read-only preflight emits no
packets, a mocked non-foreground dispatch sends nothing, Win32 packets use the
full INPUT union, process-window discovery rejects helper windows and
unrelated processes, and client-coordinate clicks are converted to guarded
virtual-desktop `SendInput` packets with bounds and foreground rejection.
The current development host preflight is archived at
`artifacts/native-os-input-v9-preflight-20261031.json`; it finds an interactive
desktop but no EZEE window, dispatches no input, and leaves all workflow entries
unobserved. The earlier preflight is
`artifacts/native-os-input-preflight-20261029.json`; it confirms an interactive
desktop but no semantic workflow observation. The gate remains open until the
full exercise is performed on a controlled Windows desktop.

The v6d computer-use retry is recorded at
`artifacts/native-cua-attempt-v6d-20261029.json`. The editor window was found,
but capture timed out and activation failed; the native accessibility query
returned only window chrome. No semantic modeling result was observed.

## v7b native-performance review — 2026-10-30

The accepted native performance report is
`artifacts/native-performance-v7b-20261030.json`. It is a release-configured,
dedicated Windows process on the reference Windows 10 Pro 22H2 host using
Vulkan and an NVIDIA GeForce RTX 3090 Ti. The report identifies the exact
application binary with SHA-256
`36b96daab42a5dfc46e8892fc8a95a99dfb38c6aec96bd000006f0dfa7a309e1` and the
benchmark harness with SHA-256
`b8009649249b2ed921eb07deabe7a6425251e0554e404a447fc6cf3aeef9ee4e`.

The fixture is one deformed quad terrain object with 103,041 vertices, 204,800
faces, and 204,800 triangles. All six dense project/render artifacts match the
manifest's sizes and SHA-256 values. The native transaction checks passed:

- Preview preserved committed content.
- Apply followed by undo preserved content.
- Save/reopen preserved the scene digest.
- Repeated small renders produced equal image digests.
- The isolated run did not create a recovery file.

The measurements are useful native responsiveness evidence, but remain
diagnostic rather than a release pass: main entry to first default-cube UI
update/viewport completion was `1,242.4071 ms` (one startup sample), while the
first UI update itself took `4.9141 ms`; the first dense cold update was
`1,247.2098 ms` through viewport completion; warm dense updates were
`303.5133 ms`; scripted orbit was `303.1289 ms`; numeric object-transform
preview was `509.7027 ms`; object-transform apply was `2,021.6853 ms`; dense
save was `1,362.3762 ms`; and the small native render was `32.3485 ms`.

The report explicitly excludes OS pointer/keyboard delivery, compositor and
presentation latency, application FPS/frame pacing, GPU timestamps, and
screen-reader acceptance. Its input method is `none; scripted native calls
only`; `native_os_input_verified`, `presentation_fps_verified`, and
`public_alpha_gates_complete` are all false. Startup is not an empty-scene
budget, and preview measures a numeric object-transform draft rather than a
mesh-component edit. The v7b report therefore strengthens the native
performance evidence and transaction-integrity record while leaving the real
Windows input and accessibility gates open. A review-only digest of this
interpretation is retained at
`artifacts/agent-native-review-20261030.json`; it does not replace the source
report or promote any open gate.
