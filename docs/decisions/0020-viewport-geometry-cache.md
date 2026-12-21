# Decision 0020: persistent viewport geometry cache

## Status

Accepted and implemented.

## Decision

The material viewport keeps a cache per visible object. Each entry stores the
validated evaluated triangles and editable edge endpoints in object-local space,
the transformed shadow triangles, and persistent GPU vertex buffers for the
solid and wire passes. Camera and viewport-size changes update only uniforms and
render targets; they do not rebuild scene geometry or re-upload vertex buffers.

The local entry is rebuilt when the displayed source mesh, enabled modifier
stack, shape keys/frame, or source-cage mode changes. World-space vertices and
shadow triangles are rebuilt when the evaluated object transform or a disposable
transform preview changes. Material or selection changes rebuild only that
object's shaded/overlay vertex buffer. Hidden objects are removed, newly visible
objects are added, and a same-revision candidate scene is safe because its
actual object data is compared rather than relying on revision alone.

## Boundaries

The cache is session-only and owns GPU resources on the viewport device. It does
not yet provide device-loss recovery, cross-viewport sharing, or GPU timestamp
profiling. Shadow BVH storage is still updated only when world-space triangles
change. Texture assets retain their separate reloadable cache.

## Verification

`crates/ezee-app/src/viewport_gpu_tests.rs` verifies that camera movement reuses
scene vertex uploads while shadow pixels remain CPU-matched through independent
lights, blockers, animation, transform previews, same-revision candidates, and
empty scenes. The ignored release benchmark
`viewport_benchmark_dense_terrain` records cold build, warm submission, device
completion, shadow-node, and cache-counter data. The RTX 3090 Ti/Vulkan result is
stored in `artifacts/viewport-dense-cache-224b.json`; the pre-cache comparison is
`artifacts/viewport-dense-baseline.json`.
