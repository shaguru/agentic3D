# 0052: Separate the interactive viewport from the final renderer

Accepted 2026-12-08 for the development candidate. This records the implemented choice left open by decision 0001.

Use wgpu rasterization for native interaction and the Rust CPU ray tracer in `ezee-core` for final frames. Both consume evaluated scene data. The viewport uses viewport modifier visibility/levels and editor overlays; the tracer uses render visibility/levels, evaluates lighting along rays, and writes PNG or scene-linear EXR. Headless agents can render without creating a window or requiring a GPU adapter. The viewport does require a working adapter.

Using the raster preview as the final frame would lose render-specific evaluation and indirect effects. Requiring a GPU path tracer would couple headless rendering to driver support. A future GPU final backend must preserve the public scene/render contract and qualify separately. This choice does not promise pixel equality or set a minimum supported GPU.

Evidence: `crates/ezee-app/src/main.rs` selects `Renderer::Wgpu`; `viewport.rs` creates a wgpu render pipeline. `crates/ezee-core/src/render.rs` implements ray traversal, seeded sampling and frame output; `crates/ezee-core/tests/render.rs` covers the offline path. [Decision 0018](0018-multi-light-viewport-parity.md) describes the lighting shared between backends. [Decision 0049](0049-color-management-contract.md) records the GPU and CPU color checks. The [headless benchmark](../../benchmarks/README.md) exercised an actual async job to completion on the existing release CLI.
