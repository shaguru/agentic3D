# Decision 0019: cached BVH shadows in the material preview

## Status

Accepted and implemented.

## Decision

The viewport builds a world-space triangle BVH from its displayed geometry,
including animation, object transforms, source-cage mode and pending previews.
It reuses GPU buffers when triangle positions are unchanged. The fragment shader
traverses preorder escape links for hard visibility rays to each saved point
light, using the CPU renderer's intersection thresholds and origin offset.

This keeps the existing raster pipeline and provides per-pixel shadow boundaries
without a shadow-map resolution or light-distance cap. Environment lighting and
glossy reflected paths remain renderer-specific. Devices without fragment
storage buffers use the previous direct-light preview and display a fallback
label. Oversized shadow buffers return an error before GPU allocation.

## Verification

Opt-in GPU tests compare direct-light/shadow pixels with CPU output, verify
independent lights, hidden/distant blockers, animation, pending transform and
same-revision preview geometry, empty scenes, cache reuse and fallback behavior.
The regular BVH test checks escape links, parent/child bounds and complete leaf
coverage for several tree sizes.
