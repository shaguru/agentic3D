# Workspace layouts

EZEE stores human-facing panel arrangements separately from native project
content. The default collection contains three named layouts:

- **Modeling** — viewport, outliner, properties, and timeline visible.
- **Animation** — the timeline is taller for frame work.
- **Focused** — the outliner and properties are hidden for a larger viewport.

The toolbar Workspace selector switches between saved layouts. The Workspace
editor exposes panel visibility plus bounded outliner width, properties width,
and timeline height. **Reset** restores the current layout defaults; **Save
workspace** validates and writes the collection to the user settings location.
Existing settings are copied to a `.bak` file before replacement, and malformed
or unknown layout data is rejected without replacing the last valid file.

Workspace state is session/UI state. It is not part of the scene digest,
revision, command journal, undo stack, or native project file. This keeps a
layout change safe to make while an agent is editing geometry and means two
people can use different arrangements for the same `.ezee` project.

The current implementation intentionally keeps the layout model small and
predictable. Free-form dockable tabs, arbitrary splitters, and per-document
workspace overrides are future work.

## Acceptance checklist

- [x] Defaults load when the settings file is absent.
- [x] Named layouts round-trip through JSON.
- [x] Widths/heights and visibility flags are bounded and validated.
- [x] Save is atomic and preserves a backup of an existing file.
- [x] Reset changes only the in-memory layout until Save is requested.
- [x] Switching layouts does not mutate scene content or command history.

Source coverage lives in `crates/ezee-app/src/session.rs`; native controls are
in `crates/ezee-app/src/main.rs`.
