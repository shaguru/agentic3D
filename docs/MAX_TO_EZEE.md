# 3ds Max to EZEE

EZEE uses a small, explicit scene model while keeping the parts of a Max workflow that matter for fast modeling: object mode, component sub-object modes, a modifier stack, numeric operation panels, undoable transactions, and a timeline. It does not attempt to reproduce all of 3ds Max.

## First five minutes

1. Start the Windows package with `START_EZEE.cmd`, or run `cargo run -p ezee-app` from a checkout.
2. Choose **3ds Max** in the first-launch keymap dialog. The choice is saved; change it later with the top-right **Keymap** selector.
3. Press `F3`, search **Create primitive**, and create a cube. The toolbar **+ Create** button opens the same command.
4. Orbit with **Alt + middle mouse**, pan with middle mouse, and zoom with the wheel. Use **Z** for Frame selected and **Home** for Frame all.
5. Press `Tab` for component mode, then `1` for vertices, `2` for edges, or `4` for faces. Use the Operation panel to enter exact values, **Apply** to commit, and **Escape** to cancel.
6. Enter a new `.ezee` path in the Project field, then use **Ctrl+S** or **Save**. Open the Render settings, apply the settings, and choose **Render PNG** to write an image beside the project.

The scene uses meters, a right-handed coordinate system, and Z up in every profile. Profile selection changes navigation and shortcuts, not scene coordinates.

## Max-to-EZEE shortcut map

| Intent | 3ds Max profile | EZEE behavior |
|---|---|---|
| Select | `Q` | Viewport select action |
| Move / rotate / scale | `W` / `E` / `R` | Numeric and gizmo transforms |
| Component mode | `Tab` | Toggles object/component mode |
| Vertex / edge / face | `1` / `2` / `4` | Source-cage selection modes |
| Frame selected | `Z` | Uses evaluated geometry in object mode |
| Frame all | `Home` | Fits visible objects |
| Orbit / pan / zoom | `Alt+MMB` / `MMB` / wheel | Profile navigation |
| Delete | `Delete` | Deletes selected object/components |
| Undo / redo | `Ctrl+Z` / `Ctrl+Y` | Shared command history |
| Extrude / inset | F3 or toolbar | Named modeling operations |
| Bevel / loop cut | `Ctrl+B` / `Ctrl+R` | Shared EZEE defaults in mesh context |

`F3` and the viewport context menu show the active profile shortcut beside every available action. A shortcut is ignored while a text or numeric field has focus. Use **Edit shortcuts** to override or unbind a key without changing the shipped preset.

## Modeling translation

- **Editable Poly selection:** use Vertex, Edge, or Face mode. Box selection supports replace, Shift-add, Ctrl-subtract, visible-only, and Select through. Lasso selection is available from **Shift+B**.
- **Extrude:** select faces, choose **Extrude…**, enter a distance in meters, and apply. Connected regions use averaged normals; Individual faces and a local direction are available in the operation panel.
- **Inset:** select faces, choose **Inset…**, and enter a true distance or percentage. Unsupported concave, non-planar, or collapsed regions are rejected before commit.
- **Loop / Ring:** `Ctrl+R` in Edge mode starts hover placement when no single edge is selected. Choose **Loop**, **Ring**, or **Slide selected edges** from F3 for explicit source-ID operations.
- **Chamfer:** choose **Bevel selection** for selected vertices/edges or **Bevel all edges** for the object. Width, segments, profile, miter, overlap clamp, and optional profile curve are editable. A modifier keeps the source mesh editable.
- **Weld, bridge, detach, attach, fill, triangulate, and dissolve:** each has an operation panel, validation, undo, save, and agent command. Search the action name in F3 when you do not know the shortcut.

## Modifier and animation habits

Properties exposes a typed, ordered stack with enabled, viewport, and render visibility, reorder, remove, and prefix apply. Current modifiers include Bevel, Mirror, Array, Solidify, Subdivision, Weighted Normal, XForm, and Simple Deform. Supported modifier and material values can be keyed through **Property Animation**.

The timeline stores transform and shape-key keys. Turn on **Auto-key transform edits** to key the current frame; leave it off to edit the base pose. Shape keys are authored in Properties, edited in an isolated source-cage view, and can be keyed by weight. Named animation clips/actions are planned.

## Save, render, and automate

EZEE saves a versioned `.ezee` document, keeps autosave/recovery copies, and reports missing texture assets without destroying scene data. The CPU ray tracer renders deterministic PNGs with PBR base color, metallic, roughness, emission, AO, point lights, hard shadows, limited reflections, and frame ranges. Use the Render panel for a human workflow; use `ezee render`, the Python SDK, or MCP for headless runs.

An agent can use the same source-ID operations without entering UI modes. `scene.summary` and `scene.snapshot` provide compact bounds, counts, and deterministic wireframes for review. Writes carry project and revision guards.

## Current boundary

The Max profile is a compatibility aid rather than full Max parity. Native OS mouse/keyboard acceptance is still an open release gate; current native evidence uses synthetic egui events and GPU smoke. Booleans, Knife/Connect/Quadrangulate, UV unwrap/packing, full glTF round trips, named clips, environment/IBL parity, and device-loss recovery remain in the roadmap. See [Human quick start](HUMAN_QUICKSTART.md), [Modeling workflows](MODELING_WORKFLOWS.md), and [Rendering](RENDERING.md) for the detailed contracts.
