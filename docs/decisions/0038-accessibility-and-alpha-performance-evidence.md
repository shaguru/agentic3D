# 0038 — Accessibility foundation and measured alpha boundaries

Date: 2026-10-29

Status: development integration; native usability and public-alpha gates open.

## Decision

Enable the existing eframe AccessKit integration and add descriptive semantic
names, values, label relationships, and visible keyboard focus to the core
toolbar, project, timeline, keymap, Help, and command search controls. Give
command search initial focus, Up/Down result navigation, Enter dispatch, and
Escape closing. Reuse the public action catalog and command path.

Test the real egui AccessKit tree and input/focus behavior rather than treating
tooltips or adjacent text as sufficient accessibility evidence. Keep native
Windows input, NVDA/Narrator acceptance, and the remaining panel audit open.
See [Accessibility status](../ACCESSIBILITY.md).

Add a public-SDK headless performance harness with raw samples, medians,
nearest-rank p95, binary SHA-256, machine identity, fixture counts, and explicit
timing boundaries. Ship the evidence only with a matching CLI hash. Treat
measured dense-scene costs as optimization evidence and retain the original
performance budgets. See [Performance measurements](../PERFORMANCE.md).

## Rationale and scope

AccessKit uses the existing UI framework's platform integration; it adds
dependencies and native accessibility support. This is an intentional addition
for a human-usable editor, with no embedded Python or new mandatory service.
Actual assistive-technology usability still requires native acceptance.

The first dense run covers 101,400 vertices and 196,608 triangles distributed
over 24 planes. Source/viewport summaries take about 2.7 seconds, capped
snapshots 2.83 seconds, adding Bevel to a small cube inside that scene 3.97
seconds, and saves 6.10 seconds. The cube-only evaluated response takes about
1 ms. These are end-to-end SDK measurements, not isolated kernel profiles.
They justify profiling scene-wide validation, cloning, and serialization.

The benchmark does not prove native UI startup, interactive FPS, a single
100k-vertex mesh editing budget, save responsiveness, or GPU recovery. A
documented development candidate policy is distinct from supported public
publication. No broad release gate is closed by this decision.

## Compatibility and verification

The native file schema stays at 21. Scene/native registries, action names,
Python/CLI/MCP command contracts, and transport versions are unchanged.
The integration record and extracted-package verification identify the tested
binaries and checks; the latest source alone is not proof of a successful run.
