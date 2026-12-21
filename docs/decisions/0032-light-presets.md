# Decision 0032: deterministic saved light presets

Date: 2026-10-28

## Decision

Add four small, deterministic render-light presets—**Studio**, **Three-Point**,
**Product**, and **Overcast**—through `render.apply_light_preset`. A preset
replaces only the saved environment RGB and named point-light list. Camera,
output dimensions, samples, bounces, seed, and animation remain unchanged.

The command is undoable, transactional, journaled, and shared by native,
Python, CLI, JSON-RPC, and MCP. Native Render settings expose the same preset
selector beside the existing manual light editor; Apply remains explicit and
Save commits it atomically. Presets are intentionally compact and inspectable:
they use at most three uniquely named point lights and finite environment
values. They do not embed images or add a renderer dependency.

HDR images, image-based lighting, area lights, and custom preset files remain
future work. A preset is a starting arrangement; users can edit its lights and
environment numerically afterward.

See [Deterministic CPU rendering](../RENDERING.md) and decision 0018 for the
shared CPU/GPU lighting contract.
