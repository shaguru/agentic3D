# Keyboard-only focus smoke — 2026-11-21

This record captures a bounded native Windows keyboard-only pass against the
rebuilt candidate:

- Executable: `I:\EZEE_3D_builds\target-next\debug\ezee-app.exe`
- SHA-256: `8e9f627b94140722bb6ef4372e7c7849a2110ecfbfcfcefde58032714a621abbd`
- Window: `EZEE 3D — Modeling`
- Profile: Blender
- Starting document: fresh default cube, `8 vertices / 6 faces`

## Observed traversal

1. The viewport was focused with a native pointer click.
2. `Tab` entered component mode when the viewport owned focus, confirming the
   profile's mode shortcut remains active on the native surface.
3. After returning to the object surface, `Tab` moved visible keyboard focus
   through the top toolbar in order: `+ Create` → `Undo` → `History` → `Hints`.
4. The focused `Hints` control was activated with `Enter`; the Control hints
   panel opened without changing the scene topology or the selected object.
5. The panel was closed with its visible close control, returning to the editor.
6. Focus outlines remained visible on each focused toolbar control during the
   pass.

## Boundaries

This is keyboard-only and visible-focus evidence. It does not claim
screen-reader speech acceptance. The native accessibility tree exposed only
window chrome for this egui build, so NVDA/Narrator names, roles, values, and
state-change announcements remain unobserved. The full keyboard-only traversal
through every core control and the screen-reader gate remain open.

The Blender `Ctrl+R` semantic shortcut was also rechecked on this exact build
with the viewport focused; it still resolved to `Rotate`, so native modifier
acceptance remains open. The Insert Loop operation panel remains the visible
fallback.
