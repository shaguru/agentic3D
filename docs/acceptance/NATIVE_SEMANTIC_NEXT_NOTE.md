# Native semantic observation preparation

Prepared 2026-11-04. This note records a read-only preparation step for the
native acceptance gate. It does not claim Windows packet delivery, visible
application semantics, screen-reader output, or public-alpha readiness.

## New read-only diagnostic path

The native input helper now supports `--prepare-observation`. It reads an
existing single-shot report or finalized resumable session and emits a new
observer template:

```powershell
python tools/verify_native_os_input.py `
  --prepare-observation artifacts/native-session-RUN.json `
  --output artifacts/native-session-RUN-semantic.json
```

The command performs no Win32 calls, does not launch an app, does not send
input, and does not modify the dispatch source or its immutable checkpoint
directory. Its output contains:

- the seven required workflow rows, all `not-run` with empty evidence;
- explicit expectations for each row so an observer records visible results
  instead of packet counts;
- dispatch validity and the precise reason a trace is blocked;
- ordered event summaries and committed chunk ranges;
- a `dispatch_binding` containing the raw report SHA-256, session ID, session
  head, immutable record head, frozen app hash, and recorder source hash.

The template is refused if its output would overwrite the source or an
existing observation file. Active or corrupt sessions receive diagnostics with
the blocker retained; they cannot receive a promotable binding. A session must
be finalized and its full immutable record chain must validate before it
becomes eligible for a complete semantic review. A legacy single-shot report
can still receive diagnostics, but a one-packet trace cannot cover seven
disjoint semantic steps. All generated rows remain unobserved.

## Binding and annotation rules

An external observer fills the generated template with actual visible results,
assertions, observer identity, and successful `event_sequences` for each step.
Preserve the generated `dispatch_binding` unchanged. Session annotation now
requires it; a generic unbound manifest is insufficient. If the source is
still active, finalize it first and generate a fresh template afterward.

Annotation verifies the binding against the exact raw report being annotated.
A binding from another session, another finalized head, another executable,
another recorder source, or altered raw bytes is rejected before output is
written. Single-shot annotation remains compatible with existing unbound
manifests; if a binding is provided, it must match the source.

The observer's `event_sequences` remain subject to the existing rules: every
passed step must reference successful events, references must be disjoint and
in workflow order, and every requested event in the trace must match its
recorded key/click payload. The finalized session's hash chain is checked
again during annotation. The semantic gate can only pass after all those
checks and external visible observations succeed.

## Validation and limits

The focused mocked helper suite now passes **61 tests**. It covers observer
template generation, legacy diagnostics, session identity and hash binding,
changed raw bytes, missing/mismatched bindings, active/corrupt sessions,
source/output immutability, bounded evidence reads, read-only option guards, and the existing session,
dispatch, malformed-input, and gate cases. Python compilation passes.

The test suite uses mocked Win32 APIs and synthetic reports. It proves the
recorder's evidence boundary and consistency guards. It does not prove that
the current desktop capture provider can show the editor, that Windows
delivered a packet to the editor, that a modeling result appeared, or that
NVDA/Narrator spoke the controls. Those remain required external observations.

## Current blockers

- The workspace has development binaries in `target/release` whose identities
  may differ from the root copies and historical package records. Freeze one
  extracted candidate and recheck its hashes before and after a fresh run.
- The retained computer-use attempt exposed window chrome only and timed out
  before input. A new run needs either a working capture/accessibility channel
  or a named local observer with retained display evidence.
- The three presets, keyboard-only traversal, screen-reader announcements,
  human/agent draft conflict, expert review, FPS/latency, support matrix, and
  public-alpha decision each remain independent open gates.
