# Alpha-readiness release gate — 2026-11-14

This candidate records the next roadmap slice after surface snapping, bounded
Simple Deform, and grouped modifier discovery. It improves native control
semantics, benchmark evidence, generated agent surfaces, and release packaging.
It is a development candidate; the public-alpha gates remain open.

## Candidate

- Archive: `artifacts/ezee-3d-0.1.0-dev-20261114-alpha-readiness.zip`
- Archive SHA-256: `91291e5dc01e86bf6d83ada8df02e26cf954b285f20fc8bfd711686efd573895`
- CLI SHA-256: `f573dd5551baf8941918aa9c3afd991f532a143758754f8697d05ba5ce250eab`
- App SHA-256: `060b546de9420492fa5bc7bef266781af09fda2f2a43358aa93d9f0a2513b863`
- Native schema: 22
- Registry: 112 commands / 59 native actions / 171 entries
- Fresh extraction: `artifacts/verify alpha-readiness 20261114c/verification.json`

## Delivered and verified

- Remaining modeling operation selectors and toggles publish visible keyboard
  focus semantics while retaining guarded command routing.
- The large-mesh viewport benchmark uses a validated triangulated fixture,
  source digest, independent cold/warm cache deltas, and raw timing summaries.
  The release run passes on RTX 3090 Ti/Vulkan; the 224-side fixture records
  11.6811 ms warm median and 12.3074 ms p95 with all cache-reuse assertions.
  It remains renderer/cache evidence rather than presented-FPS acceptance.
- Generated command/action/MCP/reference surfaces synchronize against the release
  CLI. The deterministic agent preflight is documented for Codex-style and
  Claude Code-style workflows.
- `cargo fmt --all -- --check` passes.
- The full native app suite passes **469 / 24 ignored**; focused benchmark and
  operation-panel suites pass **2** and **55** respectively.
- Python benchmark and Windows-input contract tests pass **84/84** with plugin
  autoload disabled. The modifier taxonomy audit passes **17/17**.
- Fresh extraction verifies binary hashes, schema/registry, the bounded-deform
  Python example with Save/reopen/replay and rendering, the Simple Deform native
  smoke, its launcher, and the getting-started guide.

## Acceptance boundaries

The retained observation record is bound to the exact pre-package workspace
app used for that attempt (SHA-256
`ffc156f1c2a450451add171a54acb36d4a875706a9d59f5bd01242582d70121b`) in
`artifacts/native-acceptance-current-window-diagnostics-bound3.json`. Two fresh
read-only capture attempts timed out; the returned accessibility tree exposed
only window chrome. No OS input was sent, no screen-reader speech was observed,
and `native_os_input_verified` remains `false`. Real Windows input, keyboard-only
completion, NVDA/Narrator speech, expert Max/Blender/Maya review, presentation
FPS, interactive responsiveness, supported-platform policy, and public-alpha
publication remain open.


## GPU benchmark evidence

- Report: `artifacts/viewport-benchmark-alpha-readiness-20261114.json`
- Report SHA-256: `475bdbc9fb5cd711263c8563564b8498c7a6c8c5c7e7998f28b3244c61355bb0`
- Release app SHA-256: `060b546de9420492fa5bc7bef266781af09fda2f2a43358aa93d9f0a2513b863`
- Adapter: NVIDIA GeForce RTX 3090 Ti, Vulkan
- 224-side case: 50,625 vertices, 100,352 triangles, 11.6811 ms warm
  completion median, 12.3074 ms p95, zero warm cache rebuild/upload deltas.

This does not close presented-FPS, compositor, interactive-startup, native input,
reader, expert, support, or public-alpha gates.
