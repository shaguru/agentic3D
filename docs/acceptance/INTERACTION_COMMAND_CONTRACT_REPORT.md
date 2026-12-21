# Human/agent interaction command contract

## Scope

This slice adds a versioned, metadata-only vocabulary for the first shared
human and agent modeling tools:

| Descriptor | Existing registry aliases | Agent invocation |
| --- | --- | --- |
| `bevel` | `mesh.bevel`, `mesh.bevel_options`, `ui.bevel` | `bevel` |
| `extrude` | `mesh.extrude`, `mesh.extrude_options`, `ui.extrude` | `extrude` |
| `loop` | `mesh.loop_cut`, `mesh.loop_cut_multiple`, `mesh.loop_cut_offset`, `ui.loop_cut` | `loop_cut` |
| `inset` | `mesh.inset`, `mesh.inset_options`, `ui.inset` | `inset` |
| `transform` | `scene.transform`, `ui.move`, `ui.rotate`, `ui.scale` | `transform` |
| `boolean_preview` | `general_boolean_preview` | `boolean_preview` |

Rust exposes `interaction_contract()` and Python exposes
`ezee.interaction_contract.command_interaction_contract()`. Both documents
carry version `1`, the same descriptor names and aliases, and a fresh nested
copy is returned to Python callers so discovery metadata cannot be mutated by
an agent.

## Shortcut profiles

The contract includes proposed defaults for `3ds_max`, `blender`, and `maya`.
Bindings are labelled `proposed_compatibility` and are user-overridable. They
are a shared vocabulary layer, not a claim that every host application ships
the same shortcut in every component mode. Profile conflict policy is
`reject_and_explain`; native execution remains in the separate action
registry.

## Safety boundary

The interaction document is descriptive only. Its top-level
`execution_available` and `mutation_available` fields are false, and every
descriptor carries the same false gates. Existing command and native-action
APIs are unchanged; a later G5 implementation can add a guarded dispatcher
after the scene, history, selection, and transaction gates are qualified.

## Focused evidence

- Python: `python/tests/test_interaction_contract.py` covers versioning,
  six-command coverage, all three profiles, explicit non-execution, and
  mutation isolation.
- Rust: `interaction_contract` unit tests cover unique descriptors, profile
  completeness, read-only Boolean preview, and false execution/mutation
  gates.

