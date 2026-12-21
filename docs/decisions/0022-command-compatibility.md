# 0022 — Explicit command and file compatibility contract

Date: 2026-10-27

Status: implemented development contract.

## Decision

Expose one read-only `protocol.compatibility` document through the Rust JSON-RPC
service, Python `Client.compatibility()`, MCP `ezee_compatibility`, and the
`ezee compatibility --json` CLI command. The document reports the application
version, native project schema read/write range, command-registry version and
command-version range, command-log replay policy, and local transport
identifiers.

Native project files may migrate readable schemas 1 through the current schema
in memory and are written back using the current schema. Command names and
result fields are stable within a command-registry version. Command journals
remain strict reproducibility artifacts: replay requires an exact application,
project schema, registry, revision, content digest, and allocation-state match;
cross-version replay is rejected rather than guessed.

## Rationale

Agents need a cheap way to negotiate the contract before sending a mutation or
attempting a journal handoff. `protocol.describe` already included individual
schema numbers, but callers had to infer their relationship. A compact,
read-only compatibility document makes the policy discoverable through every
supported transport while keeping the typed command registry as the source of
truth.

## Evidence

`crates/ezee-core/src/protocol.rs`, `python/ezee/__init__.py`,
`python/ezee/mcp.py`, `crates/ezee-cli/src/main.rs`, the command-log version
tests, and the Python client/MCP integration tests.

