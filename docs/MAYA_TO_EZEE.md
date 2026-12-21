# Maya to EZEE

EZEE's Maya profile keeps the useful Maya habits—`W/E/R` transforms, `F8` component mode, `F9/F10/F11` component selection, Alt-based navigation, and named modeling actions—while routing edits through a small transactional core. It is a familiar starting point, not a Maya replacement.

## First five minutes

1. Run `START_EZEE.cmd` from the Windows package, or `cargo run -p ezee-app` from source.
2. Select **Maya** in the first-launch dialog. The selection persists and can be changed from the Keymap selector.
3. Choose **Create primitive** from `F3` or **+ Create** and create a cube.
4. Orbit with Alt+left mouse, pan with Alt+middle mouse, and zoom with the wheel. Press `F` for Frame selected and `Home` for Frame all.
5. Press `F8` for component mode; `F9`, `F10`, and `F11` select vertex, edge, and face modes. Use `Ctrl+E` for Extrude. Inset, Bevel, Loop cut, and the rest are available from F3 or the context menu.
6. Enter exact values in the Operation panel, press **Apply** to commit one undo step, and use **Escape** to cancel. Enter a new `.ezee` path in the Project field and press `Ctrl+S` or **Save**. Apply the Render settings, then choose **Render PNG** to write an image beside the project.

The document coordinate convention is always right-handed, meters, and Z up. Maya-style navigation and key names do not change scene units.

## Maya-to-EZEE shortcut map

| Intent | Maya profile | EZEE behavior |
|---|---|---|
| Select | `Q` / Select action | Viewport select |
| Move / rotate / scale | `W` / `E` / `R` | Gizmo or numeric transform |
| Component mode | `F8` | Toggles object/component mode |
| Vertex / edge / face | `F9` / `F10` / `F11` | Source-cage modes |
| Extrude | `Ctrl+E` | Face-region extrude panel |
| Inset | F3 or context menu | Named operation with numeric preview |
| Bevel / loop cut | `Ctrl+B` / `Ctrl+R` | Shared EZEE defaults in mesh context |
| Frame selected | `F` | Evaluated object or source cage depending on mode |
| Orbit / pan / zoom | `Alt+LMB` / `Alt+MMB` / wheel | Profile navigation |
| Delete | `Delete` | Deletes selected components/objects |
| Undo / redo | `Ctrl+Z` / `Ctrl+Y` | Shared transaction history |

The action palette and viewport context menu always show the active profile's shortcut and a description. Edit individual bindings with **Edit shortcuts**; conflicts are reported before applying and overrides are separate from the shipped preset.

## Modeling translation

Select source components in Vertex, Edge, or Face mode. Box selection supports replace, Shift-add, Ctrl-subtract, and Select through. **Shift+B** starts lasso selection. The selection catalog provides All, None, Invert, Grow, Shrink, Linked, Boundary, Loop, and Ring. Selection sets can be named and persisted for repeatable human or agent work.

Extrude accepts a distance, Individual faces, averaged normals, or an explicit local direction. Inset accepts true distance or percentage for supported convex regions. `Ctrl+R` is the shared Loop cut shortcut; hover placement, multiple cuts, signed object-local offsets, and edge sliding are available. Bevel selection and Bevel all edges expose width, segments, profile, miter, overlap clamp, and profile-curve controls. Open boundary corners and open interior edges are explicit modes with validation.

The modifier stack is ordered and non-destructive. Bevel, Mirror, Array, Solidify, Subdivision, Weighted Normal, XForm, and Simple Deform expose enabled, viewport/render visibility, reorder, apply, and remove. Evaluated geometry and source geometry have distinct inspection paths, which keeps agent edits deterministic.

## Animation, material, and render workflow

The timeline supports frame ranges, FPS, transform tracks, shape-key weight tracks, Linear/Step interpolation, retiming, deletion, and Auto-key. Shape targets are edited in an isolated view and applied atomically. Supported material and modifier properties can be keyed. Named animation clips/actions and advanced graph editing are future work.

Use the Material inspector for scene-linear base color, metallic, roughness, emission, AO, texture references, and material slots. Render settings include camera, point lights, environment color, samples, bounces, and deterministic seed. The CPU ray tracer writes PNG stills and frame ranges with PBR direct lighting, hard shadows, and limited reflections. Environment/IBL and advanced effects remain bounded.

## Maya scripting mindset

The same operation is available through `ezee` CLI, the synchronous/asynchronous Python SDK, JSON-RPC, and MCP. Prefer stable names and source IDs over UI mode assumptions. `scene.summary` returns exact filtered bounds and counts; `scene.snapshot` returns a bounded deterministic wireframe. Writes include project and expected-revision guards, and dry runs validate before changing the scene.

## Current boundary

Maya-style shortcuts do not imply Maya file, node, rig, or MEL compatibility. Native OS pointer/keyboard acceptance remains an open release gate; current native coverage uses synthetic egui input and GPU smoke. Booleans, Knife/Connect/Quadrangulate, UV unwrap/seams/packing, full glTF round trips, named clips, environment/IBL parity, and device-loss recovery remain planned. See [Human quick start](HUMAN_QUICKSTART.md), [Property animation](PROPERTY_ANIMATION.md), and [Rendering](RENDERING.md).
