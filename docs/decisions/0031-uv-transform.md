# Decision 0031: explicit UV0 transforms and a layout preview

Date: 2026-10-28

## Decision

Add `mesh.uv_transform` to the existing face-corner UV0 model. It moves existing
UV coordinates without changing mesh positions, source IDs, topology, normals,
material assignments, or unmapped faces. Native staged controls and the
CLI/Python/MCP registry use the same undoable command.

```text
uv' = pivot + R(rotation_degrees) * (scale * (uv - pivot)) + translation
```

Rotation is counterclockwise in the bottom-left UV frame. An empty `face_ids`
list means all currently mapped faces. Explicit IDs must be unique, existing,
and mapped. There is no fallback from an invalid explicit selection to the
whole object. Signed nonzero U/V scale permits mirroring without winding or
topology changes. An object without UV0 must first project or set UVs.

The native layout preview displays the source and candidate against the 0–1
tile. Numeric edits remain drafts until Apply or atomic Save. Drafts carry
source/project identity and block live-agent writes until committed/reset.
Selected-face targeting freezes an explicit source set. Full seam tools,
unwrapping, interactive corner editing, atlas packing, and extra UV sets remain
separate roadmap work.

## Bounds and compatibility

Translation/pivot components have absolute value at most 1,000,000. Signed
scale components have magnitude in `[0.000001,10000]`; rotation is in
`[-36000,36000]` degrees. Every parameter and resulting UV must be finite, and
output UVs retain the existing `[-1000000,1000000]` bounds. Compute in double
precision to avoid cancellation around large pivots. Invalid output fails the
entire command/batch without consuming history or IDs.

The native schema remains 21: this command edits existing UV0 data. Standard
glTF exports the resulting UV coordinates through its existing path. It does
not require a material texture-transform extension. Keep the `.ezee` file and
journal for editable source data and reproducible command history.

See [Texture assets and UV0](../TEXTURES_UV.md) for the user contract and
`docs/PROGRESS.md` for completed evidence.
