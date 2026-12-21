# Independent mouse navigation mappings

Date: 2026-11-07

The keymap exchange now carries an optional `mouse_navigation_config` beside
the existing keyboard bindings. Each config chooses Orbit and Pan gestures
from Primary/Left, Middle, or Secondary/Right with independent Ctrl, Shift,
and Alt modifiers, plus wheel inversion. A config must use distinct gestures;
malformed or colliding mappings are rejected atomically.

Profiles without an override resolve the existing Max, Blender, Maya, and EZEE
presets. Profiles with an override retain their keyboard binding rows and use
the portable mapping through `Profile::resolved_mouse_navigation`. The native
shortcut editor exposes a separate Mouse navigation section, so changing a
pointer gesture never edits a command key.

Evidence:

- `crates/ezee-app/src/keymap.rs`: serializable mapping types, validation,
  exchange merge/export, editor controls, and round-trip tests.
- `crates/ezee-app/src/interaction.rs`: `navigate_with_config` and a custom
  gesture test proving Orbit changes while the Move shortcut remains unchanged.
- `docs/KEYMAPS.md`: exchange format and user workflow.

Parent integration: replace the native viewport call's mapping-name argument
with `self.profiles[self.profile].resolved_mouse_navigation()` and call
`interaction::navigate_with_config(&response, &mut self.camera, &navigation)`.
The legacy `interaction::navigate` wrapper remains available for callers that
only have a preset name.
