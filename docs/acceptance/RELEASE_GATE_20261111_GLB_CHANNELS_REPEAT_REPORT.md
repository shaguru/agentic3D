# GLB, selective transforms, and Repeat Last acceptance — 2026-11-11

Status: `passed`. The overall roadmap remains active.

GLB import reuses the glTF scene subset with strict container/buffer validation.
Selective Freeze/Reset handles all seven TRS group masks, explicit animation
gates, retained sampled channels and up to two editable compensation XForms.
Repeat Last captures successful native Apply/Save values, rebinds current
selection, uses Shift+R across profiles and commits one guarded undo step.

- Focused core: **210 passed**. Full native: **372 passed / 24 ignored**.
- Full release-backed Python: **388 passed / two skipped**.
- Seven debug/release executable workflows, two SDK demos, generated API
  parity and formatting pass. Native captures were visually inspected.
- Registry **111 commands / 58 actions / 169 entries**, persistence schema **22**.
- CLI SHA-256: `c82d38892ab0e92986aaeff4f515bc221bb0ac3f0fefff5e4199972d13e13bb4`.
- App SHA-256: `c72f4af0ff0e8e76880dcfdf7beae3b7e81cf77494dcd25c6ff8d75438265da0`.

Fresh extraction passed. ZIP `artifacts\ezee-3d-0.1.0-dev-20261111-glb-channels-repeat.zip` (35,456,244 bytes), SHA-256 `f7399bfb3e99c94c8b8112ec89c6c72bc169d84cfb004b7113ae36a13624ebfc`. All fifteen journals replay, both executable hashes match, and workspace binaries match the delivery.

Evidence: `artifacts/validation-glb-channels-repeat-20261111.json`, source logs
and `artifacts/runtime-glb-channels-repeat-release-20261111.json`.
Native acceptance uses synthetic events and real GPU executable workflows;
physical OS input and screen-reader acceptance remain open. GLB export and
glTF morph import remain separate roadmap work.
