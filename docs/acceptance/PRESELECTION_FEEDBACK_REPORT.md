# Preselection feedback acceptance

The native viewport now has a session-local preselection model that can be fed
by the existing CPU picking path before a click or drag commits a command.
Object, vertex, edge, and face candidates are represented by stable source
IDs. Face and edge candidates are tinted cyan in the viewport mesh cache so
hover feedback remains visually distinct from the orange selected state and
gold active element.

Preselection is anchored to the project UUID, document revision, and the
camera plus clipping fingerprint. A candidate is cleared automatically when
any of those inputs changes, preventing a delayed pointer event from
highlighting a retired component. Hidden or missing objects are rejected
without changing scene content or history. Callers can also publish explicit
`InactiveObject` and `EditingBlocked` reasons when the current interaction
policy prevents a component from becoming selectable.

The state is deliberately not serialized and has no command or undo entry.
Vertex candidates are exposed through the same target API; the native marker
layer can use that target to enlarge/tint a single projected vertex while the
mesh cache provides the face and edge GPU tint. The active application wiring
can therefore keep its current mode-specific pointer policy while sharing one
stale-state guard.

## Verification

- `cargo fmt --all` — passed.
- `cargo test -p ezee-app viewport --no-default-features` — **44 passed,
  10 GPU tests ignored** on this host.
- Focused tests cover session/history immutability, hidden-object rejection,
  stale camera invalidation, deterministic reason text, and distinct target
  kinds.

The CPU picking API remains visible-only for component hits. Select-through,
active-object policy, and pointer event routing remain owned by the interaction
layer; this report covers the shared preselection state and visual cache hook.
