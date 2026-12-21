# 0049 — Small, explicit color-management contract

Date: 2026-11-14

Status: adopted for the first alpha implementation; expanded OCIO/ACES work
deferred.

## Decision

Store authored RGB values for materials and lights in scene-linear RGB in the
project schema. Metallic, roughness, ambient occlusion, emission strength, and
other scalar shading values are linear data. Base-color image references carry
an explicit `srgb` or `linear` texture color-space tag; an omitted legacy tag
uses the existing sRGB default.

Use sRGB/Rec.709 primaries with D65 white as the initial working/display
primaries. The viewport and PNG preview apply the existing bounded display path:
scene-linear shading is tone-mapped with the renderer's Reinhard mapping and
encoded to sRGB. Scene-linear EXR writes preserve unclipped RGB float32
samples, record `color_space: scene_linear_srgb`, and do not apply a tone map,
exposure, or sRGB transfer curve.

Do not silently convert authored values when a material or texture is copied;
conversion belongs at the sampling or display boundary. Unsupported texture
slots and color transforms must be reported explicitly rather than guessed.

## Boundary rules for artists and tools

| Boundary | Rule |
| --- | --- |
| Material inspector vs. API | The RGB picker shows 8-bit sRGB and converts edits using the piecewise sRGB transfer function. Scripted RGB factors are already linear. An sRGB picker value of 128 corresponds to a linear factor of about 0.216. The picker edits a factor; do not apply the render tone map to it. |
| Base-color PNG/JPEG | Use `srgb` for ordinary color images. Decode RGB before bilinear filtering, then multiply by the linear material factor. An explicitly `linear` reference bypasses the RGB transfer. Alpha is always linear coverage; the material's mask, opaque, or blend mode determines how it affects visibility. Embedded profiles do not override the declared space. |
| Normal and height maps | These store data, not colors. Set `color_space: linear` explicitly on each reference. Material validation rejects sRGB normal and height references; omitting the tag defaults it to sRGB and therefore also fails. |
| Material viewport and PNG beauty | Apply Reinhard per nonnegative RGB channel, `x / (1 + x)`, then encode to sRGB. The GPU material shader returns the mapped value to an sRGB render target; the CPU PNG writer encodes and rounds to 8 bits. A linear channel of 1.0 in the unclipped beauty therefore displays at about 188/255, not 255/255. Diagnostic overlays and selection colors are editor aids. |
| EXR beauty | Write untonemapped scene-linear RGB float32, including values above 1, with Rec.709/sRGB chromaticities and D65 white. The preview is display-mapped; the file is not. PNG and EXR both include the environment in the beauty; PNG alpha is 255, EXR has no alpha channel. |

## Alternatives and rationale

Full OCIO/ACES would provide a wider production color pipeline but would add
configuration, dependency, and interchange policy before the small core is
stable. A display-referred-only schema would lose highlight information and
make deterministic EXR output ambiguous. The chosen contract keeps authored
data deterministic, preserves radiance for offline output, and leaves a clear
upgrade boundary for named view/display transforms.

## Verification and consequences

The contract is exercised by material validation, texture sampling, PNG/EXR
metadata, deterministic render, and save/reopen tests. EXR metadata and
`render_metadata.color_space` are part of the agent-visible result contract.
The decision does not claim ACES, ICC monitor calibration, HDR display support,
or complete color-managed interchange. Those require a separate versioned
decision and reference images before release.

See [`RENDERING.md`](../RENDERING.md) and
[`TEXTURES_UV.md`](../TEXTURES_UV.md) for the current wire behavior.


### Regression checks (2026-12-08)

Reused the existing Windows debug test executables without a rebuild. Five
individual core checks passed: `material_validation_and_srgb_round_trip_are_deterministic`,
`png_sampling_preserves_uv_origin_seams_alpha_and_linear_light_filtering`,
`texture_alpha_visibility_respects_mask_factor_opaque_blend_and_missing_fallback`,
`actual_exr_decodes_as_rgb_float32_with_untonemapped_hdr_and_explicit_metadata`,
and `shared_samples_keep_png_exact_and_linear_deterministic_for_pinhole_dof_and_orthographic`.
The two opt-in viewport tests `gpu_texture_alpha_visibility_respects_modes_factor_reload_and_fallback`
and `gpu_normal_height_maps_change_material_preview_pixels` ran and passed on
Vulkan (RTX 3090 Ti, NVIDIA driver 572.47). These are offscreen pixel checks;
they do not measure monitor calibration or establish CPU/GPU image parity.
