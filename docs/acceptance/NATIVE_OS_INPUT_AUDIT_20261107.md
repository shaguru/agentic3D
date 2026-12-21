# Native OS-input audit — 2026-11-07

This audit exercises the current workspace app through the repository's real
Windows input recorder. It records packet delivery separately from visible
application semantics. The semantic gate remains open:

```json
{
  "native_os_input_verified": false,
  "gate": "open"
}
```

## Current evidence

The host is Windows (`win32`) with an interactive desktop. A read-only
preflight found no already-open EZEE window and sent no input. The isolated
workspace app was then launched from `ezee-app.exe`; the recorder found its
visible foreground window and dispatched one explicit `Esc` key packet. The
packet reported `keydown_sent: 1`, `keyup_sent: 1`, and `dispatch_ok: true`.
The recorder terminated that isolated process after the attempt.

The trace proves one foreground packet was accepted by Windows for the current
process identity. It does not prove that the application produced a visible
semantic result. No modeling workflow, Save/Discard/Cancel outcome, reopen
parity, human/agent draft conflict, or screen-reader speech was observed.

| Evidence | Result |
| --- | --- |
| Read-only preflight | No EZEE window found; no packet sent |
| Isolated app launch | Window found, visible, foreground, process-owned |
| Explicit input | One `Esc` packet, dispatch succeeded |
| Semantic workflow rows | Seven rows remain `not-run` |
| Native gate | `open`; `native_os_input_verified: false` |

## Reproduction

Run from the workspace root:

```powershell
python tools/verify_native_os_input.py `
  --output artifacts/native-os-input-audit-20261107.json

python tools/verify_native_os_input.py `
  --output artifacts/native-os-input-dispatch-20261107.json `
  --binary ezee-app.exe `
  --launch `
  --send-input `
  --key esc `
  --wait-seconds 20 `
  --key-delay 0.2

python tools/verify_native_os_input.py `
  --prepare-observation artifacts/native-os-input-dispatch-20261107.json `
  --output artifacts/native-os-input-semantic-20261107.json
```

The resulting records are retained unchanged:

- `artifacts/native-os-input-audit-20261107.json`
- `artifacts/native-os-input-dispatch-20261107.json`
- `artifacts/native-os-input-semantic-20261107.json`

The current binary identities were:

| File | SHA-256 |
| --- | --- |
| `ezee.exe` | `c49aa5c7ee72d2130351ec0af351b23f538623a63bd0edde6b3c616c2412c035` |
| `ezee-app.exe` | `82f83c33890a0263e03ced41b0d0056fae51693016d08ad22502658b7a2d7b23` |
| `tools/verify_native_os_input.py` | `188cd6c2eeb07c8c94b1f489cf735786cbe826407ad18d0ed486152a287c0f68` |

## Boundary and next acceptance step

The recorder's observer template correctly refuses promotion because one event
cannot cover the seven required workflow rows. A complete attempt requires a
frozen candidate, a visible observer or working capture channel, a resumable
session with disjoint event sequences, and an external semantic manifest that
records the visible result of each step. AccessKit source tests and successful
`SendInput` calls remain supporting evidence only; they do not establish
NVDA/Narrator speech or human usability.

## Read-only diagnostic follow-up

The recorder now supports `--diagnose-window`, which captures the current
target/foreground HWND and PID, exact window/client and client-to-screen
geometry, monitor/virtual-desktop metrics, available DPI, and process/helper
hashes without launching, activating, or sending input. An optional
`--observation-channel` file can preserve a fresh provider result such as
`window_capture: timed-out` or `accessibility_tree: chrome-only`, or
`screen_reader: no-speech`. These are external, unqualified observations: they
help explain why a run is blocked but cannot promote native input, semantic
workflow, or screen-reader acceptance. A `speech-observed` reader channel
retains bounded observer-supplied utterances without promoting the
NVDA/Narrator gate.
