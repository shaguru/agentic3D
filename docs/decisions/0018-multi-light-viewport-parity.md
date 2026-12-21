# Decision 0018: upload the complete point-light set to the viewport

## Status

Accepted and implemented.

## Context

`RenderSettings` permits up to 32 uniquely named point lights. The CPU tracer
already evaluates every light, but the GPU material preview previously uploaded
only the first one. That made a saved scene change appearance when a person
switched between viewport and final render.

## Decision

The native viewport uploads two fixed 32-entry arrays containing point-light
positions and color/intensity values, plus an explicit light count. The shader
loops over the active prefix and evaluates the same inverse-square GGX/Lambert
direct-light terms used by the CPU path. Empty lights are represented by a zero
count, and the upload uses the shared `ezee_core::MAX_POINT_LIGHTS` constant.
The Render panel allocates unused `Light N` names after removal and disables
Add when the shared count limit is reached.

The viewport remains a fast single-pass preview. CPU visibility shadows,
stochastic reflections, and other ray-tracing effects stay final-render
features until a separate shadow-map or GPU tracing design is accepted.

Decision [0019](0019-viewport-point-light-shadows.md) supersedes the visibility
shadow limitation with cached BVH hard point-light shadows. Environment lighting
and reflected paths still differ between the preview and CPU render.

## Verification

`viewport_gpu_tests.rs` runs against the production Vulkan pipeline when opt-in
GPU tests are enabled. It verifies no-light output, adding/removing lights,
reordering, the 32nd supported light, and representative metallic/roughness
pixels against the CPU render. The regular viewport tests verify upload order,
zero-fill, and the shared bound without requiring a GPU.
