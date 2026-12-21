# Render startup and viewport checks — December 9, 2026

The native render panel was drawn with its real worker held before the first row. The accessibility tree exposed `0/16` rows, `24×16`, two samples, the expected camera position and lens radius. The rest of the panel remained interactive, and cancellation preserved the scene and journal. This is an application test, not a screen-reader listening session.

A still or range request now gets a queued receipt captured before the worker starts. It includes the snapshot camera, samples per pixel, dimensions and zero progress. Polling and notifications can report a newer state. The [JSON-RPC regression](../../crates/ezee-core/tests/render_output_formats.rs) exercised both job types with and without request-specific settings, then changed the live scene and verified the output against the original request. All nine render protocol tests passed. These agent response fields are in source; the retained release was not rebuilt.

Three opt-in [GPU pixel tests](../../crates/ezee-app/src/viewport_gpu_tests.rs) passed using the production wgpu pipelines (NVIDIA GeForce RTX 3090 Ti, Vulkan, driver 572.47). These are RGB readbacks at an interior pixel:

| Fixture | Observed result |
| --- | --- |
| Cube, point light off then on | `[0,0,0]` → `[145,153,161]` |
| Single OBJ triangle, red then blue paint in Material preview | `[160,91,91]` → `[91,91,160]` |
| Same triangle and paints in Solid | `[139,141,144]` for both |
| Two point lights, four roughness/metallic pairs | GPU and CPU samples matched channel for channel in all four cases |
| Constant environment, no point lights | Diffuse, polished metal and rough metal yielded nonzero samples; switching metallic or roughness changed the response |

The comparison covers direct lighting on an unoccluded surface and a bounded constant-environment approximation. It does not qualify HDR environment maps, indirect reflections, other GPUs, or general image parity. [Decision 0052](../decisions/0052-viewport-and-final-render-backends.md) describes how the viewport and final renderer differ.
