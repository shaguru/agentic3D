# Keymap exchange

EZEE stores user overrides separately from its built-in Max, Blender, Maya, and
EZEE presets. The shortcut editor can exchange the effective shortcuts for the
current profile as a versioned JSON file. This is useful for moving a small
shortcut setup between machines or keeping a project-specific variant under
version control.

This shortened example illustrates the file structure. Use an editor export
for the complete binding list; an incomplete handcrafted profile is rejected.

```json
{
  "schema_version": 1,
  "profiles": [
    {
      "name": "Blender",
      "navigation": "blender",
      "mouse_navigation": "blender",
      "mouse_navigation_config": {
        "orbit": {"button":"middle","ctrl":false,"shift":false,"alt":false},
        "pan": {"button":"middle","ctrl":false,"shift":true,"alt":false},
        "invert_wheel": false
      },
      "selection_semantics": "contextual_component_mode",
      "tool_activation": "shortcut_or_search",
      "conflict_policy": "reject_and_explain",
      "version": 1,
      "bindings": [
        {"key":"G","action":"move","ctrl":false,"shift":false,"alt":false,"context":null}
      ]
    }
  ]
}
```

Exports contain the complete effective binding rows for one profile. The
profile name, navigation policy, action, modifier chord, and context remain
owned by the shipped preset. Imports can change key names, including an empty
key for an unbound action. They cannot add actions, change contexts, create
duplicate chords, or change the preset structure. The entire file is validated
before any draft is changed.

Binding contexts are deliberately bounded. Omit `context` (or use `"any"`) for
a global shortcut. The accepted context names are `object`, `mesh`,
`mesh_component`, `uv`, `animation`, `node`, `material`, `text_field`, and
`viewport_navigation`. `mesh` is the broad component family and overlaps
`mesh_component` for conflict checks; the other named contexts are disjoint.
Context names are case-sensitive and may not contain surrounding whitespace.
An unknown context is rejected before import, because the native dispatcher
would otherwise keep a shortcut that can never be reached. Context validation
is independent for each Max, Blender, Maya, and EZEE profile and preserves the
existing round-trip rule that only key names may change.

The optional `pointer_bindings` array carries explicit pointer intent without
changing the built-in presets. `button` rows name Primary/Left, Middle, or
Secondary/Right and may use Ctrl, Shift, Alt, and a `mesh` context. `wheel_up`
and `wheel_down` rows use modifiers and context only. `double_click` rows add
the click-count distinction, while `tool_hold` rows require exactly one mouse
button or canonical keyboard key plus `hold_ms` from 50 to 5000. Duplicate
pointer triggers in the same modifier/context scope are rejected atomically.
These records are portable input descriptions; OS delivery and human-reader
acceptance remain separate gates.

Use **Edit shortcuts**, set the **Keymap JSON file** path, and choose **Export
draft** or **Import draft**. Import is disposable until **Apply**. Exporting an
existing path preserves the previous file as `.bak`. **Reset preset** restores
the shipped profile and removes its local overrides.

`mouse_navigation` names the built-in Max, Blender, Maya, or EZEE pointer
mapping. Add `mouse_navigation_config` to override only the viewport gestures:
Orbit and Pan each choose Primary/Left, Middle, or Secondary/Right plus Ctrl,
Shift, and Alt; `invert_wheel` reverses dolly direction. The mapping is
validated as a whole, including a distinct Orbit and Pan gesture, before it is
applied. Keyboard binding rows are independent and remain unchanged.

The exchange format is intentionally independent from `keymap-overrides.json`:
the latter is an internal settings file containing only differences from the
built-in presets and should not be edited by hand. The native shortcut editor
also exposes the validated Mouse navigation section; changing it creates an
effective profile override while leaving the keyboard rows intact.
