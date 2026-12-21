# Texture assets and UV0

EZEE samples a base-color PNG/JPEG and multiplies it by the material's
scene-linear base-color factor. The viewport and CPU renderer also support
linear tangent-space normal and grayscale height maps for shading. For slot
color spaces and output transforms, see the [color decision](decisions/0049-color-management-contract.md);
for visibility and shading limits, see [Deterministic CPU rendering](RENDERING.md).

## Human workflow

1. Save the project to a folder and place an image inside that folder, normally
   under `textures/`.
2. Create/assign a material. Expand **Base color texture / UV0** in the inspector.
3. Enable **Use image texture** and enter, for example, `textures/albedo.png`.
4. Choose sRGB for ordinary color images; choose Linear for an image already
   encoded in scene-linear RGB. Embedded image profiles do not override this choice.
5. Use **Apply material + box project UVs**. This commits both edits atomically.
   Use a white base-color factor to see the unmodified image color.
6. **Reload texture assets** explicitly rereads changed or previously missing files.

The inspector shows readiness, dimensions, and the number of source faces with
UV0. Unavailable textures and faces without UV0 use the base-color factor.
Saving to another folder resolves the same relative paths there. Save As does
not copy, bundle, or rewrite image assets; copy the texture folder with the project.

## Agent workflow

`mesh.uv_box_project`, `mesh.uv_set`, `mesh.uv_clear`, and `mesh.uv_transform` are transactional
commands, available in CLI JSON batches, Python, and generated MCP schemas.

```python
obj = app.create_cube()
app.uv_box_project(obj, tiles_per_meter=1.0)
app.create_material({
    "name": "Paint", "base_color": [1, 1, 1, 1],
    "metallic": 0, "roughness": 0.5,
    "base_color_texture": {"path": "textures/albedo.png", "color_space": "srgb"},
})
app.assign_material(obj, "Paint")
app.save(project_path)
print(app.assets())
```

`project.assets`, `Client.assets()`, `ezee assets <project.ezee>`, and the
read-only MCP tool `ezee_assets` read disk dependencies. Each material report
includes path, color space, status, dimensions, source-file BLAKE3 digest, sorted
object users, and `objects_without_complete_uv0` for source meshes.

Statuses include `ready`, `unresolved` (unsaved document), `missing`,
`outside_project`, `unreadable`, `invalid_path`, `unsupported_format`,
`decode_error`, `too_large`, and `budget_exceeded`. A `ready` file may still
have missing-UV users. Image errors preserve project content and history.

Before handing a project to a renderer or another artist, run `ezee validate
<project.ezee>`. It exits 1 if the document is invalid, its schema is unsupported,
or any referenced image cannot be loaded (including images on unassigned
materials). On an image failure, stderr names the first failed reference and
its status. `ezee assets <project.ezee>` still returns the full JSON dependency
report even when images are missing; `ezee inspect` remains available too.
Restoring the file and rerunning validation requires no scene edits. Ordinary
renders retain their documented missing-image fallback; run `validate` first
if complete assets are required.

Paths use `/`, are relative to the saved project directory, and cannot contain
roots, drives, backslashes, empty segments, `.`, `..`, or control characters.
Canonical paths escaping the project through symbolic links are rejected.
Images are limited to 4096 pixels per dimension and 32 MiB compressed bytes;
one load has a 256 MiB decoded RGBA8 budget plus bounded decoder scratch memory.
Scene digests include references and UVs, not external file bytes. Inspect the
asset content digests when reproducibility depends on a texture's contents.

## UV representation and propagation

`scene.object` returns `mesh.uv0`, a map keyed by face ID. It also returns
`mesh.uv0_seams`, a sorted list of canonical interior edge references. Each array contains one
`[u,v]` value per corner in that face's `vertices` order. Missing entries mean
unmapped faces. UV values must be finite and within `[-1000000,1000000]`.
UV0 is bottom-left oriented; sampling repeats and bilinearly filters in linear
light. Base-color texture alpha is always linear. Both the Material viewport
and CPU renderer multiply it by the factor alpha in Alpha mask and Blend
modes; Opaque mode ignores it.

The seam table is rebuilt from per-corner discontinuities after UV edits and
reconstructed on opening older schema-22 files. Boundary edges are implicit
chart boundaries and are not stored. It is read-only metadata for this bounded
UV0 workflow; explicit seam authoring still uses the guarded `mesh.uv_set`
transaction.

```python
app.uv_set(obj, [{"face_id": face_id, "corners": [[0, 0], [1, 0], [1, 1], [0, 1]]}])
app.uv_clear(obj)  # clear this object's UV0
```

## Editable UV transforms

`mesh.uv_transform` edits existing UV0 face corners using
`pivot + R(rotation_degrees) * (scale * (uv - pivot)) + translation`.
Rotation is counterclockwise in the bottom-left UV frame. Scale happens before
rotation; translation happens last. Signed U/V scale mirrors the UVs.

```python
obj.uv_transform(translation=[0.125, -0.25], rotation_degrees=30,
                 scale=[2, 0.5], pivot=[0.5, 0.5])
app.uv_transform(obj, face_ids=[9], scale=[-1, 1], pivot=[0.5, 0.5])
```

Omitted/empty `face_ids` means every currently mapped face. An explicit list
must contain unique, existing, mapped source face IDs. Unmapped faces remain
unmapped; an object with no UV0 rejects with a projection/setup diagnostic.
Mesh geometry, topology, normal data, shape targets, and materials stay intact.

Translation/pivot are finite with absolute components ≤1,000,000. Signed scale
components have magnitude in `[0.000001,10000]`, rotation is finite within
±36,000 degrees, and resulting coordinates must stay within ±1,000,000. An
invalid parameter/target or overflowing result rejects the entire batch.

Native **UV transform** controls offer numeric U/V translation, angle, signed
scale, pivot, all-mapped/selected-face targeting, and a source/candidate 2D
layout preview. Apply commits one undo step; Reset discards the draft. Save
commits pending settings atomically. Pending drafts block live-agent writes.
The preview retains the 0–1 reference tile and fits both source and candidate.
It displays coordinates; it does not add, stitch, pack, or unwrap islands.

Box projection uses the dominant face-normal axis in object-local meters.
`tiles_per_meter=1` means one repeat per meter. Islands overlap; projection is
neither atlas packing nor a guarantee of seamless mapping between orientations.
Transforms leave source UV coordinates unchanged.

| Operation | UV behavior |
|---|---|
| Loop cut | Interpolates inside each original face, preserving independent UVs on either side of a seam. |
| Inset | Interpolates ring and cap values from the original face using the same triangle fan as rendering. |
| Extrude | Copies cap UVs; walls get individual rectangular islands using source UV edge density and absolute extrusion distance. |
| Bevel | Interpolates inset source islands; new bridge/cap faces get box-projected islands at one tile/meter if the source has any UV0. |
| Duplicate / save / apply modifier | Preserves the resulting per-corner arrays. |

Partial UV coverage stays explicit. Generated Bevel faces may be mapped while
an originally unmapped source face remains unmapped. Full interactive corner
editing, seam stitching, unwrapping, atlas packing, extra UV sets, mipmaps,
other PBR image channels, and HDR images remain planned. Per-face material
slots and embedded glTF image imports are supported; see [Interchange](INTERCHANGE.md).

## Evidence

`crates/ezee-core/tests/uv.rs`, `tests/assets.rs`, `tests/materials.rs`, and the
Python/MCP subprocess tests cover the contract. Run
`ezee-app --smoke artifacts/native-smoke-textures.png --smoke-textures` for a
generated checker image, saved texture fixture, and GPU capture.

![Native texture preview](images/textures.png)

![Source and transformed UV0 renders](images/uv-transform-render.png)

![Native staged UV transform and layout preview](images/uv-transform-native.png)
