# Human quick start

Start with the [four-tool cube exercise](MODELING_BASICS.md) to try bevel, extrude, inset and loop cut with your preferred preset.

Use **Properties → Modifiers → Add Modifier…** to browse by purpose or search
familiar names such as Chamfer, Shell, TurboSmooth, Bend, and XForm. Tab and
Shift+Tab move focus; Enter or Space chooses; Escape closes the picker.
Boolean opens its operand controls before adding a modifier. See
[modifier discovery](MODIFIER_WORKFLOW.md).

For a local Bend, Twist or Taper, add Simple Deform, enable **Limit deformation**,
and set Lower, Upper and Falloff in local meters. **Update settings** or Save
commits a valid draft; **Reset settings** cancels it. The portable bounded demo
contains animated examples; see [Simple Deform](SIMPLE_DEFORM.md).

Choose **Export...** beside **Import...** to write `.gltf` or `.glb` from the
committed scene. Review counts and warnings after preparation; an existing file
requires a separate **Replace existing file** click. See [native export](NATIVE_EXPORT.md).

For absolute Move snapping, enable **Grid snap** and set its world step in
**Snap settings**. Vertex targets take priority while **Vertex snap** is enabled.
Rotated Local handles keep their constraints and snap the best-aligned world
coordinate(s); see [grid snapping](GRID_SNAPPING.md). Numeric entries stay exact.

Imported glTF/GLB POSITION morph targets remain editable in **SHAPE KEYS**.
Choose a target and **Edit target…**, or scrub its weight animation in the
timeline. Imported additive targets support signed weights and values above
one. See [morph import](GLTF_MORPH_IMPORT.md) for the supported subset.

Press **Shift+R** after applying a modeling tool to repeat its last values on
the current compatible selection. F3 also lists Repeat last operation. The
recipe lasts for this editor session; apply a tool again after opening a file.
Freeze/Reset exposes Translation, Rotation and Scale checkboxes. Import accepts
OBJ, glTF and GLB; OBJ coordinate options apply only to OBJ files. See
[Repeat Last](REPEAT_LAST_OPERATION.md), [transforms](TRANSFORM_FREEZE_RESET.md)
and [interchange](INTERCHANGE.md) for supported behavior.

The current source also exports `.glb` and scene-linear `.exr`. Portable builds
include `START_GLB_EXR_EXPORT_DEMO.cmd` for a saved blue bevel/HDR gold scene and
`START_VERTEX_SNAPPING_DEMO.cmd` for constrained Move snapping. Use **Vertex snap**
beside **Snap** to acquire visible source vertices. In the snapping sample,
drag the selected blue cube's X shaft toward the orange cube's near corner
at **(3, 0, 0)** (object 2, source vertex 1). The package's dated
verification record identifies which source features its binaries passed.

Run `cargo run -p ezee-app` from the checkout. The first scene contains a cube.
Choose **Start with quick guide** in the welcome dialog, **Help** in the toolbar,
or **Getting started and shortcuts…** in the Keymap menu for the core workflow
and active shortcuts.
The guide includes your shortcut overrides. Portable builds also include
`START_GETTING_STARTED.cmd`; source builds accept `cargo run -p ezee-app -- --guide`.
Use [3ds Max to EZEE](MAX_TO_EZEE.md), [Blender to EZEE](BLENDER_TO_EZEE.md),
or [Maya to EZEE](MAYA_TO_EZEE.md) as a compact transition reference.

The UI provides a focused modeling and animation slice. The timeline can scrub
the current frame, step one frame at a time, and insert transform keys for the
active object. Shape-key targets can be authored in Properties and through the
Python/agent command surface.

Move also offers labelled XY/XZ/YZ squares between the axis shafts. Drag a
square to move in its plane; increment snapping applies to both channels.
Escape restores the draft from before the gesture. End-on planes are hidden;
orbit to make them usable. These work with objects, component selections,
shape targets, and Auto-key. See [Planar Move handles](TRANSFORM_PLANAR_HANDLES.md).

Knife cuts on convex planar source faces can cross each other. Each crossing
creates one shared vertex, and Apply commits all staged cuts in one undo step.
Use right-click to finish one path before starting another on the same face.
See [Knife](MODELING_KNIFE.md) for endpoint controls and current restrictions.

To try deformation editing, open `samples/shapes.ezee` in a portable build
using **START_SHAPE_DEMO.cmd**, or start with a cube. In Object mode, find
**SHAPE KEYS** in Properties, name a target, and click **Add shape**. Select
the target and choose **Edit target…**. Select vertices, edges, or faces and
use Move/Rotate/Scale or numeric component offsets, then **Apply**. The
viewport shows the isolated target at full strength; the basis and other
targets remain unchanged. **Save** also commits pending offsets atomically.
**Reset** discards numeric offsets; Escape exits isolation and discards pending
offsets. Applied changes remain undoable. **Finish target editing** returns
to the animated modifier result. Set **Weight to key**, choose Linear/Step,
and click **Key weight at frame …**. Scrub the timeline to see the deformation.
Live-agent writes pause during isolated target editing.

## Create geometry

Click **+ Create** in the toolbar, or find **Create primitive** with F3.
Choose Cube, Plane, Cylinder, or UV sphere, then set dimensions in meters and
segment counts. A blank name generates one automatically. **Create** makes
one selected object at the origin and returns to Object mode. Move it afterward.
Each creation is one undo step. The name field takes keyboard focus when the
form opens. **Cancel**, Escape, or closing the form creates nothing; Escape
first closes an open primitive-type dropdown. Cancelling or completing creation
returns focus to an opening control that remains available. Choosing Create in
command search releases the closed palette's transient focus. **Reset values**
restores defaults for the chosen primitive. The plane lies in XY, and cylinders
stand along Z. UV0 is included on the three new primitives. See
[MODELING_PRIMITIVES.md](MODELING_PRIMITIVES.md) for the numeric bounds and
Python equivalents.

## Navigate

On the first launch, choose a profile in the welcome dialog. EZEE remembers the
choice and keeps shortcut overrides separate for each profile. You can change it
later from the top-right selector. The shipped profiles are 3ds Max, Blender,
Maya, and EZEE fallback defaults. Initial bindings are inspired by the source
applications; these are not complete compatibility presets yet.
The coordinate system stays right-handed, meters, Z up for every profile.

| Profile | Orbit | Pan | Zoom | Move / Rotate / Scale | Component modes |
|---|---|---|---|---|---|
| 3ds Max | Alt + MMB | MMB | Wheel | W / E / R | 1 vertex / 2 edge / 4 face |
| Blender | MMB | Shift + MMB | Wheel | G / R / S | Tab, 1 vertex / 2 edge / 3 face |
| Maya | Alt + LMB | Alt + MMB | Wheel | W / E / R | F9 vertex / F10 edge / F11 face |
| EZEE | MMB | Shift + MMB | Wheel | W / E / R | Tab, 1 vertex / 2 edge / 3 face |

Use **Frame selected** in the left panel (`Z` in Max, `F` in Blender/Maya).
**Frame all** or `Home` frames every visible object regardless of selection.
Press `5` or use the **Orthographic view** / **Perspective view** button to switch
projection. These two shared bindings are EZEE conveniences; the projection
button names the view it switches to, and the viewport label shows the current
view. The offline [action search](ACTION_SEARCH.html) lists default shortcuts for every preset, the selection context and each action’s API name. F3 opens the command palette. Type part of an action name or description
to filter it, then click an entry to run it. Each entry shows the shortcut for
the active Max, Blender, Maya, or EZEE profile; context-sensitive bindings include a
`[mesh]` label. Tooltips explain what an action does. Escape closes the palette,
and opening it again clears the previous search. Keyboard commands are ignored
while a text/numeric field has focus. Click an object in the outliner or
viewport.

Right-click in the viewport to open the same action catalog as F3. It includes
the active profile's shortcuts and tooltips, and selecting an item uses the
same command path as the toolbar, keyboard, and action palette.

The bottom status bar keeps the current operation message visible alongside
selection mode, active tool, transform orientation, snapping state, units, frame,
and Auto-key state. Component orientation follows the selected Local/World
setting; Object mode uses World. Enable **Snap** in the toolbar and open
**Snap settings** to set Move distance, Rotate angle, and Scale percentage.
Defaults are 0.1 m, 5°, and 10%. Handles snap the change from each drag's start;
typed numeric fields remain exact. These settings are saved on this device.
The separate **Vertex snap** checkbox enables source-vertex acquisition for
Move shafts and XY/XZ/YZ squares. **Snap settings** controls its radius, from
2–64 logical pixels with a default of 12. The moving anchor is the captured
gizmo pivot. A yellow target ring and witness square/link show the acquired
vertex and the destination allowed by the axis/plane constraint. Targets come
from committed source cages at their animated object poses; moving objects
or selected component vertices are excluded. Source opaque surfaces govern
visibility, with no x-ray targets. Acquisition has all-or-none per-gesture
budgets and reports a reason before falling back to free/increment movement.
Typed values remain exact. **Edge snap** acquires source-edge interiors and
**Surface snap** acquires source-face interiors. Each has its own radius.
Move priority is vertex, edge, surface, world grid, then increments/free movement.
See [increment snapping](TRANSFORM_SNAPPING.md), [vertex snapping](VERTEX_SNAPPING.md),
[edge snapping](EDGE_SNAPPING.md), [surface snapping](SURFACE_SNAPPING.md) and
[saved preferences](SNAP_PREFERENCES.md).
The active Max, Blender, Maya, or EZEE preset is also shown there after changing
the Keymap selector.

EZEE keeps timed recovery copies outside the project folder. Open **Autosave…**
beside the Keymap controls to enable or disable them and choose an interval from
5 seconds to 1 hour. A recovery copy is written only for committed content;
pending modeling previews and numeric drafts remain in the normal Save/Cancel
flow. After an unclean exit, EZEE offers the newest verified recovery copy and
never overwrites the original project. A successful Save or clean close removes
the matching recovery copy.

Choose **Edit shortcuts** beside the Keymap selector to change individual
bindings for the active profile. Enter a key name such as `G`, `Tab`, `F8`, or
`Num1`; names are case-insensitive. Leave a field blank to unbind it. Duplicate
bindings are listed before Apply, and the conflict row offers a one-click
**Unbind** action. **Reset preset** removes that profile's overrides. Overrides
are stored separately from the shipped presets in `keymap-overrides.json`, so
preset updates do not overwrite them. The editor also supports **Import draft**
and **Export draft** using the versioned JSON format described in
`docs/KEYMAPS.md`. Import changes only the visible draft until you press Apply;
an invalid file leaves the draft unchanged.

Modeling buttons with an ellipsis open the non-modal **Operation** panel. It
keeps the viewport usable while you edit Extrude distance, Inset amount, Loop
Cut position, or Bevel width/segments/profile. Choose **Bevel all edges** for
the object-level all-edge command; use **Bevel selection** for the current
vertex or edge selection. **Preview in viewport** starts enabled and shows a
validated candidate while the committed document remains unchanged. Source
picking and gizmos pause during preview; camera navigation remains available.
**Apply** commits one undoable command and closes the panel. **Reset values**
changes only the pending parameters; **Cancel / Close** or Escape discards the
candidate. Keyboard, F3, context-menu, and Properties entries use the same path.
Extrude defaults to a connected region along averaged vertex normals. Enable
**Individual faces** for separate face-normal extrusions, or select
**Local direction** and enter a nonzero X/Y/Z vector; distance controls travel.
Inset defaults to individual faces by distance. Turn **Individual faces** off
for a coplanar convex region, or enable **Percentage** for uniform shrink
toward its centroid: 25% retains 75% of the original dimensions. Region inset
retains the selected cap tessellation; holes, concave boundaries, and noncoplanar
regions report an error before committing. See
[MODELING_EXTRUDE_INSET.md](MODELING_EXTRUDE_INSET.md).

In Edge mode, Ctrl+R with no single edge selected starts loop hover placement.
Hover a visible source edge, click to choose, slide along the edge, then click
again or press Enter to apply. Escape/right-click cancels. With one edge
already selected, Ctrl+R keeps the numeric panel; **Place in viewport** starts
hover placement. The panel also offers signed object-local **Distance offset**.
After insertion, **Slide selected edges** moves existing complete quad loops.
Advanced falloff remains planned.

In Edge mode, select two complete open boundary loops and choose **Bridge edge
loops…**. Adjust spans, twist, and middle-ring taper while the candidate is
previewed, then Apply. Unequal loop counts are supported; invalid or incomplete
selections leave the source unchanged. **Select all boundary edges** helps on
an open mesh. In Vertex mode, **Weld by distance…** exposes the deterministic
lowest-ID merge command with the same preview, undo, and save behavior.

To cap a hole, select its complete boundary in Edge mode and choose **Fill
holes…** (`Ctrl+Shift+F`). A convex loop makes an ngon; concave or collinear
loops become triangles. The panel can triangulate convex caps too and choose
an existing material slot. Non-planar, incomplete, intersecting, nested, or
coplanar-overlapping boundaries report an error before commit. In Face mode,
**Triangulate faces…** (`Ctrl+T`) preserves UV seams, material slots, and corner
normals. Preview, Apply, Save, Cancel, and undo behave like the other modeling
tools. These shortcuts are shared EZEE conveniences across all four profiles.
See [Topology editing](MODELING_TOPOLOGY.md) and **START_TOPOLOGY_DEMO.cmd**.

To restore triangles to quads, select at least two source triangles in Face
mode and choose **Quadrangulate triangles…**, or search Quadrangulate with F3.
The **Tris to Quads** operation previews deterministic pairing into convex
planar quads. Apply or Save commits one undo step; Cancel discards the preview.
UV/normal seams and material-slot boundaries remain protected. Unmatched
triangles stay selected. Try **START_QUADRANGULATE_DEMO.cmd**; see
[Quadrangulate](MODELING_QUADRANGULATE.md) for pairing and validation rules.

The viewport controls also provide **Top**, **Bottom**, **Front**, **Back**,
**Left**, **Right**, **Camera**, and **User** views. Axis views use orthographic
projection. Camera view follows the saved render camera; User returns to the
orbit view you had before choosing a named view. These controls do not change
the scene or create undo entries.

Frame selected uses the displayed animation frame and evaluated geometry in
Object mode, or the editable source cage in component modes. With no selection,
it frames all visible geometry. Shift-clicking empty space preserves selection;
a plain empty-space click clears it. Picking and vertex markers follow pending
transform previews. See [Viewport interaction](VIEWPORT_INTERACTION.md).

## Component selection

In Object mode, choose **Select** or **Box select** and drag a rectangle to
choose an object. The object whose evaluated screen-space bounds contain the
rectangle center is selected; if bounds overlap, the nearest object wins. A
replace drag over empty space clears the active object. The current scene
object mode keeps a persisted multi-object selection set and one active object;
component editing still targets the active object.

In Vertex, Edge, or Face mode, choose **Select** or **Box select**. Drag a
rectangle to replace the selection; hold **Shift** to add and **Ctrl** to
subtract. Box selection is visible-only by default. Turn on **Select through**
when the rectangle should include components behind the front surface. Vertex
selection requires the point inside the rectangle; an edge requires both ends;
and a face requires every corner. Escape, focus loss, camera/viewport changes,
or switching tools cancels an active drag without an undo entry.

Choose **Lasso select** (`Shift+B`) to draw a freehand selection polygon.
Release closes it. The same replace/add/subtract, Select through, cancellation,
and undo rules apply. Edges and face boundaries must fit inside the polygon.

The selection controls and F3/context menu provide **All**, **None**, **Invert**,
**Grow**, **Shrink**, and **Linked**. Edge mode also provides **Boundary**,
**Loop**, and **Ring**. These operations work on stable source IDs and can be
repeated exactly by agents through `selection.modify_components`; see
[Component selection](MODELING_SELECTION.md) for seed rules and topology
limits. Multi-object object-mode selection, circle, paint, and shortest-path
selection remain planned.

## Transform

Choose Move, Rotate, or Scale. Drag one of the colored axis handles in the
viewport. Releasing commits one undo step; Escape cancels a preview. The first
rotation handle adjusts the corresponding XYZ Euler channel, rather than
implementing a full trackball/pivot system.

Alternatively edit Position, Rotation, or Scale in Properties. Numeric edits
preview in the viewport. Apply transform commits them as one undo step; Reset
discards the preview. Scale must be positive. In Vertex, Edge, or Face mode,
the controls become **Component Transform**: choose Local or World axes,
edit Move/Rotation/Scale, optionally enable a custom pivot, then Apply components.
The default pivot is the center of the unique selected source vertices. The edit
preserves topology and UVs, updates shape-key targets, and is one undo step.
Object-mode Auto-key applies only to object transforms; component transforms edit
the source cage and its deformation targets. Increment snapping is available
from Snap settings; negative scale and object pivot editing remain planned.
See [Freeze/Reset transforms](TRANSFORM_FREEZE_RESET.md) for the implemented bake tools.

You can grab the shaft or tip of an axis; the center stays free for selection.
Releasing outside the viewport still commits the gesture. Focus loss, Escape,
or changing the selected object/tool cancels it. Escape or focus loss restores
the numeric transform preview that existed when the drag began; selection or
document changes discard stale previews. A drag that returns to its starting
value creates no command or undo step. Nearly end-on axes are hidden because
they cannot provide a stable drag direction. Numeric controls remain available
for those axes.

The timeline's **Auto-key transform edits** checkbox is session-local and off by
default. With it off, Apply transform and gizmo drags edit the object's base
transform. With it on, they edit or create one transform key at the current
frame; an existing key keeps its Linear or Step interpolation. The preview,
evaluated viewport, Frame Selected, and undo entry all use that current-frame
pose. Reset, Escape, focus loss, and stale-gesture cancellation preserve the
same policy without writing a key.

## Freeze and reset transforms

In Object mode, choose **Freeze transforms** from F3, Properties, or the
viewport context menu. Preview, then Apply. The object TRS becomes identity
and an editable final XForm preserves its evaluated placement after the
existing stack. Its source cage and shape animation stay intact; the pivot
returns to the world origin. Component modes still edit the pre-stack cage.

Objects with transform keys require **Bake transform animation at current
frame**, which preserves the sampled pose and clears only object transform
keys. **Reset transforms** clears object TRS without an XForm, so placement
can change; keyed objects require **Clear transform animation**. Undo restores
either operation. See [Freeze, reset, and XForm](TRANSFORM_FREEZE_RESET.md).

## Bend, twist, and taper

In Object mode, add **Simple Deform** from Properties. Set its mode and local
axis, Origin, and reference Length, then Angle or Factor. **Update settings**
commits the draft; **Reset settings** discards it. Save includes pending settings
atomically. Existing stack controls handle order, visibility, apply, and remove.

Add enough source segments before the deformer to describe a curve. It moves
existing vertices and rejects singular/inverted or invalid polygons. Open
`START_SIMPLE_DEFORM_DEMO.cmd` in portable builds and scrub frames 0–24.
**Property Animation** exposes angle/factor keys; clear a track to restore the
base value. See [Simple Deform](SIMPLE_DEFORM.md).

## UV layout

Open **UV Layout** in Properties for an object with UV0 (planes, cylinders,
and spheres have generated UVs; cubes can use **Apply material + box project
UVs** under the material texture controls). Edit U/V Translation, Rotation,
signed U/V Scale, and Pivot. The layout shows gray source outlines and a teal
candidate against the 0–1 reference tile. It fits both maps automatically.

Apply commits one undo step; Reset discards the draft; Save includes it
atomically. In Face mode, select mapped source faces and enable **Selected
faces only** before editing to target a subset. The selected set stays fixed
for that draft. Invalid/unmapped selections reject without affecting other
faces. Negative scale mirrors UVs; zero scale rejects. This changes source
UV0, so modifiers evaluate the resulting mapping using their established
attribute rules.

The same panel offers **Grid pack**, **Planar unwrap**, **Mark seams**,
**Clear seams**, and **Unwrap islands**. Select source edges in Edge mode for
seam edits; select mapped faces or a canvas island for a scoped unwrap. Island
unwrap projects connected charts deterministically; it does not flatten
arbitrary curved surfaces or pack charts into 0–1. Arbitrary corner editing,
persisted seam tables, and additional UV sets remain planned. See
[UV layout](TEXTURES_UV_FULL.md) and [Textures and UV0](TEXTURES_UV.md).

## Extrude and inset

Use **Mesh diagnostics…** in Properties, F3, or the viewport context menu to
inspect the source cage or current evaluated Viewport/Render geometry. The
report explains boundary, non-planar, degenerate, and non-manifold findings.
Source findings can select their affected components after drafts are resolved.
Inspection itself does not edit the document. See [Mesh diagnostics](MESH_DIAGNOSTICS.md).

Switch to Face mode, then click a face. Shift-click adds/removes faces; the
Properties face list can also select an explicit face ID. Choose **Extrude...**
or **Inset...**, enter a distance in meters in the Operation panel, and press
**Apply**. In Blender mode E opens Extrude and I opens Inset; Maya mode Ctrl+E
opens Extrude. Tool buttons remain available in every preset.

Extrude replaces source caps and returns a new cap selection. Adjacent selected
faces share the region boundary. Inset offsets convex face boundaries by a true
distance. Unsupported/collapsed/non-planar results are rejected without changing
the document. General concave ngons and unrestricted non-manifold editing remain
future kernel work.

## Detach and attach

To split a model into objects, use Face mode, select the source faces, and
choose **Detach faces** from Properties or F3. Give the new object a name and
enable **Copy selection** to retain the original faces. To assemble several
objects, select a target in Object mode and choose **Attach objects**, then
check the sources in the panel. Both offer Preview, Apply/Cancel, and undo.
**Bake evaluated** explicitly freezes all inputs at the current frame when
source animation or deformation must be included. See
[Detach and attach](MODELING_OBJECT_COMBINE.md) and
`START_OBJECT_COMBINE_DEMO.cmd` in the portable build.

## Bevel and modifiers

Select the object and choose **Add Modifier… → Bevel** in Properties. Expand its
entry, adjust Width in meters, Segments (1–16), and Profile (0.05–0.95), then
choose **Update settings**. Profile 0.5 is circular; one segment is a flat
chamfer. Rounded all-edge bevel requires convex, non-coplanar edges on closed
manifold geometry. A width that collapses a narrow face rejects the edit
and reports the error in the status bar when **Clamp overlap** is off.
Enable clamping to reduce one uniform width until the local candidate fits.
**Miter** offers Auto, Patch, and Sharp. Auto/Patch keep the existing
corner cap; Sharp keeps the bevel-plane intersection when valid. Concave/saddle
miters and nonconvex profiles remain planned.

Enable **Custom profile curve** to replace the scalar cross-section with
normalized samples. Drag an interior graph dot or edit its **Face 1**/**Face 2**
setback factors in the point rows. **Add point** adds a segment, **Remove**
removes an interior point, and the two endpoints remain fixed. **Rounded**
replaces the curve with a quarter-round seed; **Chamfer** gives a flat
two-point profile. Segment count follows the number of points. Curves must be
monotone and convex; an invalid bend shows an error while the draft stays
editable. Apply/Save commits only a valid result; Reset/Cancel discards the
draft. Vertex chamfer does not use custom curves. The Windows package includes
`START_BEVEL_PROFILE_DEMO.cmd` with editable round and asymmetric modifiers.

For open sheets, choose **Boundary corners** in Vertex mode to trim convex
planar outline corners. Segments and custom curves round the border within the
surface. Choose **Open interior edges** in Edge mode to bevel a selected
two-face edge while leaving existing borders open. A one-face border edge
rejects. The modifier inspector exposes the same modes with explicit masks.
`START_BEVEL_BOUNDARY_DEMO.cmd` opens a source comparison; see
[Open-surface bevel](MODELING_BEVEL_BOUNDARY.md).

**Enabled** mutes both evaluation targets. **Viewport** and **Render** toggle
their respective targets; apply changes with **Update settings**. Move up/down
changes stack order. **Apply through** bakes the prefix through that entry using
viewport settings and removes the entire prefix, including entries skipped by
those settings. **Remove** deletes one entry and revalidates the remaining stack.
All committed operations support undo/redo.

Object mode displays the evaluated mesh. Vertex, Face, and Edge modes show the
editable source cage; selections use source IDs. In Vertex mode, select one or
more corners, set Width, and press **Chamfer selected vertices** or `Ctrl+B`. In
Edge mode, select an edge run and use **Bevel selected edges** or `Ctrl+B`.
Convex connected edges and complete three-edge corners are supported on closed
meshes. Edge bevel supports rounded segments and profile; vertex bevel remains one segment and midpoint profile. Success selects the new
chamfer faces and switches to Face mode. If the cut reaches other geometry,
reduce the width.

**Bevel all edges** explicitly replaces all source edges. Max/Blender/Maya
bevel bindings are EZEE conveniences. Use **Add Bevel from selection** to keep
selected edges or vertices non-destructive. The modifier inspector shows mask
counts and offers **Use selected edges**, **Use selected vertices**, and **Clear mask**.
Vertex masks use one segment and profile 0.5; clearing the mask affects all edges.
**Update settings** or Save commits mask and numeric drafts; **Reset settings**
discards them. Switch to Object mode to see the evaluated result. A later stack
entry can use source IDs only when those components survive the earlier modifiers;
an invalid mask rejects the edit and preserves the scene. Vertex masks retain
Auto miter and strict width. Edge/all-edge operation previews expose the same
miter/clamp controls and show the effective width when using options. Preview,
Apply, Cancel, Save and undo follow the shared operation-panel behavior.
Interactive drag-to-width editing remains planned.

Render visibility controls evaluated mesh output for the headless CPU renderer.
Use `ezee render`, `ezee render-range`, Python `app.render`/
`app.render_range`, or MCP `ezee_render`/`ezee_render_range` for PNG or linear
EXR output. A still's extension chooses the format; a frame range uses
`--format exr` in the CLI or `format="exr"` in Python.
The Render panel exposes camera, light, sampling, environment, output, and seed
controls. The toolbar **Render PNG** button writes next to the project path and
opens a resizable **Render preview** window showing that exact PNG's dimensions
and pixel digest. Use **Show last render** in the Render panel to reopen it after
closing the window. **Render EXR** writes RGB float32 scene-linear radiance beside
the project. It preserves values above 1, includes sRGB/Rec.709 chromaticities
with D65 white, and has no alpha channel. The preview displays its tone-mapped
PNG view; load the `.exr` into a compositor as linear data. Both buttons use a
background worker with progress and Cancel. An edited/replaced scene or a
cancelled task cannot publish a late result over the destination.
The viewport's first point light and environment are driven
by these same saved settings. See
[Deterministic CPU rendering](RENDERING.md) and [Bevel contract](MODELING_BEVEL.md).

For the portable export exercise, open `START_GLB_EXR_EXPORT_DEMO.cmd`, save a
working `.ezee` copy, and compare **Render PNG** with **Render EXR**. The blue
object is animated and the gold emitter exceeds display range. From the
extracted folder, use new output names:

```powershell
.\ezee.exe export-gltf .\samples\glb-exr-export.ezee .\my-export.glb
.\ezee.exe render .\samples\glb-exr-export.ezee .\my-linear.exr --frame 6
.\ezee.exe render-range .\samples\glb-exr-export.ezee .\my-linear-frames --start 0 --end 12 --step 12 --format exr
```

GLB uses the same export API as `.gltf`, with binary geometry/animation and
embedded PNG buffer views. Supported compatible morph targets export to both
formats; morph import remains unsupported. The bundled sample also includes
the source journal, display PNG, linear EXR and two small EXR frames.
See [interchange](INTERCHANGE.md) for the supported scene subset.

For a smooth non-destructive surface, stay in Object mode and choose **Add
Subdivision modifier**. The inspector exposes separate **Viewport levels** and
**Render levels**, each from 0 through 4. The editable cage remains visible in
component modes while Object mode displays the evaluated Catmull-Clark result.
Open boundaries keep their smooth boundary rule; generated non-planar quads
are triangulated for final rendering. Use **Apply through** when you want to
bake the evaluated surface into the source mesh.

## Select and delete components

Choose Vertex, Edge, or Face mode and click a visible component. Shift-click
adds/removes it from the selection. The Properties lists also let you choose
an exact component ID. Vertex markers and picking exclude occluded geometry.

Press **Delete** or **Delete selected components** to remove the selected
components. Vertex/edge deletion also removes incident faces. Each deletion
cleans up unused vertices and the removed faces' UV records. Object mode deletes
the entire object. **Delete object** in Properties always names that whole-object
action explicitly.

Deletion keeps an empty object when its final faces are removed. It is one undo
step. A deletion that would leave non-manifold geometry, break a live modifier,
or invalidate shape keys is rejected with the scene preserved. See
[Component deletion](MODELING_DELETE.md).

To remove components while keeping their surrounding planar surface, select
edges or vertices and choose **Dissolve selected components…** in Properties
or find **Dissolve** with F3. Inspect the operation preview, Apply or Cancel,
then try Undo/Redo and Save/reopen. Interior edges merge compatible face regions;
vertex dissolve simplifies planar fans and boundary points. Seams, material
conflicts, nonplanarity, and ambiguous regions give a reason for rejection.
See [Dissolve](MODELING_DISSOLVE.md) for the exact contract.

## Loop cut

Switch to Edge mode (Max/Blender `2`, Maya `F10`) and click one visible edge.
Use `Tab` first in Blender mode. Shift-click adds or removes edges. Choose
**Insert loop…** to open the Operation panel. With **Cuts** at 1, adjust the
normalized **Position**. With **Cuts** at 2–64, use **Slide** to offset the
evenly spaced group. Inspect the preview, then Apply; Cancel / Close or Escape
discards it. `Ctrl+R` opens the same panel in all presets; Max and Maya use
this as an EZEE convenience rather than a claim of exact shortcut compatibility.

Position starts at the seed edge's lower vertex ID and continues consistently
across the quad strip. The tool follows opposite edges, stops at a boundary or
closes a ring, and selects the new connecting edges. It rejects a non-quad path
without changing the document. Select one new seed edge before the next cut.
Enable **Distance offset** to enter signed object-local meters instead of
normalized Position/Slide. Every crossed edge uses the same distance; a cut
reaching any boundary rejects the whole preview. Hover placement uses the same
parameters. See [Loop cut contract](MODELING_LOOP_CUT.md).

After applying, keep the new loops selected and choose **Slide selected edges**
in Properties or F3. Adjust **Factor** from -0.99 to 0.99 and inspect the
preview, then Apply or Cancel. Neighboring complete loops can move together;
partial interior chains and non-quad rails report an error. Reset returns the
factor to zero. Apply, Save, undo/redo and reopen preserve source component IDs,
UV coordinates and named selections. See [Edge slide](MODELING_EDGE_SLIDE.md).

## Materials, projects, and automation

Follow [From an editable model to a rendered frame](MODEL_TO_RENDER.md) for a guided material, modifier and animation exercise. If a tool or saved scene behaves differently than expected, see [Troubleshooting](TROUBLESHOOTING.md).

Expand **UV Layout** in Properties to inspect UV0 and choose Islands or Corners.
Island translation/rotation, independent corner edits, Grid pack, Unwrap
islands, and Pack islands use staged previews. **Pack islands** preserves each
connected chart as a unit; select complete islands or turn off **Selected faces
only** to pack every mapped chart. A partial island rejects. Padding reserves
space on each grid-cell side. Apply commits one undo step, Reset discards the
draft, and Save includes it atomically. Try **START_UV_ISLAND_PACK_DEMO.cmd**;
see [UV layout](TEXTURES_UV_FULL.md) for the exact scope and seam rules.

**Conformal unwrap** flattens curved mapped charts that form an open disk after
their existing UV seams. Select whole charts; closed surfaces need seams first.
Preview, Apply or Reset, then use Pack islands separately to fit the tile.
Try **START_CONFORMAL_UV_DEMO.cmd** and compare the saved checker and UV layout.

In **KEYFRAME EDITOR**, drag empty track space to box visible keys; Shift adds
and Ctrl toggles. Drag a selected marker to preview retiming all selected keys.
Release stages a draft; **Apply retime** or Save commits it in one undo step,
and **Cancel retime** or Escape discards it. Hidden selected tracks move too.
The exact-key chooser and numeric offset remain available. Try
**START_TIMELINE_DRAG_DEMO.cmd**; see [Keyframes](ANIMATION_KEYFRAMES.md).

**Render PNG** runs in the background. Watch row progress at the top of
Properties and use
**Cancel render** to stop; the previous PNG and last successful preview remain.
Editing the document discards the old render. Try
**START_BACKGROUND_RENDER_DEMO.cmd** after saving a working copy.

Under **Viewport display**, choose **Face orientation** to inspect winding:
blue means front and red means back. Orbit to see the opposite sides. This
diagnostic stays opaque even with transparent materials or X-ray enabled and
retains selection/cage feedback. It changes session display only, so the
project stays clean. **START_FACE_ORIENTATION_DEMO.cmd** provides two opposing
sheets. Return to Solid or Material preview for normal modeling.

Expand **Normal diagnostics** to enable cyan **Face normals** and magenta
**Corner / vertex normals**. Set their length in world units. By default
surfaces occlude the rays; **Show normals through surfaces** reveals hidden
vectors independently of viewport X-ray. Component editing uses the source
cage; Object mode uses evaluated geometry and split corner normals. Settings
are session-only. A visible status reports the deterministic 50,000-vector
display limit when reached. Try **START_NORMAL_DIAGNOSTICS_DEMO.cmd**, enable
the diagnostics after opening, and compare its PNG. See
[Rendering](RENDERING.md) for transform, cache, and budget behavior.

Use the toolbar's **Import...** button to append an OBJ or glTF (`.gltf`)
model to the current scene. Enter its local path and choose **Import into
scene**. The import is one undo step, frames the active imported object, and
keeps any warnings visible. Resolve pending edits and document dialogs first.
For OBJ, set **Meters per source unit** and **Source up axis** explicitly
when the file uses different coordinates: centimeters use `0.01`, for example.
The conversion report shows the resulting bounds. Defaults are meters/Z-up;
glTF uses its standardized coordinates and ignores the OBJ controls.
Save the result as `.ezee`; **Open** loads native projects. Try
`examples/obj/cube.obj` for a closed, editable quad cube with UVs and a teal
MTL material. See [Interchange](INTERCHANGE.md) for supported subsets.

Choose **New material**, assign an existing material from the list, or use
**Make copy** for an independent version. The PBR inspector lets
you choose a display sRGB color (stored as linear RGB), adjust metallic,
roughness, emission strength, and ambient occlusion, and apply the edit to all
objects using that material. A material remains shared until you explicitly
make a copy. Unassign removes one object user; Delete and
unassign removes the material and all its users atomically. The viewport uses
direct-light GGX shading with the implemented emission/AO terms. Expand
**Base color texture / UV0** to use a project-relative PNG/JPEG and box-project
UV0. **Reload texture assets** rereads changed files. Material slots support
per-face assignments. AlphaMask, Opaque, and Blend modes use supported texture
alpha and point-light shadows; Blend has bounded straight-through transmission.
Refraction remains planned. The Render panel edits
camera, point lights, output size, samples, bounces, environment, and seed.
After **Apply render settings**, the viewport uses every saved point light
(up to 32). Removing a light or setting its intensity to zero updates the next
preview. Supported GPUs also show hard point-light shadows; devices without
fragment storage buffers show a fallback label and unshadowed direct light.
Environment lighting and reflected paths still differ from the CPU render. The
`examples/lighting_model.py` script builds a three-light comparison scene; the
Windows package includes it as `samples/lighting.ezee` and
`START_LIGHTING_DEMO.cmd`.
Render requests also accept a single animation frame or an inclusive frame range.
See [Textures and UV0](TEXTURES_UV.md) and [Deterministic CPU rendering](RENDERING.md).

Enter a .ezee path in the Project field and press Save. Saving an existing path
keeps its previous version as .bak. Open loads a validated native file. If the
document is dirty, Open and window close show Save, Discard, and Cancel; a failed
save leaves the document open. Transform, modifier, and material drafts are
included in the save transaction. Undo history is session-only and not written
to disk. **Autosave…** configures timed recovery copies, offered after an
unclean exit. The selected keymap persists
in the local EZEE 3D settings file.

On Windows, settings are saved to `%LOCALAPPDATA%/EZEE3D/settings.json` with a
`.bak` backup. `--settings <path>` overrides that location. Invalid or unsupported
settings are reported without rewriting the file; choose a profile to save a new
valid version. Smoke captures skip normal settings unless explicitly overridden.
Transform and modeling previews remain uncommitted until Apply or Save. Escape
cancels them; switching selection or issuing another scene command discards the
current numeric preview. The modeling Operation panel starts with **Preview in
viewport** enabled. Source picking and gizmos pause while its candidate is
visible; camera navigation and framing remain available. Apply closes the panel
in one undo step. Cancel / Close discards it. Invalid values show an error and
the committed mesh. Turning Preview off excludes parameter values from Save.

## Animation

Set a frame with the timeline field or the previous/next buttons. The timeline
also exposes editable playback start, end, and FPS fields; **Apply range**
persists them in the project. Select an object and press **Key transform** to
insert or replace a key at the current frame. Transform tracks use object-local
translation, XYZ Euler rotation, and scale values. Each transform or shape-key
key can use linear or stepped interpolation. The evaluated viewport,
`scene.evaluate`, and `project.render` all use the current frame; a render can
also receive an explicit `frame` without changing the document. Use
`ezee render-range` to write an inclusive numbered PNG sequence.

The timeline's **Auto-key transform edits** checkbox is session-local and off by
default. Off edits the object's base transform. On makes numeric Apply and
gizmo drags edit or create one transform key at the current frame; existing
keys keep their Linear or Step interpolation. The viewport preview, framing,
undo entry, and save transaction follow that pose. Reset, Escape, focus loss,
and stale-gesture cancellation do not write a key.

Agents can create a named shape key, edit its object-local vertex positions, and
key its weight. Shape keys evaluate on the source mesh before modifiers. The
current kernel supports finite convex source faces and renderable deformation
output. The compact **KEYFRAME EDITOR** below the timeline filters by active/all
object and Transform/Shape weights. Click a marker or use **Select exact key…**
to edit a key's frame, Linear/Step interpolation, transform values, or shape
weight. **Apply key** and **Delete key** each create one undo step; **Reset key**
discards the draft. Retime refuses an occupied destination, and Save includes a
pending key edit atomically. Keys outside the playback range remain in the exact
key list; expand the range to scrub them. Bezier interpolation, constraints, and
animation clips remain planned.

To copy a committed key, select it and choose **Duplicate key...**. Enter an
empty **Destination frame**, then **Preview duplicate** to sample its candidate
pose. **Apply duplicate** or Save adds the copy while preserving the
original value and interpolation. **Cancel duplicate** discards it. Occupied
frames, the source frame, invalid values, and changed source keys reject.
The same workflow handles transform, shape-weight, and property tracks. See
[Keyframe editing](ANIMATION_KEYFRAMES.md).

For several keys, Shift-click markers to add and Ctrl-click to toggle, or use
**Key selection mode** with the exact-key list. Selections survive object and
property filter changes. **Retime selected keys...** stages one signed
**Frame offset** across all selected tracks. Preview samples a disposable scene;
Apply or Save moves the selection as one undo step while preserving each value
and interpolation. Occupied unselected destinations reject the whole move;
selected keys can move into frames vacated by the same transaction. Cancel
retime discards the candidate. Try **START_MULTI_KEY_RETIME_DEMO.cmd**.

Open **Property Animation** in Properties to key supported modifier or shared
material values. Choose a target, edit its sampled current-frame value and
Linear/Step mode, then key the frame. Whole-number and boolean properties
require Step. Its timeline keys can be edited, retimed, or deleted through the
same compact keyframe editor; draft Save/Reset and Undo/Redo also apply. Clear
a track to expose the base value again. Shared-material animation affects all
objects and face slots using that material. The transform Auto-key checkbox
continues to control object transforms; property keys are explicit.
Run **START_PROPERTY_ANIMATION_DEMO.cmd** and scrub frames 0, 12, and 24.
See [Property animation](PROPERTY_ANIMATION.md) for the field list and lifecycle
rules, including the guard against applying animated modifier prefixes.

Undo/Redo buttons work for committed scene edits. For Python and MCP usage,
see [Agent API](AGENT_API.md). By default automation owns a separate headless
document. To let an agent work in this exact open document, start the editor
with an explicit local bridge:

```powershell
target/debug/ezee-app.exe --agent-bridge artifacts/ezee-agent.json
```

Then use `Client(bridge="G:/DEV/EZEE_3D/artifacts/ezee-agent.json")` or launch
`python -m ezee.mcp --bridge G:/DEV/EZEE_3D/artifacts/ezee-agent.json`. The
agent sees the same project, revision, selection, and undo history. The native
toolbar shows connected-agent count. Pending drafts and Save/Discard/Cancel
dialogs pause agent writes until you resolve them; reads and dry runs remain
available. Save the document before asking an agent to open another project.
The bridge is opt-in, loopback-only, token-authenticated, and removed on clean
exit. See [Agent API](AGENT_API.md#connect-to-the-live-native-editor) for
recovery rules and the GPU integration test.
