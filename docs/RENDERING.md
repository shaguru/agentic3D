# Deterministic CPU rendering

EZEE's first final-render path is a deliberately small CPU tracer. It renders
evaluated triangles, object transforms, scalar PBR materials with bounded
alpha/transmission/normal/height behavior, base-color PNG/JPEG textures, point
lights, an environment color, and limited glossy reflection. It shares the
scene, modifier render visibility, UV0, material
validation, and external asset loader with the viewport. It does not yet claim
feature parity with the GPU preview.

The initial color-management boundary is recorded in
[decision 0049](decisions/0049-color-management-contract.md): authored values
remain scene-linear, PNG uses the existing display transform, and EXR preserves
scene-linear float32 RGB.

## Human and CLI use

The CLI renders a saved project with its persisted settings:

```powershell
target/debug/ezee.exe render artifacts/scene.ezee artifacts/scene.png
```

### Scene-linear OpenEXR

Choose **Render EXR** in the native editor, or use an `.exr` destination through
the CLI, Python, JSON-RPC, or an agent render job:

```powershell
target/debug/ezee.exe render artifacts/scene.ezee artifacts/beauty.exr
target/debug/ezee.exe render-range artifacts/scene.ezee artifacts/exr-frames --start 1 --end 24 --format exr
```

```python
with Client(binary="ezee.exe", project="scene.ezee") as app:
    image = app.render("beauty.exr", overwrite=True)
    frames = app.render_range("exr-frames", start=1, end=24, format="exr")
    assert image["format"] == "exr"
    assert image["color_space"] == "scene_linear_srgb"
```

EXR stores the tracer's averaged scene-linear **R, G, and B as full 32-bit
floating-point samples**. Highlights above `1` are preserved. RGB receives no
clamp, exposure adjustment, tone map, or sRGB transfer curve. The file uses
lossless ZIP compression in 16-scanline blocks and records sRGB/Rec.709 RGB
primaries with a D65 white point in standard EXR chromaticities. These are the
renderer's existing working primaries; this output does not convert to ACES or
add a color-management pipeline. This is a real OpenEXR image, independently
readable by EXR-capable compositing and image applications.

The alpha policy is explicit: the file has **three RGB channels and no alpha
channel**. It is an environment-composited beauty image. Existing Alpha mask,
Opaque, and bounded Blend/transmission behavior still determines traced
visibility and surface compositing. A transparent surface can reveal the
environment, which is included in RGB. Transparent-background coverage,
premultiplied RGBA output, deep data, extra render passes, and multilayer EXR
remain outside this output.

PNG retains its existing RGBA8 pixels, display tone map, digest, metadata, and
sampling sequence exactly. PNG and EXR share film, lens, shading, and path
samples; only their output storage differs. The EXR completion preview uses the
same `v / (1 + v)` tone map, sRGB transfer, and byte conversion as PNG. Thus the
native preview can look like a PNG while the EXR retains highlight radiance for
grading and compositing.

EXR metadata includes `format: "exr"`, `color_space: "scene_linear_srgb"`,
`channels: "RGB"`, `sample_type: "float32"`, and
`alpha: "none_opaque_composited"`, together with the actual camera, frame,
dimensions, samples, seed, triangle count, and asset diagnostics. Its `digest`
is BLAKE3 of top-to-bottom, left-to-right RGB samples, each encoded as
little-endian float32 (`digest_encoding: "row_major_rgb_f32_le"`). It identifies
the linear samples rather than compressed file bytes or display-preview bytes.
Color-space, alpha-policy, digest encoding, and sample digest are also embedded
as named EXR attributes. PNG's previous metadata fields remain unchanged.

The output extension selects a still's format; other extensions are rejected.
Frame ranges accept `format="png"` or `format="exr"` and default to PNG, with
deterministic names such as `frame_000000.exr`. Each frame is rendered and
published separately, so ranges retain at most one linear frame at a time.
Existing destinations require explicit overwrite. Encoding writes into a
same-directory temporary file, flushes and syncs it, then atomically publishes
it after cancellation and caller publication guards. Failed or cancelled
encoding leaves an existing destination intact and removes the temporary file.
Cancellation is checked between traced samples, during EXR writes and seeks,
and immediately before publication; one compression block or a filesystem
operation can delay the worker's response.

The existing dimension/sample bounds apply. Linear RGB uses 12 bytes per pixel,
up to 192 MiB for a 4096×4096 frame, plus scene and bounded codec working memory.
Pixel allocation is fallible. PNG-only rendering continues to allocate only its
4-byte-per-pixel display buffer and does not allocate a float image. A native
EXR completion preview explicitly adds a display buffer, up to 64 MiB, after
linear tracing; headless EXR output does not require that preview buffer.

Rust integrations can use `render_linear_scene_at`,
`render_linear_with_control_at`, `render_linear_with_projection_at`, and
`render_linear_frame_range`. `LinearRenderImage::save_exr_with_control` provides
atomic synced output. Workers that own document-identity/publication guards can
call `encode_exr` on their temporary seekable writer, then sync and publish only
after their guards pass. `to_display_image()` creates a PNG-compatible preview
only when requested.

### Thin-lens depth of field

The saved render camera supports a circular thin lens through two fields in the
shared `render.settings` command and `RenderSettings` API:

```json
{
  "aperture_radius": 0.08,
  "focus_distance": 6.0
}
```

These fields belong inside `settings.camera` alongside position, target, up, and
FOV. **Aperture radius** is a radius in scene units, not a diameter or f-stop;
zero keeps the pinhole image exactly. **Focus distance** is measured along the
camera's forward axis to a plane perpendicular to that axis, rather than along
each oblique viewing ray. The look-at target determines direction, independently
of the focal plane. Set focus distance to the camera-to-target distance to focus
on that target. Accepted finite ranges are radius `0..=1,000,000` and distance
`0.0001..=100,000,000` scene units; artistic wide apertures are allowed even when
their radius exceeds the focus distance. Omitted legacy camera fields default
to radius `0` and distance `10`.

Every sample moves its ray origin over a uniform-area circular aperture and
aims at the original film ray's intersection with the focal plane. Surfaces on
that plane stay sharp across the field of view; nearer and farther surfaces
blur according to their geometric distance. A transient orthographic view uses
the same focal-plane construction for each parallel film ray. This is sampled
ray-traced defocus, without a screen-space blur filter. Increasing samples
reduces aperture noise. Exposure stays normalized when changing aperture size;
vignetting, optical aberrations, polygonal iris blades, autofocus, and camera
motion blur are outside this model.

Lens samples use a deterministic stream separate from film jitter and path
bounces. The same scene/settings/seed reproduce the same pixels; radius zero
retains the renderer's pre-lens pinhole pixels and random sequence. Cancellation
is checked between samples. Native PNG and frame-range output use the complete
saved/overridden lens settings, and artifact metadata includes the actual full
`camera` used for that render. Lighting presets preserve the camera and lens.

The GPU raster material preview remains pinhole. Choose **Rendered preview**
or **Render PNG** to see depth of field through the shared CPU lens model;
rendered preview retains the authored lens while using the session view pose.
Its bounded preview sample count can make large apertures visibly noisy.

## glTF interchange export

The CLI and agent interfaces can export the current project to a self-contained
glTF 2.0 JSON file:

```powershell
target/debug/ezee.exe export-gltf artifacts/scene.ezee artifacts/scene.gltf
```

The exporter embeds its binary buffer as a base64 data URI, so the result is a
single file that can be handed to a glTF viewer or another DCC. It writes
render-visible evaluated triangles with normals and UV0 when every exported
corner has UV data, scalar base-color/metallic/roughness/emission material
factors, object transforms, the saved perspective camera, point lights through
`KHR_lights_punctual`, transform animation, and compatible shape-key morph
targets and weight animation. The
Python helper is `app.export_gltf(path)`; JSON-RPC uses `project.export_gltf`,
and MCP uses `ezee_export_gltf`.

The report includes object, mesh, material, camera, light, and animation counts
plus warnings. Modifiers are baked into render geometry and into compatible
morph targets. Named targets preserve position/normal deltas, material/UV
splits, current-frame default weights, and uniformly Linear or Step weight
animation. Overlapping authored targets and non-affine render modifiers fall
back to the current native shape with warnings. Mixed Linear/Step weight tracks
retain targets/current weights and report omitted weight animation. Normal-delta
interpolation can differ from recomputed native shading between keys. Supported
base-color images are embedded in the file; unresolved images retain scalar
factors with a warning. See [Interchange](INTERCHANGE.md#gltf-export) for exact
morph/modifier limits.
The native `.ezee` file is still required for lossless editing, modifier stacks,
shape-key authoring, and texture references. Morph import and full glTF
material/animation round-tripping remain future work.

The native UI includes a draft-safe Render panel for camera, environment,
point-light, output, sampling, bounce, and seed controls. **Render PNG** and the
explicit **Render preview** action start one background still-render worker.
The editor continues drawing and accepting input. The top of Properties shows
named row progress, the captured frame/revision/camera, resolution, samples,
seed, output path, and **Cancel render**, above pending draft panels so editing
a key, UVs, or shape target does not hide cancellation. Preparation and image encoding have distinct
status labels; 100% traced rows can still be preparing the output. A second
native render rejects immediately while the first is active or cancelling.

The task captures the committed scene and saved render camera. Rendering does
not apply numeric drafts, change selection, add history, or edit the current
frame. Apply/reset pending modeling or light-preset drafts and finish isolated
shape-target editing before starting. Existing source edits may continue; any
change to project identity, revision, frame, document/resource epoch, or a New,
Open, or close operation cancels/discards the old result. A late image cannot
open on a replacement document. This explicit still preview is separate from
the viewport's continuously refreshed **Rendered preview** mode and from agent
render jobs.

PNG/EXR encoding, flushing, and file sync happen on the worker into a same-directory
temporary file. Only the UI poll may atomically replace the destination, after
checking cancellation and the captured document/resource identity. A cancellation
accepted before publication never creates/replaces the image; the old destination
and last successful preview remain. Cancellation also checks writes during PNG
encoding. Noninterruptible scene preparation or filesystem operations can delay
worker exit, while the UI stays responsive and retains the single task slot.
Worker errors, panic/disconnection, and output failures release the slot and
report a recoverable error. Closing requests cancellation without joining a
live worker on the UI thread.

On success **Render PNG** writes beside the project and opens a resizable Render
preview window using the same `RenderImage` pixels and digest. **Show last render**
reopens that image after the window is closed. Native PNG output retains its
existing explicit overwrite behavior. Headless output accepts `.png` and `.exr`
extensions and refuses an existing output unless an API caller requests overwrite.

The same panel includes four deterministic starting arrangements: **Studio**,
**Three-Point**, **Product**, and **Overcast**. Choosing a preset previews it
in the viewport. Apply render settings commits it as one undo step, Reset
discards it, and Save includes the draft atomically. Presets replace only
the environment and named point lights; camera,
resolution, samples, bounces, and seed stay unchanged. The command is also
available to agents as `render.apply_light_preset`, and the Python helpers are
`app.apply_light_preset("studio")` and `await app.apply_light_preset(...)`.
Presets are editable afterward. Their lights use fixed world positions around
the scene origin, in meters, and do not automatically fit a selected model.
They contain no external image assets; HDR images and image-based lighting
remain planned. Overcast is a cool environment/point-light arrangement and
still produces the renderer's hard point-light shadows.

Portable builds include `START_LIGHT_PRESETS_DEMO.cmd` and four comparison
PNGs under `samples/`. Recreate them with:

```powershell
$env:PYTHONPATH = "python"
python examples/light_presets_model.py --binary target/release/ezee.exe
```

![Light presets on one PBR scene](images/light-presets-comparison.png)

The viewport uses all saved point-light positions/colors/intensities (up to the
same 32-light schema limit) and environment values for its supported scalar
material preview. This keeps the major base-color, metallic, roughness,
emission, ambient-occlusion, environment, and direct multi-light response on
the same scene settings as the CPU renderer. On GPUs with fragment storage
buffers the preview also traces hard visibility rays through a cached triangle
BVH. Hidden objects do not cast shadows; animation, source-cage mode, object
transforms and pending geometry all update the displayed shadow geometry.
Devices without this GPU capability show a fallback label and keep direct
material lighting active. Environment and path-traced reflections remain
renderer-specific.

Material compositing has an explicit bounded mode. The compatibility default,
**Alpha mask**, multiplies base-color factor alpha by the bilinear base-color
texture's sampled alpha at each surface hit. Coverage below `0.5` is discarded
in the GPU preview and skipped by CPU camera and shadow rays. Values at or
above `0.5` remain opaque. **Opaque** ignores both factor and texture alpha.
**Blend** uses `factor_alpha * sampled_alpha * (1 - transmission)` for its
bounded straight-through compositing. Both renderers attenuate point-light
visibility through the same hit coverage. The GPU
preview draws blended triangles after opaque depth, globally back-to-front by
their centroids' camera-space depth, with stable object/source-index tie breaks
and resolved per-face material bindings. Camera movement reorders existing
vertex ranges without rebuilding geometry or uploading vertices. This handles
separated transparent layers; intersecting or cyclic overlapping polygons can
still require triangle splitting or order-independent transparency. The native
Material panel exposes all three modes and the transmission slider. Refraction
and volumetric absorption remain outside this bounded path.

Alpha remains linear coverage even when RGB uses an sRGB texture. PNG and
managed embedded PNG payloads preserve alpha; JPEG is opaque. Missing assets
and unmapped triangles use sampled alpha `1`. CPU and GPU use matching
repeat/bilinear sampling with a bottom-left UV origin. GPU shadow triangles
retain UVs and material coverage, so transparent texels make real shadow holes
without dropping their opaque neighbors. Deduplicated, lossless 8-bit alpha
planes share the existing shadow data buffer; geometry, metadata, and alpha
payloads are checked against adapter storage-buffer limits before allocation.
Oversized shadow data disables GPU shadows with a visible fallback reason and
retains direct lighting; a later supported scene restores shadows. Texture
reload refreshes raster and shadow alpha without changing scene/history state.
Straight-through shadow compositing is bounded to eight blended intersections.

### Face orientation diagnostics

Choose **Face orientation** under **Viewport display** to inspect mesh winding:
blue marks a front-facing triangle and red marks a back-facing triangle. The
named display choice supports keyboard focus and activation and includes a
visible blue/red legend. It is a session preference; switching modes never
changes materials, render settings, scene digest, saved projects, or undo history.

Classification comes from the rasterized triangle's winding after object
transforms and modifier evaluation, independently of smooth/custom normals,
normal maps, lighting, and material color. Moving to the other side of an open
sheet changes blue to red. A reflection that reverses vertex order reverses the
diagnostic side; the Mirror modifier's winding correction keeps its reflected
fronts blue. The viewport also handles handedness-changing transform previews;
authored object transforms currently require positive scale in the core.

Both sides draw as opaque, depth-tested diagnostic surfaces. Factor/texture
alpha, Alpha mask, Blend, transmission, and the session's X-ray fill preference
cannot hide the geometry being inspected. The X-ray setting is retained and
takes effect again in the other display modes. Ordinary occlusion still applies:
orbit or use source-cage component editing to inspect another surface. Existing
topology, selected-edge/face, and hover outlines remain visible; selected faces
are slightly darker while retaining their blue or red hue. Component
mode displays the editable source cage, while object mode diagnoses the evaluated
modifier result. Cavity and guide toggles retain their normal line behavior.
Changing only the display mode reuses cached geometry and shadow data.

Capture the native two-sheet front/back fixture with:

```powershell
target/debug/ezee-app.exe --smoke artifacts/native-face-orientation.png --smoke-face-orientation
```

This scripted runtime fixture exercises the real viewport and display controls;
it is separate from acceptance testing with actual operating-system input.

### Normal vector diagnostics

**Normal diagnostics** provides session-only **Face normals**, **Corner / vertex
normals**, and **Show normals through surfaces** checkboxes, with named keyboard
focus and an editable **Length (world units)**. Cyan rays start at each evaluated
polygon's vertex-mean center. Their direction is the complete polygon's winding
normal (the core's double-precision Newell-equivalent sum, also for nonplanar
evaluated polygons). Magenta rays start at each face corner and show its actual
authored/evaluated shading normal, with the flat face normal as fallback. Shared
vertices may therefore show several split corner rays; these are not averaged
into one vertex normal, and triangulation fan diagonals do not duplicate corners.

World-space directions use inverse transpose followed by normalization, so length
stays constant under nonuniform scale. Winding normals additionally account for
negative transform determinant. Authored shading normals deliberately retain
their own direction under inverse transpose: a mirrored transform preview can
therefore show face and corner normals pointing to opposite sides. Corner rays
diagnose geometry shading normals before material normal/height maps. Object mode
uses evaluated shape keys, animation, and viewport modifiers; component mode uses
the editable source cage. Hidden objects supply no rays.

Rays use the existing filled viewport depth by default. **Show normals through
surfaces** draws only diagnostic rays without depth testing; it does not change
surface fill, Face orientation, selection outlines, or the scene. Wireframe and
ordinary X-ray have no opaque surface depth, so more vectors are naturally visible
in those modes. Material transparency affects surface depth in the usual way but
does not discard the diagnostic vectors. Rendered preview uses its explicit
material-preview fallback while diagnostics are enabled.

The deterministic scene-wide budget is 50,000 vectors, reduced if required by the
adapter's vertex-buffer limit. Earlier visible object IDs receive vectors first,
with face vectors before corner vectors within each object. The visible status
reports shown/requested counts when truncated; hiding objects or disabling one
type releases budget. GPU buffers are cached until geometry, evaluated frame,
object/preview transform, vector length/type, or allocated budget changes. Camera,
selection, material, and through-surfaces changes reuse the vector buffers.
Disabled diagnostics build no vectors. Device rebuild/replacement recreates their
buffers while preserving the session's diagnostic settings.

Capture the native rotated, nonuniformly scaled cube fixture with both normal
types enabled using:

```powershell
target/debug/ezee-app.exe --smoke artifacts/native-normals.png --smoke-normals
```

This scripted fixture exercises the actual GPU viewport and controls. It is
separate from acceptance with operating-system input.

Materials also support optional linear tangent-space normal and grayscale height
maps. The native Material panel exposes both paths and bounded strengths
(`normal_scale` in `[0,2]`, `height_scale` in `[0,0.25]`). The GPU preview and
CPU tracer derive a deterministic tangent frame from positions/UV0, apply the
normal map, and add a small height-gradient normal perturbation. Height maps
change shading only; they do not displace geometry. Normal/height references
must use linear color space and malformed paths or out-of-range strengths are
rejected atomically. Missing assets use flat-normal/neutral-height fallbacks
and remain visible in the asset diagnostics.

Direct lighting uses the CPU renderer's GGX distribution, Smith masking,
Schlick Fresnel and two-sided normal convention. The preview environment term
uses a bounded constant-environment IBL approximation: diffuse energy is
reduced for metallic surfaces, while a Fresnel-tinted specular lobe fades with
roughness. It is useful for material inspection when no HDR map is loaded, but
it is not full image-based lighting or a path-traced reflection. Direct-light
and hard-shadow agreement is verified with environment disabled. To inspect a
three-light example, run
`examples/lighting_model.py` or use `START_LIGHTING_DEMO.cmd` in the Windows
package. Toggle **Blue fill** intensity between 0 and 100 and choose **Apply
render settings** to compare the viewport response. Render PNG also includes
sampled reflections.

To render an inclusive animation range, provide an output directory. Files are
numbered in evaluation order as `frame_000000.png`, `frame_000001.png`, and so
on:

```powershell
target/debug/ezee.exe render-range artifacts/scene.ezee artifacts/frames --start 0 --end 48 --step 1
```

The range defaults to the saved animation playback range and is capped at
10,000 frames. Rendering streams each completed image to disk, so the service
does not retain the complete sequence in memory. Existing files are protected
unless `--overwrite` (or the API's `overwrite=True`) is supplied.

## Settings and agent use

`RenderSettings` is persisted in the current native schema and can be changed transactionally with
`render.settings`. It contains one camera, named point lights, environment RGB,
width/height, samples, max bounces, and a deterministic seed. The Python client
uses `app.set_render_settings(values)` and
`app.render(path, settings=..., overwrite=..., frame=...)`.
The JSON-RPC method `project.render` accepts a path, optional settings override,
and explicit `overwrite` or `frame`; the MCP adapter exposes the same operation as
`ezee_render`. Results return output path, dimensions, samples, seed, triangle
count, scene asset diagnostics, and a BLAKE3 pixel digest. `app.render_range()`
and `project.render_range`/`ezee_render_range` accept `start`, `end`, `step`,
and `overwrite`, and return one metadata record per written frame.

`render.apply_light_preset` takes `studio`, `three_point`, `product`, or
`overcast`. It preserves all non-light render settings and returns the normal
`Changed` result. Repeating the same preset is deterministic and undoable.

## Viewport GPU resource recovery

The native viewport exposes a bounded resource-reset contract for hosts that
observe a submission failure or a stale GPU resource. Call
`Viewport::request_resource_rebuild(ViewportRecoveryReason::DeviceLost)` (or
`ResourceInvalidated`) and let the next `render` call apply the reset. The
request is idempotent until that frame, and `resource_epoch()` increments
after a successful reset so asynchronous work can reject results captured
against an older generation. The reset recreates viewport pipelines, uniform
and shadow buffers, mesh caches, color/depth targets, and the registered egui
texture, while preserving the scene, command history, camera, display mode,
overlays, effects, and preselection policy. In-flight CPU rendered-preview
workers are cancelled and their completed pixels are discarded before the new
generation can publish.

This is intentionally a deterministic hand-off around the current
`egui_wgpu::RenderState`; it does not claim to recreate an adapter or device.
The host/backend still owns adapter/device replacement when the graphics API
reports a permanent device loss. After the host creates a fresh
`egui_wgpu::RenderState`, pass it to `Viewport::replace_render_state`; the
viewport rebuilds every dependent resource, registers a new egui texture ID,
increments the resource epoch, and preserves the scene/session state. This
keeps device creation policy and surface ownership outside the viewport.

Animation playback settings are persisted by `animation.set_settings` and
`app.set_animation_settings(...)`: `frame_start`, `frame_end`, and `frame_rate`.
Transform and shape-key keys accept `interpolation="linear"` or
`interpolation="step"`; Bezier handles are still future work.

The default camera looks at the origin from `[5,-7,5]`. Camera vectors must form a
valid frame. Width and height are at most 4096, total pixel samples are capped at
268,435,456, samples are 1–256, and bounces are 0–8. Point lights are bounded to
32 unique names. Renderer failures preserve the project because rendering does
not mutate scene state. `RenderControl` provides real row progress and
cancellation for native still-render workers, viewport Rendered preview, and
the separate agent render-job service.

The tracer uses a deterministic per-pixel RNG, a triangle BVH, Möller–Trumbore
intersections, GGX/Lambert direct lighting, hard visibility shadows, an
environment term, and limited reflection. PNG output applies Reinhard mapping
and sRGB encoding; OpenEXR retains scene-linear RGB values. The tracer does not
implement area-light sampling, denoising, motion blur, refraction, image packing,
or adaptive sampling. Point-light
shadows sample supported texture coverage at triangle hits; rough reflected
rays are sampled stochastically but repeat with the same settings and seed.

## Verification

`crates/ezee-core/tests/render.rs` covers deterministic pixels, PNG decoding,
overwrite protection, emission and texture response, cancellation/progress,
settings validation, save/reopen, undo/redo, and schema migration.
`crates/ezee-app/src/native_render.rs` adds deterministic gated-worker lifecycle
and live egui-control checks, actual core-pixel/PNG agreement, cancellation before
publication and during encoding, old-document/frame/resource suppression,
no-clobber/output failures, worker panic/disconnect recovery, and owner-drop
cleanup. The native `--smoke-native-render-jobs` workflow additionally requires
at least three real App updates and two distinct partial core row readings
before requesting cancellation. Its `.native-render-jobs.json` report records
those observations and verifies a completed PNG and EXR with matching display pixels, then protected
EXR bytes plus document/history
preservation. Blocking wait helpers exist only for explicit smoke setup and
tests; production Render actions always start/poll the worker. These checks do
not establish native OS input or screen-reader acceptance.
`crates/ezee-core/tests/texture_alpha.rs` adds independent patterned coverage,
shadow-hole, mode/factor/transmission, fallback, and managed PNG round-trip
fixtures. Opt-in `gpu_texture_alpha` tests exercise the production raster and
GPU shadow pipelines, CPU pixel agreement, linear alpha in sRGB maps, repeated
UVs, face slots, asset reload, and shadow-budget fallback/recovery.
`crates/ezee-app/src/viewport.rs` covers the mapping from saved render
light/environment settings into the GPU preview uniform, including bounded
multi-light uploads and the reference math for the constant-environment IBL
approximation. The repeatable native
parity capture is `ezee-app --smoke artifacts/native-render-preview.png
--smoke-render-preview`; the inspected artifact is
`docs/images/render-preview.png`.
The opt-in Vulkan pixel regressions are:

```powershell
cargo test -p ezee-app gpu_ --locked -- --ignored --nocapture
```

They compare production viewport pixels with the CPU render for direct scalar
materials and hard point-light visibility, including occluded and unoccluded
fixtures, hidden/distant blockers, animation and pending geometry.
The ignored `gpu_environment_ibl` case checks that an environment-only frame
changes with metallic and roughness when no point lights are present.

The production viewport also caches evaluated local geometry and per-object GPU
vertex buffers across camera-only redraws. Run the ignored release benchmark on
the reference machine with:

```powershell
$env:EZEE_VIEWPORT_BENCH_OUTPUT = "artifacts/viewport-dense-cache.json"
cargo test -p ezee-app --release --locked -j 1 viewport_benchmark_dense_terrain -- --ignored --nocapture
```

It records cold build time, warm CPU submission, device completion, shadow BVH
nodes, and cache counters for 1k-, 4k-, and 100k-triangle deformed quad
terrains. The numbers are synchronous machine-specific measurements and exclude
UI and texture readback; they are not an FPS guarantee.

`python/tests/test_render.py` covers the real SDK and MCP subprocesses. Run:

```powershell
cargo test -p ezee-core --test render --locked
$env:PYTHONPATH = "python"
python -m unittest discover -s python/tests -v
```

Light preset coverage also includes exact values, strict command schemas,
non-light setting/content preservation, atomic drafts and errors, one-step
history, Save/reopen, journals, and exported `KHR_lights_punctual` values.
`python/tests/test_light_presets.py` exercises sync/async/generated helpers,
CLI discovery, and MCP. The native release smoke cycles all four presets in
each of the four input profiles:

```powershell
target/release/ezee-app.exe --smoke artifacts/light-presets-native.png --smoke-light-presets
cargo test -p ezee-app gpu_light_presets --locked -- --ignored --nocapture
```

The GPU test compares each preset with explicit saved lighting, checks
distinct readbacks, and verifies geometry/buffer/shadow-cache reuse. An
independent CPU pixel and glTF check uses the example's saved source scene:

```powershell
python tools/verify_light_presets.py --binary target/release/ezee.exe --source artifacts/light-presets-model-source.ezee --output artifacts/light-presets-reference-release-verified
```
