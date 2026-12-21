# Shared interaction dispatch planning

## Scope

`interaction_dispatch` resolves one human shortcut or agent alias through the
existing shared interaction vocabulary. It accepts the three proposed
compatibility profiles (`3ds_max`, `blender`, and `maya`), normalizes familiar
profile and hotkey spellings, and returns a deterministic plan containing the
canonical command, agent invocation, input source, intent, and unavailable
capabilities.

The supported intents are `preview`, `apply`, `reset`, and `cancel`. Unknown
profiles, commands, and hotkeys are explicit errors. A profile hotkey that maps
to more than one command is rejected with the complete sorted conflict list;
for example, `E` in the proposed 3ds Max profile is ambiguous between
`extrude` and `transform`.

## Safety boundary

This module is a planning and discovery layer. It never calls the command
registry or native-action registry, reads a scene, allocates IDs, changes
selection, writes history, or mutates geometry. Every plan reports
`execution_available: false` and `mutation_available: false`, with an explicit
reason for the requested intent. The public dispatcher remains unavailable
until scene, numerical, transaction, and transport gates are qualified.

## Focused evidence

The module unit tests cover agent-alias resolution, profile-specific hotkeys,
normalization, ambiguous Max bindings, unknown/conflicting inputs, all four
intent states, and the versioned discovery document. The public integration
tests cover the same read-only boundary after the parent lane exports the
module from `ezee-core`.
