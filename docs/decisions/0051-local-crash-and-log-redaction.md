# 0051 — Local crash handling and diagnostic redaction boundary

Date: 2026-11-14

Status: adopted for development candidates; automatic crash reporting and
public support contacts remain open.

## Decision

Keep diagnostics local by default. EZEE does not require telemetry, an account,
or a hosted crash service. Native and headless reports may include structured
errors, command origins, revision/digest information, backend identifiers, and
asset diagnostics needed for local recovery. They must not include bridge
tokens, descriptor contents, environment secrets, or raw project/texture bytes
unless the user explicitly chooses to attach a reproducer.

Before sharing a report, the operator must inspect and redact local paths,
object names, image names, project content, and command payloads. A bridge
descriptor/token is never an ordinary issue attachment. Keep the original
project and journal locally; use a copied/minimized project for a public
reproducer.

Unexpected panics, worker disconnections, device-loss messages, and output
failures must release their task slot, preserve the last committed document,
and present a recoverable local error where the owning subsystem supports it.
Autosave/recovery copies are the recovery mechanism; no automatic upload is
performed. A native crash may still require normal process restart, and this
decision does not claim universal panic recovery or complete redaction.

## Rationale and verification

Local-first diagnostics fit the small, offline-friendly product contract and
avoid collecting user geometry or textures by surprise. The existing command
and render paths already expose structured errors and atomic publication guards;
the explicit redaction boundary prevents those useful diagnostics from being
mistaken for a safe-to-share bundle.

Candidate verification checks that bridge descriptors are removed on clean exit,
that render failures/cancellation release their worker slot, and that support
reports identify the exact package without exposing tokens. The December 8, 2026 implementation of `python -m ezee.support` limits its optional shared summary to known error/status labels, numeric counts, and the CLI executable fingerprint. Actual-project and unknown-label tests verify that paths, names and diagnostic messages do not pass through. Automatic redaction of arbitrary logs,
crash dump retention, symbolized reports, and public security/support contacts
require a later implementation and policy review.

See [`SUPPORT_POLICY.md`](../SUPPORT_POLICY.md),
[`SECURITY.md`](../../SECURITY.md), and
[`AGENT_API.md`](../AGENT_API.md#connect-to-the-live-native-editor).

