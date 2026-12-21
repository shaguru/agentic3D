# 0048 — Development-candidate platform support floor

Date: 2026-11-14

Status: adopted for development candidates; public-alpha support floor pending
acceptance evidence.

## Decision

Distribute the native editor and headless CLI as a **Windows x64 portable
candidate**. The reference configuration is Windows 10 Pro 22H2 (build
19045), x64, with a Vulkan-capable wgpu adapter. The RTX 3090 Ti/Vulkan host
is a measurement reference, not a minimum GPU, VRAM, driver, or performance
requirement.

Builds must keep the CLI, native editor, Python SDK, MCP adapter, examples, and
documentation from one package together. Each candidate is identified by its
archive SHA-256 and binary hashes. A fresh extraction and the packaged
verification record are required before treating a candidate as reproducible.

Linux headless core/CLI remains experimental. Linux and macOS native UI are
outside the current candidate distribution until a native acceptance matrix is
run. Windows 11 may be added after an explicit run; a successful Windows 10
run does not imply Windows 11 support. Device-loss recovery and lower-end GPU
requirements remain open release gates.

## Rationale

The project has verified a Windows reference workflow and a separate headless
path, but it does not yet have evidence for an oldest supported Windows build,
minimum adapter, or cross-backend UI behavior. Publishing a numeric floor now
would turn an observed machine into an unsupported guarantee. A narrow,
evidence-based candidate policy lets users test the application while keeping
the missing matrix visible.

## Verification and consequences

Candidate reports must include the OS build, GPU/driver/backend, binary hashes,
compatibility output, and whether the workflow used native OS input, injected
egui events, direct native actions, or headless commands. The policy does not
authorize public-alpha publication, an installer, or a remote service.

The current package details and update/rollback procedure live in
[`SUPPORT_POLICY.md`](../SUPPORT_POLICY.md). This decision does not change the
native project schema, command registry, or transport versions.

