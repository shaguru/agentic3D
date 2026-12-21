# Blender shortcut timing and native modeling — 2026-12-08

Tested on Windows with OS pointer and keyboard input, separate application settings and a fresh default cube. Two builds were used for different questions:

| Editor | Observation |
| --- | --- |
| Retained release `84DC2FD8030C0A3F4A1E78C572057E14B4C9EC3F68F5D91C69DA950C845E347B` | In Blender Edge mode, one selected front vertical edge, `Ctrl+B` activated Box Select. Plain Select and the native Operation panel provided a working path to Bevel. |
| Rebuilt debug `9E33D08DB244B1C436664D7B57D9ED90D16EFB5C32CE760A5DE2CE3E5C337D46` | Same profile, cube, edge, and input method: `Ctrl+B` opened Bevel selection with a 16-vertex / 10-face preview, while the source remained 8/6. Escape closed it. With the same edge still selected, `Ctrl+R` opened Loop cut with a 12/10 preview. Escape returned to 8/6 again. |

The preset resolver used to compare a key press with the modifier state at the end of the input frame. It now matches the modifiers attached to the key-down. The 22 keymap tests passed, including fast Ctrl release, late Ctrl press, and consumed key events. The native check confirms the two previews on the named debug binary only.

## Modeling and Undo on the retained release

After the failed shortcut, the panel previewed and committed Bevel. Native `E` opened Extrude and `I` opened Inset. The initial 0.20 m inset on the many-sided cap was refused with a visible explanation and disabled Apply; a smaller inset succeeded. Insert loop on a selected vertical edge previewed the final cut. Observed committed vertex/face counts: **8/6 → 16/10 → 24/18 → 32/26 → 40/34**.

A selection interruption after bevel is reflected in the journal. Eleven native Undo transactions reversed all four modeling operations and all seven selection changes after the initial cube. For each Undo the before and after content digests matched the original transaction in reverse. The final scene, including selection, matched the initial cube digest at revision 23. The bridge only read the document and journal. See the [transaction evidence](../../artifacts/blender-native-release-20261208.json).

This is a successful geometry and history check and a failed shortcut on that release. It is not a clean three-profile acceptance pass. Repeat the complete sequence on one release candidate that contains the shortcut fix.
