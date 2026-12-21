# Agent visual review

MCP `ezee_render` saves a deterministic PNG and returns the Rust render metadata
in `structuredContent`. Add `include_image: true` to receive that same PNG as an
MCP image content block. The default returns metadata only.

```json
{
  "name": "ezee_render",
  "arguments": {
    "path": "C:/models/review.png",
    "settings": {
      "width": 512,
      "height": 512,
      "samples": 4,
      "max_bounces": 2,
      "seed": 42
    },
    "include_image": true
  }
}
```

Use an absolute output path on the host running EZEE. The directory must exist.
Existing outputs require `overwrite: true`. The optional image is intended for
still-image review; asynchronous and frame-range tools continue to return their
normal job/artifact metadata.

The image content has `type: "image"`, `mimeType: "image/png"`, and base64 `data`.
The first content block remains the metadata JSON as text, and the Rust-backed
`outputSchema` still describes `structuredContent`. An agent can compare the
render dimensions, scene triangle count, asset diagnostics, frame, seed, and
pixel digest before judging the image.

Inline images are limited to 8 MiB of PNG bytes. If the image is larger, becomes
unreadable, or fails the output-header check, the render remains successful:
metadata and the saved artifact remain available, with a second text block
explaining why the inline preview was omitted. Render a smaller review image
when needed. A bad `include_image` value is rejected before rendering.

Both headless and explicitly connected native-editor MCP servers support this
option. A native render uses an immutable committed snapshot and reports its
project ID/revision alongside the render metadata. Neither mode changes scene
selection, revision, or undo history to produce a preview.

For modeling, inspect first and use `ezee_commands(name)` to request an individual
command's full input/output contract. The short `ezee_execute` description keeps
units, atomicity, revision rules, and discovery guidance visible; detailed tool
restrictions live in those schemas and their linked manuals. All current MCP
tool descriptions have a tested budget of at most 700 characters each and
10,000 characters in total. Full typed command schemas remain available in
`tools/list` and named registry lookups.

Evidence: `python/tests/test_mcp_preview.py` checks opt-in/default behavior,
exact artifact bytes, Rust metadata-schema validation, unchanged inspection,
invalid-option rejection, bounded preview fallback, and description budgets.
The opt-in GPU bridge test also checks a native snapshot returned as an image.

For topology review before rendering, use MCP `ezee_summary` for compact
statistics and scene bounds, or `ezee_snapshot` for bounded world-space
wireframe data. Both preserve committed document state and support source,
viewport, and render evaluation targets. Native replies include pending-draft
and document-dialog metadata. See [compact agent snapshots](AGENT_SNAPSHOTS.md)
for filters, budgets, component-ID scope, and the packaged visual fixture.
