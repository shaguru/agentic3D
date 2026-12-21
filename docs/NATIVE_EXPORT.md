# Native model export

Choose **Export...** in the native editor toolbar to export the committed scene
as JSON glTF (`.gltf`) or binary GLB (`.glb`). This panel uses the same
`Scene::export_gltf` implementation as the CLI, Python SDK and MCP tools. See
[model interchange](INTERCHANGE.md) for supported geometry, PBR images, HDR
emission, camera/light and animation data, and their limitations.

## Human workflow

1. Apply or reset pending transform, material, modifier, render and animation
   edits. Resolve document/recovery dialogs and finish viewport drags.
2. Open **Export...**. The first path defaults to the current project name with
   `.glb`, or `exported.glb` for an unsaved scene. A previously entered path is
   retained for the next export.
3. Enter an **Export path** and choose **glTF (.gltf)** or **Binary GLB (.glb)**.
   A supported suffix typed into the path selects its matching format. Changing
   format rewrites an existing supported suffix. If the name has no suffix,
   the chosen format supplies one. Unsupported suffixes produce an error.
4. Use an existing destination folder. The panel displays the resolved absolute
   destination so relative paths can be checked before export.
5. Choose **Export model**. If the destination already exists, review its path
   and size, then choose the separate **Replace existing file** action. The
   first click never replaces an existing file.
6. Keep the panel open while the worker converts the scene. Completion reports
   object, mesh, material, animation, camera and light counts, and displays the
   core export warnings. Read those warnings before using the file elsewhere.

Export evaluates visible render geometry and supported animation. Modifier
stacks and other editable native structures are subject to the core interchange
contract. Save an `.ezee` project to preserve the editable document. Export adds
no undo step and does not change selection, frame, settings, scene or journal.

Tab and Shift+Tab move between the path, format choices and buttons. Enter or
Space activates a focused button. A mint outline marks keyboard focus. Escape
closes the panel when it owns focus; it also prevents any active export from
publishing. Escape in another editor panel leaves this panel open.

## Background work and cancellation

One export worker runs at a time. It owns a clone of the committed scene,
including its existing project directory for resolving external image assets.
Its captured project ID, revision, frame, render settings, animation settings
and project path describe the source. A snapshot digest is computed on the
worker and retained in structured smoke evidence. Human feedback shows the
destination, counts, warnings and frame. Displayed Windows paths omit the
verbatim DOS prefix and use ordinary UNC spelling; internal filesystem checks
and publication keep canonical paths.

The worker writes a disposable file in the chosen destination directory using
the existing atomic core exporter. It never publishes to the human-selected
destination. The UI thread publishes the completed file only after checking
that the source, pending-edit readiness and destination still match. A new
destination uses a no-clobber publish; an explicitly reviewed existing file
uses atomic replacement. This avoids leaving a partially written model.

**Cancel export**, closing the panel, changing the source, opening another
project, document dialogs, pending drafts and editor shutdown prevent
publication. The existing core conversion has no interrupt callback: a
cancelled worker finishes its conversion and removes its disposable output.
The single worker slot remains occupied until it exits, so repeated clicks
cannot accumulate export workers. The UI never waits for a live worker.

Existing destinations must be regular files. Directory, symlink and Windows
reparse-point destinations reject. Export cannot replace the native source
project. Replacement review is bound to the resolved path, source stamp and
file metadata; changing any of them requires a fresh review. The metadata is
checked again immediately before publication. This detects ordinary external
file changes; it is not an OS-level compare-and-replace lock against another
process deliberately restoring identical metadata. External image files are
resolved during worker preparation, so later changes to those source files do
not update the staged output.

There is no percentage progress estimate for the core conversion. The panel
shows that preparation is active and remains responsive. Cloning a very large
scene still incurs the same initial memory/copy cost as native render snapshots.

## Accessibility

The panel publishes these names through AccessKit:

| Control | Accessible name |
|---|---|
| Path input | Model export path |
| glTF choice | Model export format glTF |
| GLB choice | Model export format GLB |
| New export / start review | Export model to file |
| Confirm replacement | Replace existing model export |
| Cancel active work | Cancel model export |
| Close panel | Close model export |

Path/readiness errors and replacement warnings use stable alert nodes. Results
and warning counts use stable polite status nodes. Feedback does not grab focus.

## Integration API

`crates/ezee-app/src/export_panel.rs` is intentionally self-contained. It adds
no scene command, action-registry entry, schema field or dependency. `tempfile`
and the other libraries are already native-app dependencies.

- Declare `mod export_panel`, add `ExportPanel` to `EzeeApp`, and initialize it
  with `Default::default()`.
- The toolbar **Export...** button calls
  `export_panel.open_for_project(document_path.as_deref())`.
- Call `export_panel.show(ctx, &scene, ready_to_export)` on every UI update,
  including while the panel is closed. Copy a returned `Some(message)` to the
  app status bar. This drains cancelled workers without blocking.
- `ready_to_export` must be false while pending drafts, viewport drags,
  document/recovery/first-launch dialogs or closing prevent using the committed
  document. A false readiness value also cancels publication for an active job.
- Global modeling shortcuts must check
  `!export_panel.owns_keyboard_focus(ctx)` alongside the other panels.
- Include `export_panel.open` and `export_panel.is_busy()` in any relevant
  modal/editor conflict checks.
- On project replacement or close, call `export_panel.cancel(reason)` before
  replacing the scene or shutting down. `cancel` clears any replacement review
  and prevents active publication immediately. A completed worker is drained by
  the next `show`, or its disposable result is dropped with the panel at exit.

The explicit native smoke harness calls
`export_panel.smoke_export(ctx, &scene, output_base)`. It runs the same worker
and publish path for both suffixes, handles a distinct overwrite review when
needed for the initial output, then always repeats each export through a
distinct review and explicit replacement. It checks that review preserves the
existing bytes and that unchanged replacement bytes are deterministic. It also
independently checks JSON/GLB framing and source/journal purity.
It returns a JSON report for the root app to save beside its native capture and
leaves the panel open with the final GLB result. Only this named harness helper
waits synchronously, with a 60-second timeout per worker; production UI does not.

Panel tests cover actual background export/reimport, overwrite review, changed
destinations, source/project/frame/settings/Save As invalidation, pending-edit
readiness, cancellation, temporary-file cleanup, core failure, path validation,
named controls, Tab/Enter activation and focus-scoped Escape. Build verification
is recorded in the current progress document after the root integration run.
