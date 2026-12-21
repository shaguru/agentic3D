# Snapping preferences

The native viewport saves snapping choices on this device. They return when
EZEE starts again, alongside the selected hotkey profile and autosave settings.
They are independent of a project's geometry, animation, selection and command
history. Opening another project or changing hotkey profile keeps these choices.

Use the toolbar's **Snap**, **Vertex snap**, **Edge snap**, **Surface snap** and **Grid snap**
checkboxes independently. Open **Snap settings** to change their numeric values.
The controls support Tab focus, Space to toggle checkboxes, and keyboard entry in
the numeric fields. A changed control requests a preferences save; unchanged
frames do not repeatedly write the settings file.

For Move handles, acquisition follows this order:

1. A visible source vertex, when Vertex snap finds an eligible target.
2. A visible source edge, when Edge snap finds an eligible target.
3. A visible source face, when Surface snap finds an eligible target.
4. The absolute world-origin grid, when Grid snap has a valid solution.
5. Increment displacement when Snap is enabled, or free movement otherwise.

The axis or plane captured at the start of the drag stays active at every step.
Rotate and Scale use their increment settings. Numeric transform fields remain
exact. Each gesture retains a copy of its starting settings; the toolbar and
open settings menu are disabled during that gesture. Disabled numeric values
are rendered without keyboard focus targets.

## Defaults and accepted values

All five checkboxes start off. Numeric values are validated even when their
checkbox is off, so enabling a saved mode cannot reveal a hidden invalid value.

| Setting | Default | Accepted range |
| --- | --- | --- |
| Move increment | 0.1 m | 0.000001–1,000,000 m |
| Rotation increment | 5° | 0.001–360° |
| Scale increment | 10% | 0.001–10,000% |
| Vertex radius | 12 logical UI pixels | 2–64 pixels |
| Edge radius | 12 logical UI pixels | 2–64 pixels |
| Surface radius | 12 logical UI pixels | 2–64 pixels |
| World grid step | 1 m | 0.000001–1,000,000 m |

Scale is stored as a factor delta: `0.1` means 10% of the drag-start scale. Move
increments use the active coordinate space; the grid step always uses world
meters from origin `(0, 0, 0)`. Radii use logical UI pixels.

## Settings file and compatibility

On Windows the default location is `%LOCALAPPDATA%\EZEE3D\settings.json`.
On other platforms it is `$XDG_CONFIG_HOME/ezee3d/settings.json`, falling back to
`$HOME/.config/ezee3d/settings.json`. An explicit native `--settings <path>`
selects another file, useful for a portable workflow or isolated verification.

The existing preferences schema remains version 1, with a defaulted `snap`
record. Existing files without this record retain their saved hotkey profile
and autosave choices and receive the snapping defaults in memory. Missing
members inside a `snap` record also receive their individual defaults, including
the edge and surface controls. Loading a file does not rewrite it or create a backup.

For example:

```json
{
  "schema_version": 1,
  "keymap_preset": "max",
  "autosave_enabled": true,
  "autosave_interval_seconds": 120,
  "snap": {
    "enabled": false,
    "move_increment": 0.1,
    "rotation_increment": 5.0,
    "scale_increment": 0.1,
    "vertex_enabled": false,
    "vertex_radius": 12.0,
    "edge_enabled": false,
    "edge_radius": 12.0,
    "surface_enabled": false,
    "surface_radius": 12.0,
    "grid_enabled": false,
    "grid_step": 1.0
  }
}
```

Persistence rejects unknown settings, invalid types, nonfinite numbers and
out-of-range values. Loading reports invalid data and leaves the file intact.
Saving validates the complete record before creating any directory, temporary
file or backup. Runtime gesture normalization remains a defensive fallback;
it does not silently repair malformed saved preferences.

Successful saves keep the previous settings as `settings.json.bak`, write and
sync a temporary file in the same directory, then atomically replace the main
file. A backup or publication failure returns an error and leaves the previous
main settings file available. The temporary file is cleaned up on failure.

## Implementation and verification

`session::Preferences::snap` exposes the loaded `SnapSettings` value.
`Preferences::with_snap(settings)` adds the current value to the existing
profile/autosave save operation. `SnapSettings::validate()` supplies the shared
numeric checks; `Preferences::load` reports `InvalidData` and `save` reports
`InvalidInput` for invalid records.

Focused tests in `session.rs` cover every control's roundtrip, preservation of
other preferences and backups, old and partial schema-1 records without
rewrites, invalid numbers/types/unknown members, and an atomic save failure
caused by an unavailable backup destination. Tests in `snapping.rs` cover named
controls, keyboard toggles and radius editing, the priority/status text,
unchanged-frame detection, and the gesture focus lock. Native restart evidence
is produced separately by the integrated native persistence smoke.
