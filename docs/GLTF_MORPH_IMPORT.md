# Editable glTF / GLB POSITION morph import

EZEE imports standard glTF 2.0 POSITION morph targets as editable shape keys.
The JSON `.gltf` and binary `.glb` paths use the same validated importer. Targets
may affect the same vertices: their displacements add with their independent
weights, including finite negative weights and weights greater than one.

For each vertex the imported result is:

```text
basis_position + sum(weight[target] * POSITION_delta[target])
```

Imported targets appear in the native shape editor and through `scene.object`.
`animation.set_shape_key`, `set_shape_key_vertices`, `transform_shape_key`, and
the existing weight-key commands edit them. Evaluation, rendering and modifiers
use the same shape result. Shape deformation happens before the modifier stack;
the object transform and its animation remain separate.

## Defaults and animation

- `mesh.weights` supplies one default per target; absent defaults are zero.
- `node.weights`, when present, overrides all mesh defaults for that instance.
- `mesh.extras.targetNames` supplies names. Without it, names are `Target 1`,
  `Target 2`, and so on. An explicit names array must match the target count.
- A node's weights animation overrides its defaults whenever that track exists.
  Native keys retain every target's values at every input time. Values clamp to
  the first/last key outside the animation interval.
- STEP and LINEAR weights use the glTF outgoing-segment convention. LINEAR
  interpolation uses double precision internally before returning float32.
- Seconds convert to frames using `extras.ezee_frame_rate`, or 24 fps. The
  imported playback end includes shape-weight keys as well as transform keys.
- Weight tracks are independent from translation/rotation/scale tracks. A STEP
  morph animation and LINEAR translation can coexist on one node. Existing TRS
  restrictions still apply: mixed STEP/LINEAR TRS channels on one object reject;
  quaternion-to-Euler and parent-flattening limitations retain explicit warnings.
- Multiple primitives of a mesh must have identical target counts. Each
  primitive becomes an editable native object with the corresponding targets,
  defaults, weights and object motion. Multiple node instances retain their own
  defaults and tracks.

## Shape data and compatibility

Two optional fields extend the existing shape-key object:

```json
{
  "blend_mode": "additive",
  "default_weight": 0.25
}
```

`blend_mode` defaults to `legacy_override`; `default_weight` defaults to zero.
Both fields are omitted when they have their legacy defaults. Existing shape
serialization, command payloads, document digests, command journals and the
legacy float32 evaluation path retain their previous behavior. Project schema
22 remains unchanged for this optional capability. Older executables reject
the new fields through strict unknown-field validation; they cannot interpret
an additive project as a legacy project silently.

The importer stores the same object-local **absolute float32 target positions**
used by native target editing. Missing entries use the basis. It does not keep
a second hidden delta array that could become stale after edits. The resolved
`scene.import_data` command contains `ImportedObject.shape_keys`; empty shape
arrays are omitted. Journals therefore replay without the source file or buffer.

All-legacy shape lists preserve ordered replacement of each authored vertex and
weights in `[0,1]`. In an explicitly mixed list, a legacy target replaces its
authored vertices from the basis; an additive target adds its basis-relative
displacement to the preceding result. Order is significant in a mixed list.
Imported lists contain additive targets only. Additive weights accept any finite
float32 value. Geometry accumulation uses float64 and rejects a final position
that cannot be represented as finite float32 or produces invalid renderable
geometry. There is no clamping or normalization of the weights.

Rust consumers can call `ShapeKey::weight_at(frame)` and
`ShapeKeyBlendMode::valid_weight(weight)` to share this policy.

## Precision limits

Native target cages store absolute float32 values. A glTF delta can be too small
relative to its basis coordinate to survive that representation. For example,
adding `1e-8` to a basis coordinate of `1` rounds back to `1`; later multiplying
that lost displacement by `1e8` would produce the wrong shape.

Such a nonzero delta that rounds completely to zero rejects before mutation.
For other deltas, the importer compares the reconstructed weighted position
against the source displacement at the default and minimum/maximum authored
weight endpoints. It allows normal float32 rounding with a tolerance of eight
float32 epsilons times the larger absolute basis/expected position (with a
`1e-30` floor). Significant amplified error rejects with an explicit precision
diagnostic. Ordinary `0.1` offsets around unit-scale coordinates are accepted.
Rescale or rebase an affected asset before importing it.

These are target/default/endpoint checks. They do not prove a continuous error
envelope across every interpolated frame, especially where multiple targets
cancel. Evaluating a frame still checks the resulting geometry. General raw
delta storage with editing and topology propagation remains future work.

## Supported subset and rejection

Supported target accessors are finite, unnormalized FLOAT VEC3 POSITION values,
with exactly the same vertex count as the primitive's basis POSITION. Zero
deltas may be represented sparsely in the native shape cage. Existing accessor
stride, offset, buffer bounds and file budgets apply to the morph data too.

The import rejects these features explicitly, without baking or dropping them:

- NORMAL, TANGENT, unknown target attributes, or targets without POSITION.
- CUBICSPLINE weights or transform interpolation; sparse accessors.
- Empty or inconsistent target arrays, mismatched default/animation counts,
  malformed names, duplicate channels targeting the same node property, invalid
  indices, nonfinite values and unrepresentable target positions.
- Skinned meshes and the existing unsupported glTF scene features.

Budgets are at most 64 targets per mesh, 10,000 input keys per channel, 4,000,000
target vertex entries and 1,000,000 weight-key entries across imported objects.
The last two counts include repeated node instances and split primitives, even
when source accessors are shared. Existing 4,096-node, accessor, JSON and buffer
limits also remain in force. A separate cumulative node-track count checks
declared scalar entries before decoding a shared weight accessor again, so a
small source buffer cannot fan out into unbounded intermediate track storage.
These bounds apply before expansion into editable native data.

Import resolution and the final `scene.import_data` command are atomic. An error
leaves the current document, selection, history, journal and ID allocation state
unchanged. Saving and reopening an imported project requires no glTF source.

## Export and round trip

Additive-only target lists bypass the legacy overlapping-target bake fallback.
The exporter retains compatible POSITION targets, defaults and STEP/LINEAR
weights, including overlaps. Additive export writes POSITION-only morph targets
so they can be imported again without silently losing unsupported morph-normal
data. It retains the ordinary base normals; changing/intermediate shading may
differ because the POSITION-only format does not add normal displacements.

Existing modifier export restrictions remain: non-affine or topology-dependent
stacks can require current-frame geometry baking with an explicit warning.
Mixed or legacy overlapping lists retain their previous warning/fallback policy.
Mixed weight interpolation across shape targets also retains the existing
animation omission warning. The native `.ezee` project is the lossless format.

## Verification

`crates/ezee-core/tests/gltf_morph_import.rs` constructs independent binary
fixtures and checks JSON/GLB additive overlap, signed weights, defaults, STEP and
LINEAR tracks sharing TRS, save/reopen, source-independent replay, Undo/Redo,
atomic rejection with retained Redo, precision rejection, ordinary roundoff,
legacy serialization, mixed blending, shared-accessor expansion budgets,
primitive/instance independence, missing zero defaults and additive
export/reimport with authored-default preservation.

`python/tests/test_gltf_morph_import.py` exercises the real CLI, Python sync and
async clients and MCP structured output. `examples/gltf_morph_import_demo.py`
creates an inspectable scene and reproducible journal.
