# Selected-edge Connect, UV corners, and texture alpha

Date: 2026-11-11. Result: integrated source verification passed.

This slice adds explicit selected-edge Connect with native/Python/CLI/MCP access,
independent face-local UV corner editing, and sampled base-color texture alpha
for CPU/GPU visibility and point-light shadows. The shared registry now contains
105 commands, 55 native actions, and 160 entries; project schema remains 21.

| Check | Result |
| --- | --- |
| Complete core suite | 771 passed, 5 ignored; includes 139 unit tests |
| Final native suite | 294 passed, 19 optional tests ignored |
| Real GPU renderer regressions | 18 passed on RTX 3090 Ti / Vulkan |
| Complete Python suite | 351 passed, 2 skipped |
| Refreshed CLI Connect sync/async/MCP checks | 3 passed |
| Native modeling/profile smoke | 52 cases passed |
| Native UV-corner/profile smoke | 12 cases passed |
| Generated API/reference, Rust formatting, packaging script parsing | Passed |

Core and Python output logs and binary/capture hashes are indexed by
`artifacts/validation-selected-connect-uv-corners-alpha-20261111.json`.
The full Python suite used the recorded earlier development CLI; after refreshing
that CLI, generated contracts and the three Connect integration tests passed again.
The final renderer/native results were produced by the rendering agent in its
existing cached target. GPU coverage includes visible cutouts, real textured
shadow holes, linear alpha in sRGB maps, material slots, repeated UVs, reloads,
and shadow-budget fallback/recovery. Opaque texture UV edits retain shadow-cache
reuse.

`examples/interior_connect_model.py` verifies undo/redo, save/reopen, journal
replay, and a rendered banded result. `examples/texture_alpha_model.py` generates
an external PNG texture and three material modes, verifies save/reopen and asset
loading, and renders their patterned shadows. Packaging preparation includes
both new demos, their source assets, and launchers.

The latest verified portable package remains
`artifacts/ezee-3d-0.1.0-dev-20261111-uv-blend-connect.zip`, with registry
104/55/159 and SHA-256
`aa421601403897790e36f17167b5f9e34022d19be201a1d78f18c6cc57fed3f4`.
It predates this slice. Workspace-root `ezee.exe` and `ezee-app.exe` remain that
package's binaries; `target/debug/ezee.exe` is the refreshed development CLI.
A fresh portable package is still an open gate.

Scripted native fixtures and GPU readbacks do not establish real Windows input,
NVDA/Narrator, or expert keymap acceptance. Those gates, reference performance,
and the remaining product roadmap stay open.

