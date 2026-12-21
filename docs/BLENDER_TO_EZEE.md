# Blender to EZEE

EZEE keeps Blender's direct modeling rhythm—Tab for component editing, number keys for sub-object modes, `G/R/S` transforms, `E/I` modeling tools, and a searchable action palette—inside a smaller, explicit command system. Blender files are not the native project format; use the supported glTF/OBJ subsets for interchange and `.ezee` for full fidelity.

## First five minutes

1. Start `START_EZEE.cmd` from the Windows package, or run `cargo run -p ezee-app`.
2. Pick **Blender** in the welcome dialog. The profile is remembered and can be changed from the top-right selector.
3. Create a cube with **+ Create** or `F3` → **Create primitive**.
4. Navigate with middle-mouse orbit, Shift+middle-mouse pan, and the wheel for zoom. Press `F` to frame selected and `Home` to frame all.
5. Press `Tab`, then `1`, `2`, or `3` for vertex, edge, or face mode. Select a face and use `E` for Extrude or `I` for Inset; use `Ctrl+B` for Bevel and `Ctrl+R` for Loop cut.
6. Apply numeric values in the non-modal Operation panel. `Escape` cancels the draft; **Apply** creates one undoable command. Enter a new `.ezee` path in the Project field and save with `Ctrl+S`. Apply the Render settings and choose **Render PNG** to write an image beside the project.

EZEE remains right-handed, meters, and Z-up regardless of profile. The profile changes interaction vocabulary and bindings only.

## Blender-to-EZEE shortcut map

| Intent | Blender profile | EZEE behavior |
|---|---|---|
| Select | left click / Select action | Viewport select |
| Move / rotate / scale | `G` / `R` / `S` | Gizmo or numeric component/object transform |
| Component mode | `Tab` | Toggles object/component mode |
| Vertex / edge / face | `1` / `2` / `3` | Source-cage modes |
| Extrude / inset | `E` / `I` | Operation panel with distance and validation |
| Bevel | `Ctrl+B` | Selection or all-edge bevel |
| Loop cut | `Ctrl+R` | Hover placement or numeric multiple cuts |
| Frame selected | `F` | EZEE's shipped fallback for this action |
| Orbit / pan / zoom | `MMB` / `Shift+MMB` / wheel | Profile navigation |
| Delete | `X` or `Delete` | Deletes selected components/objects |
| Undo / redo | `Ctrl+Z` / `Ctrl+Shift+Z` | Shared transaction history |

Search `F3` when an action is not bound in the current context. The context menu is the same catalog. **Edit shortcuts** stores per-profile overrides in `keymap-overrides.json`.

## Modeling translation

Blender's selection semantics map closely to EZEE's source-ID component selection. Box select uses replace, Shift-add, Ctrl-subtract, and an explicit **Select through** toggle. **Shift+B** starts lasso selection. All, None, Invert, Grow, Shrink, Linked, Boundary, Loop, and Ring are available from the action catalog and the shared `selection.modify_components` command.

Extrude supports connected regions, Individual faces, averaged normals, and an explicit local direction. Inset supports individual faces, convex regions, true distance, or percentage. Loop cut can place one or more evenly spaced cuts and can slide the resulting complete quad loop. Bevel supports width, segments, scalar/profile curves, miter, and local overlap clamping. Open boundary corner and open interior-edge modes are explicit choices rather than implicit behavior.

The Properties stack is non-destructive by default. Bevel, Mirror, Array, Solidify, Subdivision, Weighted Normal, XForm, and Simple Deform can be reordered, muted, previewed, rendered, applied, or removed. Source and evaluated geometry remain queryable separately.

## Animation, materials, and render

The timeline stores transform and shape-key keys with Linear or Step interpolation. **Auto-key transform edits** is an explicit session setting. Shape keys are edited in an isolated target view and keyed by weight. Material properties and supported modifier values can also be keyed. Named actions/clips and a full dope-sheet editor remain planned.

Materials use scene-linear PBR base color, metallic, roughness, emission, AO, and project-relative base-color textures. The CPU renderer produces deterministic PNG stills and frame ranges with point lights, hard shadows, and limited reflection. The viewport shares the saved scalar material and direct-light inputs; environment/IBL and reflection parity are still limited.

## Agent bridge

The Python SDK, CLI, JSON-RPC, and MCP adapters invoke the same commands as the UI. An agent can create, select, extrude, inset, bevel, add modifiers, assign materials, key animation, save, and render without relying on screen coordinates. Use `scene.summary` for compact metadata and `scene.snapshot` for bounded all-edge wireframes. Expected project revision guards make concurrent edits explicit.

## Current boundary

This is a focused Blender-style workflow, not Blender compatibility. Native OS pointer/keyboard acceptance is still open; synthetic egui and live GPU tests are the current evidence. Booleans, Knife/Connect/Quadrangulate, UV unwrap/seams/packing, full glTF round trips, named clips, environment lighting parity, and device-loss recovery remain planned. Read [Human quick start](HUMAN_QUICKSTART.md) and [Agent snapshots](AGENT_SNAPSHOTS.md) for complete details.
