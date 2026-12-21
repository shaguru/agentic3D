# V15 native performance report

Date: 2026-11-01

This report records the scripted native performance probe for the final V15
development package. It is CPU/UI timing evidence only. The probe sends no OS
pointer or keyboard input and does not measure presented FPS, compositor
latency, screen-reader behavior, or user-visible pointer-to-change latency.

## Candidate and host

- Package: `ezee-3d-0.1.0-dev-alpha-responsive-v15-final-verified-20261101`
- App SHA-256: `385dd3b9e5fb554e215079fa5e11ac200a3ed015813ba42212e6aafa6669d240`
- Harness: `tools/benchmark_native.py`
- Harness SHA-256: `17d8dcd50f724ec5ac3475205777cd205baa5cab88bd292082169a14f47a2cac`
- Host: Windows 10 build 19045, NVIDIA GeForce RTX 3090 Ti, Vulkan
- Fixture: one deformed quad terrain object, 320 side, 103,041 vertices,
  204,800 triangles, three repeats for warm/action stages

## Results

| Startup | First ordinary UI + viewport completion | Warm update median | Object apply median | Save median | Small render median |
|---|---:|---:|---:|---:|---:|
| Default cube | 740.1792 ms | 31.9722 ms | 827.0060 ms | 1,295.9561 ms | 85.0672 ms |
| Empty scene | 769.6642 ms | 32.6451 ms | 832.3906 ms | 1,073.5393 ms | 52.9323 ms |

The startup values are measured from the native probe's main-entry boundary,
not a qualified interactive-startup budget. The save and render values include
their synchronous native work and output handling as defined by the harness.

## Evidence

- Default report: `artifacts/native-performance-v15-20261101.json` (SHA-256
  `984bd70cd3f8c6313965e112e0573d9a98700f4f3e86f5809c77eaad66f5a166`)
- Default log: `artifacts/native-performance-v15-20261101.log` (SHA-256
  `5b90439f463e13c04edf152b0997d536a0cdd419dd274f2ad4aeaa87382cb6ab`)
- Empty report: `artifacts/native-performance-v15-empty-20261101.json` (SHA-256
  `2d89e6d2adf0d601467386dde8684c07161ef9356c4d99acd5ec1bf6952549d6`)
- Empty log: `artifacts/native-performance-v15-empty-20261101.log` (SHA-256
  `083dc4844fa6ed76666af8fae0c6d25c8908226d6233a73c0de7655fcc680bda`)

Both reports pass the harness preservation checks: isolated settings, preview
content, Apply/Undo, Save/reopen digest, and Render digest. Both explicitly
retain `native_os_input_verified: false`, `presentation_fps_verified: false`,
`interactive_startup_verified: false`, and `public_alpha_gates_complete: false`.

This evidence does not close the 100 ms committed-edit target or any native
input, reader, FPS, support, or public-alpha gate.

## Large-mesh viewport evidence contract

The opt-in GPU viewport benchmark is a separate measurement from the scripted
native probe above. It uses the production `Viewport` renderer at 1280×720 and
keeps OS input, compositor presentation, UI composition, texture readback, and
application FPS outside its boundary. The fixture is a validated,
explicitly-triangulated deformed quad terrain. A side of 224 contains 50,625
vertices and 100,352 triangles, which is the closest retained fixture to the
100k-triangle viewport target without exceeding the benchmark's bounded input.

Run it only on a release build with a fresh output path:

```powershell
$env:EZEE_VIEWPORT_BENCH_SAMPLES = "7"
$env:EZEE_VIEWPORT_BENCH_SIDES = "32,64,224"
$env:EZEE_VIEWPORT_BENCH_OUTPUT = "artifacts/viewport-benchmark.json"
cargo test -p ezee-app viewport_benchmark_dense_terrain --release -- --ignored --nocapture
```

Each case records a source digest, cold and warm completed timings, raw warm
samples plus median/p95/min/max summaries, and cache deltas. The cold render
must build one local mesh and one draw for its one visible object. Camera-only
warm renders must report zero local builds, draw uploads, world updates, and
normal uploads. These assertions prevent a timing result from hiding repeated
large-mesh work behind cumulative counters. This benchmark was not executed as
part of this documentation update; a future result must retain the emitted JSON
and the exact release binary identity before it can inform the open 60 FPS gate.

The native probe's 320-side fixture remains the CPU/UI evidence at 103,041
vertices and 204,800 triangles. Its timings and preservation checks are not a
viewport FPS claim, and neither benchmark closes the 100 ms edit, native input,
presentation, or interactive-startup gates.


## Release GPU viewport benchmark — 2026-11-14

The production viewport benchmark ran on the release app with an NVIDIA
GeForce RTX 3090 Ti using Vulkan. It measures synchronous render submission and
device completion, excluding UI composition, presentation, texture readback,
and OS input. It is evidence for renderer/cache behavior, not a presented-FPS
claim.

| Grid side | Vertices | Triangles | Cold completion | Warm median | Warm p95 | Warm CPU submit median |
|---:|---:|---:|---:|---:|---:|---:|
| 32 | 1,089 | 2,048 | 10.5288 ms | 0.6194 ms | 0.6776 ms | 0.2026 ms |
| 64 | 4,225 | 8,192 | 39.1203 ms | 0.9942 ms | 1.1044 ms | 0.3659 ms |
| 224 | 50,625 | 100,352 | 790.8711 ms | 11.6811 ms | 12.3074 ms | 8.6879 ms |

Every case reports one cold local build and draw upload, then zero local builds,
draw uploads, world updates, and normal uploads during camera-only warm frames.
The benchmark test and all three cache-reuse assertions pass.

- Release app SHA-256: `060b546de9420492fa5bc7bef266781af09fda2f2a43358aa93d9f0a2513b863`.
- Report: `artifacts/viewport-benchmark-alpha-readiness-20261114.json`.
- Report SHA-256: `475bdbc9fb5cd711263c8563564b8498c7a6c8c5c7e7998f28b3244c61355bb0`.
- Command: `cargo test -p ezee-app --bin ezee-app viewport_benchmark_dense_terrain --release -- --ignored --nocapture`.

The 100 ms committed-edit target, presented 60 FPS, compositor latency,
interactive startup, native input, reader, support, and public-alpha gates remain
open.
