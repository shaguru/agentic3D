# Model interchange

The native `.ezee` format preserves the editable scene. The supported glTF 2.0
subset imports JSON `.gltf` files and binary `.glb` version 2 containers.
Export writes self-contained JSON `.gltf` files or binary `.glb` version 2
containers through the same API.

Choose **Export...** in the native toolbar for either format. The panel prepares
the committed scene in the background, shows export warnings and counts, and
requires a separate replacement action for an existing destination. Pending
edits, source changes, cancellation and document dialogs discard the prepared
output. See [native export](NATIVE_EXPORT.md).

The native toolbar's **Import...** panel appends `.obj`, `.gltf`, or `.glb` models to
the current document in one undo step. Enter a local model path, then choose
**Import into scene**. Imported objects become active and are framed in Object
mode. Existing objects remain present. Pending transform/material/modifier/
render/animation edits and document dialogs must be resolved before import.
The panel retains warnings or an error; a failed import leaves the scene
unchanged. Use **Open** for `.ezee` projects and save an imported model as
`.ezee` to preserve further edits.

## OBJ convenience import

```powershell
.\ezee.exe import-obj examples/obj/cube.obj imported.ezee
.\ezee-app.exe --project imported.ezee
```

Python uses `app.import_obj(path)`. MCP uses `ezee_import_obj`. JSON-RPC uses
`project.import_obj` with `path`, `project_id`, and `expected_revision`, plus
optional explicit source-coordinate `options` described below.
The result contains the updated project/revision/digest and an import report
with object IDs, mesh/material counts, warnings, and an additive `conversion`
summary. As with glTF, the CLI
creates a fresh project and refuses to overwrite an existing output; the other
paths append to the current document. Journals contain resolved geometry and
materials through the existing `scene.import_data` command. Replaying them
does not require the original OBJ/MTL files. OBJ import adds no command names
or native schema changes; it reuses the current native schema and
`scene.import_data`.

Supported OBJ data:

- UTF-8 text, comments, `v` positions, optional homogeneous W, `vt` UVs, and
  normalized `vn` corner normals.
- Positive one-based and negative relative indices in `f` corners using `v`,
  `v/vt`, `v//vn`, or `v/vt/vn`. Referenced attributes must already be defined.
- Planar convex polygon loops, including editable quads. Position indices
  remain shared within an object while per-corner UVs/normals preserve seams.
- Contiguous `o`/`g` boundaries and material changes become separate objects.
  Active materials persist across object/group declarations. Boundaries between
  the resulting objects are not welded; multi-group membership is stored as a
  label, and objects currently have one material each.
- Local relative `mtllib` files and `usemtl` names. MTL `Kd` becomes linear
  base color; `Ns` is approximated as roughness using `sqrt(2 / (Ns + 2))`,
  clamped to 0.05–1. Metallic remains zero. `d`/`Tr` alpha is stored with a
  warning because the current renderer is opaque. Other shading properties and
  image maps produce warnings and are not imported. Missing definitions use a
  named gray material and a warning. Duplicate MTL definitions are rejected;
  collisions with existing scene materials receive a numbered suffix.

OBJ does not declare units or up-axis. The unchanged default interprets source
coordinates as meters in EZEE's Z-up world; explicit options can now bake a
positive uniform unit scale and proper source-up rotation. It does not import
camera/light data, animation, modifiers, or textures, and it preserves the
existing document's render/animation settings. Smoothing groups, points,
lines, and parameter-space vertices are ignored with warnings; explicit `vn`
normals are supported. Other unsupported record types are rejected. Concave,
non-planar, degenerate, inconsistently wound, and non-manifold geometry is
rejected by the current mesh kernel. Faces with incomplete UV or normal
corners are rejected. OBJ vertex colors, free-form surfaces, line continuation,
filenames containing spaces in `mtllib`, automatic triangulation, and inferred
axis/unit conversion are not supported in this slice.

### Explicit OBJ units and source up-axis

Choose the source file's units and up-axis explicitly; the importer does not
guess from its dimensions, filename, or application of origin. Native **Import
model** exposes **Meters per source unit** and **Source up axis X / Y / Z** when
the path ends in `.obj`. For example, centimeters use `0.01`, millimeters use
`0.001`, inches use `0.0254`, and meters use `1`. The OBJ controls are disabled
for glTF and never rescale it: ordinary glTF already defines meters and Y up,
with the documented legacy EZEE coordinate-marker compatibility path.

```powershell
.\ezee.exe import-obj model.obj imported.ezee --meters-per-unit 0.01 --up-axis y
```

```python
result = app.import_obj("model.obj", meters_per_unit=0.01, up_axis="y")
print(result["report"]["conversion"])
```

Sync/async Python accepts `meters_per_unit` and `up_axis` as keyword arguments.
MCP `ezee_import_obj` and JSON-RPC nest the same values in `options`; for
example, MCP arguments are
`{"path":"model.obj","options":{"meters_per_unit":0.01,"up_axis":"y"}}`.
The complete JSON-RPC request also carries the document guards:

```json
{
  "method": "project.import_obj",
  "params": {
    "path": "model.obj",
    "project_id": "<current-project-uuid>",
    "expected_revision": 3,
    "options": {"meters_per_unit": 0.01, "up_axis": "y"}
  }
}
```

Rust exposes `ObjImportOptions { meters_per_unit, up_axis: ObjUpAxis::Y }`,
`Scene::import_obj_with_options(path, &options)`, and
`Scene::from_obj_with_options(path, &options)`. Legacy methods delegate to
`ObjImportOptions::default()` (`1`, `z`) without rewriting any existing position
or normalized corner-normal bits. Default geometry, UVs, material data, warnings,
IDs, and resolved journal commands retain their prior behavior. Omitted options
or fields use those defaults; unknown fields and axis strings reject.

`meters_per_unit` must be finite and in `[0.00000001, 100000000]`; negative and
zero scales reject before file access or document mutation. Each converted
position uses f64 multiplication before f32 storage. Conversion overflow,
underflow of a nonzero component to zero, newly coincident distinct referenced
positions, and failure of the final editable mesh checks reject the complete
import atomically. Existing coincident positions are preserved without welding.
Even valid scale values can make geometry too small or large for the current
kernel; the tool reports that failure instead of clamping or repairing it.

The exact source-to-EZEE rotations are:

| Source up | Before positive uniform unit scale | Rotation rows (`basis`) |
|---|---|---|
| Z | `[x, y, z]` | `[[1,0,0],[0,1,0],[0,0,1]]` |
| Y | `[x, -z, y]` | `[[1,0,0],[0,0,-1],[0,1,0]]` |
| X | `[-z, y, x]` | `[[0,0,-1],[0,1,0],[1,0,0]]` |

All three bases have determinant `+1`; faces keep their original winding and
corner order. Authored normalized normals receive only the exact rotation;
uniform positive scale does not alter their direction. UVs, material values,
and seams remain untouched. Conversion is baked into imported geometry, leaving
each imported object's transform at identity.

Every successful OBJ report includes `conversion` with the effective
`meters_per_unit`, `up_axis`, exact row-major rotation `basis`, `applied`, and
`bounds_before`/`bounds_after` (`min`/`max`). These bounds include only positions
referenced by imported faces; source bounds follow homogeneous-W division and
output bounds describe the baked Z-up meter coordinates. The native panel
keeps the summary visible after import and clears it on a failed attempt.
Defaults report an identity conversion with `applied: false`. The scene's
render camera, animation settings, and current frame remain unchanged.

The journal embeds the converted geometry and materials, so undo/redo,
Save/reopen, and replay do not reread or reconvert the original OBJ/MTL files.
There is no new scene command or native schema field. These options cover OBJ
import; configurable unit/axis export, other formats, and broader interchange
conversion remain open roadmap work.

Limits: 128 MiB OBJ, 4 million lines, 2 million each of positions/UVs/normals,
2 million faces, 1024 corners per polygon, 4096 mesh parts, 32 distinct local
MTL files (8 MiB each), and 4096 defined materials. Material paths must remain
inside the OBJ directory. Warnings are deduplicated and capped at 100 plus an
omission notice. Import runs synchronously; long-job progress/cancellation is
still on the roadmap. The original `examples/obj/cube.obj` and `.mtl` fixture
is redistributable under the repository's MIT license.

Native capture for this path:

```powershell
target/debug/ezee-app.exe --smoke artifacts/native-obj-import.png --smoke-import examples/obj/cube.obj
```

## glTF import

```powershell
.\ezee.exe import-gltf model.gltf imported.ezee
.\ezee.exe import-gltf model.glb imported-from-glb.ezee
.\ezee-app.exe --project imported.ezee
```

The CLI creates a fresh project and refuses to replace an existing output.
Python imports into its current document:

```python
from ezee import Client

with Client(binary="ezee.exe") as app:
    result = app.import_gltf("model.gltf")
    print(result["report"]["warnings"])
    app.save("imported.ezee")
```

MCP exposes `ezee_import_gltf`. JSON-RPC exposes `project.import_gltf` with
`path`, `project_id`, and `expected_revision`. Python and MCP supply their
current project and revision automatically. Import is one undoable scene
transaction. Its journal embeds resolved data so replay does not require the
original glTF, buffer, or image files. The lower-level `scene.import_data` command
also supports command batches and dry runs.

The importer supports:

- Embedded base64 buffers and local relative external buffers.
- GLB version 2 containers, including their binary buffer and PNG/JPEG image
  buffer views. They use the same scene, material, animation, and coordinate
  conversion rules as JSON `.gltf` files.
- Indexed and unindexed triangle lists, triangle strips, and triangle fans.
- Positions, optional vertex normals, and optional `TEXCOORD_0` UVs.
- Scalar metallic/roughness PBR material factors.
- Emissive factors and `KHR_materials_emissive_strength` for HDR emission.
- Base-color PNG/JPEG images from embedded base64 data URIs, buffer views, or
  safe local relative paths. `TEXCOORD_0`, repeat wrapping, and bilinear sampling
  are supported; linear mipmap filter choices use bilinear sampling without
  a mipmap pyramid.
- Active-scene mesh nodes and hierarchy transforms, flattened into objects.
  Each mesh primitive becomes a separate object.
- One perspective render camera and point lights from `KHR_lights_punctual`.
- Basic translation, rotation, and scale tracks with LINEAR or STEP samplers.
- Editable additive `POSITION` morph targets, mesh/node default weights, named
  targets and LINEAR/STEP weight animation alongside transform tracks. Signed
  weights and values above one retain their additive meaning, including
  overlapping targets. See [morph import](GLTF_MORPH_IMPORT.md) for precision,
  resource and supported-attribute limits.

Ordinary glTF uses Y-up coordinates and is converted to EZEE's Z-up world.
Current EZEE exports include a coordinate marker; older EZEE exports without
that marker follow a legacy Z-up compatibility path. Animation times become
frames at 24 FPS unless EZEE frame-rate metadata supplies another value.
Flattened animation and quaternion-to-Euler conversion are a limited interchange
representation, not a guarantee of identical motion between keys.

Images are decoded, flipped vertically to preserve the glTF UV-origin convention,
and stored as deterministic sRGB PNG payloads inside native schema 15. Texture
references use `ezee-managed://<blake3>.png` content keys and equal images are
deduplicated. The reserved URI form cannot collide with older external paths;
`ezee-managed/foo.png` remains an ordinary project-relative file path. Managed
images work before the first save, survive Save As into another folder, and are
included in undo, dry runs, command journals, native saves, and project packs.
Removing or replacing the last referencing material removes the payload from
the current document; undo restores it. Schemas 1–14 migrate without reading
or copying external assets. Legacy files remain unchanged until explicitly saved.

Inspect the returned warnings. Unsupported image formats, missing/unsafe paths,
bad image data, other UV sets, texture transforms, clamp/mirrored wrapping, or
nearest filtering retain the material factors and report the missing image
behavior. Unsupported light types and optional extensions may also be ignored
with a warning. Unknown required extensions reject the entire import; required
extensions must also appear in `extensionsUsed`. Import does not modify source
images or write image sidecars.
Skins, NORMAL/TANGENT morph targets, sparse accessors, cubic animation, overlapping clips for
the same node property, sheared transforms, and unsupported geometry are
rejected. Import validates topology and may reject assets outside the current
mesh kernel's supported subset. Buffer paths must remain inside the input
folder. Limits include 128 MiB JSON, 256 MiB total declared buffers, 4096 nodes,
and 4096 image entries. Imported images are limited to 4096 pixels per dimension,
32 MiB per compressed source, 32 MiB total deduplicated managed PNGs, and 256 MiB
total decoded managed pixels. Exceeding the aggregate budget rejects the import
atomically. Invalid managed keys, digest mismatches, or missing payloads reject
raw native/import commands. A failed import leaves the document unchanged.

### GLB container framing and binary buffers

Use the same `Scene::import_gltf`, `Scene::from_gltf`, CLI `import-gltf`, Python
`import_gltf`, MCP `ezee_import_gltf`, or JSON-RPC `project.import_gltf` entry
point for either extension. File extensions are case insensitive. The native
Import panel also accepts `.glb`. No command, native schema, or report fields
are added. The resolved scene and embedded images enter one existing
`scene.import_data` transaction; undo/redo, Save/reopen, and journal replay do
not reread the source container.

GLB files must have the `glTF` magic, version 2, and a declared length exactly
matching the file. Every chunk has a complete little-endian header and a
four-byte-aligned length within the container. Exactly one JSON chunk must
come first; an optional single BIN chunk must come second. Later unknown chunk
types are ignored according to the GLB specification, while their lengths and
alignment are still validated. Duplicate JSON/BIN chunks, misplaced BIN chunks,
truncated data, invalid UTF-8/JSON, NUL JSON padding, and trailing unframed bytes
reject the complete import. JSON space padding and ordinary JSON whitespace
are accepted.

When BIN is present, `buffers[0]` must omit `uri`; its positive `byteLength`
describes the actual binary data. The chunk may exceed that value by zero to
three padding bytes, all zero. Padding is removed before accessor or image
reads, so it cannot satisfy an out-of-bounds view. Other buffers require the
existing supported data URI or safe local relative URI. Without BIN, every
buffer needs a URI, which permits JSON-only GLB containers with external or
embedded data. A BIN chunk cannot silently replace a declared URI.

The container is bounded to 384 MiB plus 28 framing bytes; the JSON chunk keeps
the 128 MiB limit and all declared buffers share the 256 MiB limit. Unknown
chunks count against the container limit. GLB reuses the existing image budgets,
URI confinement, unsupported-image warning policy, active-scene traversal,
topology checks, and supported-feature limits above. Additional glTF features
remain separate roadmap work.

## glTF export

```powershell
.\ezee.exe export-gltf model.ezee model.gltf
.\ezee.exe export-gltf model.ezee model.glb
```

Python uses `app.export_gltf(path)`; MCP uses `ezee_export_gltf`. Rust uses
`Scene::export_gltf(path)`. The extension chooses JSON `.gltf` or binary `.glb`,
case insensitively; the same `GltfExportReport` describes either output.
Export writes a self-contained file with an embedded binary buffer, evaluated
render geometry, node transforms, scalar PBR factors, optional UV0/normals,
camera, point lights, and supported transform and morph-weight animation. Existing project-
relative PNG/JPEG and managed base-color images are embedded as deterministic PNGs:
data URIs in `.gltf`, binary buffer views in `.glb`. Images are deduplicated by
texture path and color space, and linked through glTF
`images`/`textures` and `pbrMetallicRoughness.baseColorTexture`. Missing,
out-of-project, oversized, or unsupported images produce an explicit warning
and retain scalar material factors. The native asset limits apply: PNG/JPEG
only, at most 4096 pixels per dimension, 32 MiB per encoded source file, and
256 MiB decoded across the loaded textures. Linear source RGB is converted to
sRGB before PNG encoding; alpha is retained and the current material remains
opaque. Image rows are flipped for glTF's UV origin so authored UV0 values
stay unchanged. The sampler uses repeat and bilinear filtering. Faces without
UV0 receive a factor-only fallback material and a warning; textured faces in
the same object keep their image and UV0 attributes.

### HDR emission

Both containers use the standard `KHR_materials_emissive_strength` extension
when a material's scene-linear emission exceeds 1 in any RGB channel. The
exporter divides the RGB radiance by its largest channel to produce a valid
`emissiveFactor` in `[0,1]` and writes that peak as `emissiveStrength`. It lists
the extension once in `extensionsUsed`, alongside `KHR_lights_punctual` when
applicable. It does not mark the extension required, so readers without support
can show the bounded factor as their fallback. Supported readers retain the
HDR radiance. Materials at or below 1 keep the previous factor representation
and exact JSON serialization; ordinary `.gltf` exports remain byte compatible.

Import accepts three numeric, finite emissive factors in `[0,1]`. The extension
must be declared in `extensionsUsed`, must be an object, and accepts a finite
nonnegative numeric `emissiveStrength` (default `1`). Standard `extras` and
`extensions` properties are allowed; unknown properties in the strength block
reject rather than hiding an apparent spelling error. Zero strength is valid.
The native material supports emission colors in `[0,1]` and strength up to
`100000`. Larger glTF strengths can still fit when their factors are small:
import normalizes the resulting radiance into that native representation.
Any resulting RGB channel above `100000`, invalid factor, malformed strength,
or unsupported required extension rejects atomically without changing scene,
history, or managed assets. Interchange preserves RGB radiance within float32
precision; it need not retain the authored factor/strength split.

Earlier EZEE exporters multiplied emission into `emissiveFactor` directly.
HDR values above `1` from that older path are invalid core glTF and remain
rejected, including files labeled with an EZEE generator. Re-export the original
native `.ezee` project with the current exporter to obtain valid HDR interchange.
The native project preserves the authored material and editable scene.

GLB exports contain one JSON chunk, padded with spaces, and one BIN chunk when
there is binary data, padded with zero bytes. Geometry, animation accessors,
and PNGs live directly in BIN; `buffers[0]` has no URI and its `byteLength`
excludes padding. A camera/light-only export omits BIN, `buffers`, and empty
optional arrays. Its importer still requires mesh nodes, so this empty-scene
case is an export artifact rather than a native scene round trip.

GLB export enforces a 128 MiB JSON limit during serialization, a 256 MiB binary
buffer limit, checked unsigned 32-bit chunk/container lengths, and the same
384 MiB plus framing bound as import. It validates the document and framing
before creating the destination. Both formats write a same-directory temporary
file, sync it, and atomically replace the final output only after success.
Errors preserve an existing destination and do not change the scene, selection,
animation, assets, history, or journal. Legacy `.gltf` bytes retain their existing
pretty JSON, embedded data URIs, and final newline.

Each resolved material slot is emitted as
a separate glTF primitive, so per-face assignments survive export; a face
without a slot uses the object's legacy material fallback. Import reads each
primitive's material into its object fallback and creates a single face slot
for that primitive. Modifiers are baked into the exported geometry. Save `.ezee`
alongside the glTF to retain the editable stack and original texture references.

`mesh.uv_transform` changes authored UV0 coordinates rather than adding a
material texture-transform extension. glTF therefore receives the resulting
corner coordinates through the normal UV/material split path. Translation,
cardinal rotation, mirroring, and integer repeat-density cases are checked
against independently remapped texture pixels and glTF round-trip renders.

Schema 20 modifier and material property tracks are sampled at the current
frame for export. The supported glTF animation subset cannot preserve these
tracks, so the export report identifies the omitted property animation. An object with
animated modifier properties uses current-frame geometry rather than claiming
its deformation track is preserved as morph animation. Keep the `.ezee` file
for editable animation and use native frame-range renders for its full motion.
See [Property animation](PROPERTY_ANIMATION.md).

Schema 21 Simple Deform (Bend/Twist/Taper) bakes its sampled render geometry.
An enabled render-visible Simple Deform cannot preserve shape keys as linear
glTF morph targets; export reports this nonlinear fallback explicitly. Muted
or render-hidden deformers do not block otherwise supported morph export.
Native projects retain the editable stack and angle/factor animation.
See [Simple Deform](SIMPLE_DEFORM.md).

Compatible legacy shape keys export as named glTF morph targets with `POSITION`
and `NORMAL` displacement accessors. Imported additive targets export `POSITION`
displacements so their supported subset remains reimportable; basis normals
remain unchanged, and the export report warns about possible shading differences.
Every material/UV primitive carries the same
ordered targets, including corners duplicated at seams. Mesh default weights
preserve authored additive defaults when animation is exported; static exports
sample the current frame. Legacy defaults retain their existing behavior.
Weight animation uses a single `weights`
channel per object, sampled at the union of that object's shape-key frames;
output accessors are `SCALAR` values ordered by frame, then target. Transform
and weight channels share one object action when both exist. Animation times
use the project's saved frame rate.

The supported shape export limits are explicit:

| Authored data | Export behavior |
| --- | --- |
| No render-visible modifier, Array, plain Mirror, Subdivision, Weighted Normal | Evaluate the basis and each full target through the render stack; export morph targets when topology and UV layout agree. |
| Render-visible Bevel, Solidify, or Mirror with merge/clipping/bisect | Bake the native shape at the current frame and report why morph geometry cannot be preserved. |
| Legacy override targets listing the same source vertex, including unchanged positions | Bake at the current frame with a warning. Native override precedence differs from glTF's additive deltas. |
| Additive targets listing the same source vertex | Preserve their additive POSITION deltas and supported weights; overlap alone does not cause baking. |
| All changing weight segments use Linear, or all use Step | Preserve `LINEAR` or `STEP` interpolation and clamped endpoints. Constant segments and final-key interpolation do not restrict the mode. |
| Changing weight segments mix Linear and Step, within or across targets | Retain the morph targets and current default weights, omit the weight animation, and report the limitation. Transform animation still exports. |
| Invalid target basis/full-target evaluation or changed evaluated topology/UV layout | Bake the current native shape with a specific warning. |

Modifiers hidden from the render target do not prevent morph export. When target
normals change, the report notes that glTF interpolates normal deltas: intermediate
shading can differ from native normals recomputed on the deformed mesh. The
exporter does not change the document, shape targets, keyframes, or undo history.
Editable POSITION morph import supports the additive subset described in
[Morph import](GLTF_MORPH_IMPORT.md). Legacy POSITION/NORMAL morph exports,
unsupported interpolation and native modifier stacks still prevent a general
lossless glTF round trip.

Run the SDK example to create a two-target Linear morph with a transform track,
two PBR materials, and UV0:

```powershell
$env:PYTHONPATH = "python"
python examples/gltf_morph_model.py --binary target/debug/ezee.exe
```

It writes `artifacts/gltf-morph-model.ezee` and a self-contained
`artifacts/gltf-morph-model.gltf`. Open the native project and scrub frames 0–48,
or play the glTF's single action in a viewer with morph animation support. The
saved frame is 18; its two default weights are 0.75 and 0.25.
