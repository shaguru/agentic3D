# Viewport overlay controls

Date: 2026-11-07

The viewport now has three session-local guide switches:

- **Floor guide** draws a bounded XY floor outline.
- **Grid** draws the minor XY grid lines.
- **Axes** draws the red X and green Y origin axes.

All three are visible by default and can be changed from the `Viewport
overlays` panel. The settings live on the native viewport session only. They
are not serialized into the ezee-core scene, do not change the scene digest,
and do not create command-history entries. Object wire overlays remain visible
regardless of these guide switches.

Focused coverage:

- defaults and independent toggling of all three settings;
- AccessKit labels for each checkbox;
- scene-digest immutability while the controls are used.

The native app test command is:

```text
cargo test -p ezee-app viewport_overlays --lib
```
