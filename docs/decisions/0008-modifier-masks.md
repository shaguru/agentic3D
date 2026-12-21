# 0008: Explicit component masks for Bevel modifiers

Date: 2026-10-25  
Status: accepted for the development slice.

## Decision

The initial Bevel modifier accepts two optional arrays: `edge_mask` (canonical
endpoint pairs) and `vertex_mask` (positive component IDs). Empty arrays preserve
the original all-edge behavior. Exactly one array may contain values. Edge masks
use the complete bounded edge-bevel range (`segments=1..=16`, `profile=0.05..=0.95`);
vertex masks use the existing one-segment midpoint kernel (`segments=1`,
`profile=0.5`). The command path canonicalizes and sorts references before
validation, while persisted values are required to already be canonical and sorted.

Masks identify components in the mesh entering that modifier's stack position.
They are therefore source references for the first modifier and evaluated-input
references for later modifiers. They do not follow the live selection, do not
implicitly remap after topology changes, and do not use derived evaluated IDs as
editable handles. A stale reference fails evaluation atomically. Earlier enabled
modifiers, shape-key evaluation, and the selected viewport/render target determine
the input mesh used for resolution.

Both viewport and render stacks are evaluated before a modifier edit, source edit,
reorder, or prefix apply commits. A failed mask leaves geometry, selection,
revision, allocator watermarks, history, and the current draft unchanged. Mute,
visibility, and target behavior remain the existing modifier contract: an inactive
modifier retains its mask and is revalidated when enabled for a target.

## Why

All-edge Bevel is useful for a quick hard-surface pass, but production modeling
usually limits a bevel to a known edge set or corner set. Explicit masks provide
that control without adding hidden selection state or a second modifier type.
They also map cleanly to agents: an agent can discover stable source IDs, send a
typed command, inspect the result, and save the same data a human sees in the
inspector.

The mask is part of the complete typed modifier value. Native drafts therefore
use the same `modifier.set` transaction as width, segments, profile, and visibility.
The inspector offers “Add Bevel from selection”, “Use selected edges”, “Use
selected vertices”, and “Clear mask”; Save includes any pending mask draft.

## Persistence

Schema 9 stores masks in every typed Bevel value. Schemas 1–8 migrate in memory;
missing arrays default to empty and preserve existing all-edge output. Save writes
schema 9 (and later), while Open leaves the legacy source bytes untouched. Unknown future
versions continue to reject before loading the document layout.

## Rejected alternatives

- A separate `modifier.add_bevel_selected` command would duplicate validation and
  make UI/API parity harder.
- A bitset or array-index mask would break when topology is reordered or expanded;
  endpoint and component IDs are already the stable command references.
- Silently dropping stale IDs would produce a visually plausible but incorrect
  render. Explicit failure is safer for both humans and agents.
- Automatic remapping through every earlier modifier would require topology
  lineage for all future modifiers. The first contract keeps the boundary explicit
  until a general remapping system exists.

## Evidence and follow-up

`crates/ezee-core/tests/modifier_masks.rs` covers kernel parity, canonicalization,
invalid mixed/duplicate/stale IDs, visibility, reorder, prefix apply, dry-run,
history, save/reopen, and schema-8-to-9 migration. Native unit coverage checks mask
construction and draft-safe saves. Python and MCP subprocess tests cover schema
discovery, evaluation, save/reopen, target visibility, and rollback. Custom
profile curves, miter/clamp modes, global overlap detection, and general mask
remapping remain separate roadmap items.
