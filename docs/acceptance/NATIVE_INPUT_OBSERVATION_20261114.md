# Native Windows input observation — 2026-11-14

This record captures a fresh, read-only observation attempt against the current
workspace app. It is evidence for the open native-input gate; it does not claim
keyboard-only, screen-reader, or public-alpha acceptance.

## Candidate and window

- Binary: `G:\DEV\EZEE_3D\ezee-app.exe`
- Binary SHA-256: `060b546de9420492fa5bc7bef266781af09fda2f2a43358aa93d9f0a2513b863`
- Window selected by the Windows app inventory: `EZEE 3D — Modeling`
- A separate console window was present and was not used for observation.

## Observed result

The Windows accessibility tree exposed only the native window chrome:

```text
window EZEE 3D — Modeling
  title bar (settable, string) Value: EZEE 3D — Modeling
  menu bar System ID: MenuBar
    menu item System
  button Minimize
  button Maximize
  button Close
```

The focused element remained the top-level window. A single `Tab` packet was
delivered through the observation helper, but the exposed focus remained the
top-level window and no editor control was surfaced. A screenshot-backed
capture was retried with a fresh window handle and timed out again.

## Gate disposition

- Windows window discovery: **observed**
- Editor semantic tree: **blocked — chrome only**
- Keyboard-only traversal: **unverified**
- Screen-reader speech: **unverified**
- Pointer/keyboard modeling workflow: **unverified**

This result is consistent with the existing acceptance boundary: synthetic
egui tests and packet dispatch cannot substitute for a visible editor result.
The next attempt needs a working capture/accessibility channel or a named
local observer who can retain the visible control and speech evidence.
