# 0037 — Evidence-based development candidate support

Date: 2026-10-29

Status: adopted for development candidates; supported public-alpha release pending.

## Decision

Document candidate support scope, build identity, file/API compatibility,
updates, rollback, and problem reports in
[Support policy](../SUPPORT_POLICY.md). Distribute the native candidate as a
Windows x64 portable package and preserve the implemented runtime compatibility
contract from decision 0022.

The observed reference host is Windows 10 Pro 22H2 x64, build 19045
(`10.0.19045`), Intel Core i9-10980XE, and NVIDIA GeForce RTX 3090 Ti with
Vulkan. The host reports driver `32.0.15.7247` and Python 3.10.4. These are
tested configurations, not minimum requirements. Windows 11, other devices/
backends, macOS/native Linux, and a lower-end hardware floor remain unverified.

The package name and archive SHA-256 identify a development candidate; the
application's current `0.1.0` version alone does not. Keep the binary pair and
SDK/MCP sources from the same package together. Updates use fresh extraction
and project copies; the producing package and original native file remain the
rollback and journal-reproduction reference.

## Rationale

The application can negotiate exact file, registry, command, journal, and wire
versions, but that does not establish an operating-system or hardware support
floor. Turning a successful reference-machine smoke into a broad support claim
would hide the missing validation. A concrete candidate policy allows testing
and useful reports without presenting the current build as a public alpha.

## Evidence and open gates

`protocol.compatibility` currently reports schema 21/readable schemas 1–21,
version-1 registries/commands/journals, JSON-RPC 2.0, and native bridge
`ezee-local-1` with descriptor schema 1. These values were queried from
`target/release/ezee.exe` on 2026-10-29. Python's package metadata declares
3.10+, and `rust-toolchain.toml` pins Rust 1.88.0.

The human-ready Windows package has binary hashes and a fresh-extraction record;
`artifacts/human-ready-final-verification.json` records 502 Rust tests and all
184 Python cases including the separately run live GPU bridge case. Native
screenshots and discovery do not prove OS-input delivery; the recorded capture
attempt timed out before sending input.

No Cargo tests or platform matrix runs were added for this documentation.
Minimum OS/GPU requirements, OS-input/accessibility/expert/performance gates,
public support/security contacts, distribution, and supported publication remain
open. This decision does not authorize or perform external publication.
