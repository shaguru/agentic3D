# Native keymap smoke — 2026-11-21

This record captures a bounded real-Windows input check against the rebuilt
`I:\EZEE_3D_builds\target-next\debug\ezee-app.exe`. It is evidence for
profile selection and primary transform shortcut routing; it does not claim the
complete extrude/inset/bevel/loop-cut fixture or screen-reader acceptance.

## Observed workflow

1. Launched the debug editor and selected the unique `EZEE 3D — Modeling`
   window.
2. Opened the compatibility profile menu and switched from **3ds Max** to
   **Blender**. The status bar changed to `Keymap: Blender`.
3. Sent the Blender `G` shortcut through real Windows keyboard input. The
   viewport switched from **Select** to **Move** and displayed the move gizmo.
   Returned to Select with the native Select control without dragging, so the
   cube remained unchanged.
4. Switched to **Maya**. The status bar changed to `Keymap: Maya`.
5. Sent the Maya `W` shortcut. The viewport switched to **Move** and displayed
   the move gizmo.
6. Switched to **3ds Max**. The status bar changed to `Keymap: 3ds Max`.
7. Sent the Max `R` shortcut. The viewport switched to **Scale** and displayed
   the scale gizmo.

## Result

The three compatibility presets are selectable in the running native editor,
the active profile is visible in the status bar, and each profile routes its
primary transform shortcut to the expected native tool. No geometry was
dragged or changed during this smoke check. The broader native acceptance
 gate remains open for complete modeling fixtures, pointer cancellation and
 failed-save flows, screen readers, and expert workflow observation.
