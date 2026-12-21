# V15 native retry report

Status: **blocked before input**  
Date: 2026-11-01  
Evidence: [`native-cua-attempt-v15-final-20261101.json`](../../artifacts/native-cua-attempt-v15-final-20261101.json)

This is the final V15 computer-use attempt against the V15 final verified
package. It records an activation and capture failure. It is not a native
workflow pass and does not promote any public-alpha gate.

## Candidate identity

- Package: `ezee-3d-0.1.0-dev-alpha-responsive-v15-final-verified-20261101`
- Archive SHA-256: `c0aa9bea1ac1c40b89725d844d46ce8511fcc726cdf5fcb201dd0c863b0b2873`
- App: `target/release/ezee-app.exe`
- App SHA-256: `385dd3b9e5fb554e215079fa5e11ac200a3ed015813ba42212e6aafa6669d240`
- CLI SHA-256: `11968dd9551f5c272ded8e99c62d396fea6b0cfc2defd09ed9b76e226f8a2983`
- Contract: schema 21, 92 commands, 51 native actions, 143 registry entries
- Fresh extraction authority:
  `artifacts/verify alpha responsive-v15-final-verified 20261101/verification.json`

## Observed attempt sequence

1. The first activation/input action failed with the helper error
   `failed to activate captured window`. No input was sent and no semantic
   result was observed.
2. The recovery accessibility-tree inspection returned **window chrome only**;
   no editor controls were exposed. No input was sent.
3. A screenshot/window capture timed out with the recorded error
   `FrameArrived timed out`. No input was sent.
4. The second activation attempt failed with
   `failed to activate captured window`. No input was sent.

No keyboard or pointer packet was delivered, no coordinates were used, and no
modeling, save, reopen, render, focus, or reader step was semantically observed.
The supplied evidence contains no V15 attempt timestamp; the JSON record leaves
that field null rather than inventing a time.

## Gate result

```json
{
  "native_os_input_verified": false,
  "keyboard_only_workflow_verified": false,
  "native_screen_reader_verified": false,
  "expert_workflow_acceptance_complete": false,
  "native_viewport_fps_verified": false,
  "qualified_responsiveness_passed": false,
  "public_alpha_gates_complete": false
}
```

The failure is retained as an immutable evidence record. Packet-dispatch
helpers, synthetic UI tests, package verification, and host inventory remain
separate evidence and cannot substitute for a visible native result.
