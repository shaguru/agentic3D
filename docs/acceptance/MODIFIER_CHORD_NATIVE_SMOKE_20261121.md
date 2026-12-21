**December 8 follow-up:** [Native shortcut timing retest](BLENDER_SHORTCUT_TIMING_20261208.md) covers a fast Ctrl release that produced Box Select on the old release. Both chords opened the correct previews in the rebuilt debug editor.

# Native modifier chord smoke — 2026-11-21

This record binds native Windows modifier-chord observations to the retained
EZEE candidate:

- Executable: `I:\EZEE_3D_builds\target-next\debug\ezee-app.exe`
- SHA-256: `f2da6451daebdcb2e6856673f2d28a7f5caf973bbc6ace53f58b53d69e7d59e2`
- Profile: Blender
- Starting mesh: fresh cube, `8 vertices / 6 faces`
- Component context: Edge mode, one visible cube edge selected

## Ctrl+R

The native helper dispatched `ctrl+r` with a left-specific `VK_LCONTROL`
packet. The visible result was the `Operation` panel with `Loop cut` selected,
`Loop Cut` parameters, and a preview reporting `12 vertices / 10 faces`.
The operation remained a draft until Apply, so the test did not mutate the
scene while checking routing.

Evidence report: `artifacts/native-ctrl-r-edge-current-20261121.json`.

## Ctrl+B

After closing the loop-cut draft with Escape, the same selected edge and profile
received native `ctrl+b`. The visible result was the `Operation` panel with
`Bevel selection` selected, bevel width and segment controls, and a preview
reporting `16 vertices / 10 faces`.
The operation remained a draft until Apply, so the test did not mutate the
scene while checking routing.

Evidence report: `artifacts/native-ctrl-b-edge-current-20261121.json`.

## Boundary

These observations close the modifier-chord routing uncertainty for valid edge
selection. They do not by themselves complete the three-profile modeling
fixture: Blender still needs the full same-run commit/undo protocol, and the
same protocol remains to be captured for 3ds Max and Maya. Face mode or object
mode is not a valid Loop Cut chord context; in that context `Ctrl+R` correctly
falls through to the profile's unmodified `R` action.
