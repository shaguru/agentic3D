# Primitive modeling

EZEE exposes a small deterministic primitive set through the same Rust command
path used by the native editor, CLI, Python SDK, and MCP adapter. Every
primitive is centered at the object origin, uses meters, and follows the
native right-handed Z-up convention.

In the native editor, press **Create** in the toolbar or open **F3** and search
for **Create primitive**. Choose Cube, Plane, Cylinder, or UV Sphere, edit the
numeric fields, then press **Create** in the form. Creating one object is one
undo step and selects that object. The form uses the same command validation
as the API; invalid dimensions/counts leave the scene unchanged. Existing Max,
Blender, Maya, and EZEE navigation/selection profiles all use the same form.

| Command | Main parameters | Topology |
| --- | --- | --- |
| `scene.create_plane` | `width`, `length`, `segments_x`, `segments_y` | XY grid, +Z winding, UV0 |
| `scene.create_cylinder` | `radius`, `depth`, `segments`, `height_segments`, `capped` | Z-up side quads and optional caps, UV0 |
| `scene.create_uv_sphere` | `radius`, `segments`, `rings` | Shared latitude rings with pole triangles, UV0 |

Dimensions must be finite and greater than `0.000001` meters; extremely small
faces may also fall below the editable kernel's geometric tolerances. Plane grid counts are bounded to
`1..=64`; cylinder radial segments are `3..=128`, height segments `1..=64`;
sphere radial segments are `3..=128`, rings `2..=64`. Bounds are part of the
command schema, so agents can validate before sending a command.

```python
from ezee import Client

with Client(binary="target/debug/ezee.exe") as app:
    floor = app.create_plane("Floor", width=8, length=5,
                            segments_x=4, segments_y=3)
    handle = app.create_cylinder("Handle", radius=.35, depth=3,
                                 segments=24, height_segments=3)
    ball = app.create_uv_sphere("Ball", radius=.75, segments=24, rings=12)
    app.save("primitives.ezee")
```

The Python helpers return integer-compatible object handles. The corresponding
async helpers are `AsyncClient.create_plane`, `create_cylinder`, and
`create_uv_sphere`. For a language-neutral agent, send the command object to
`command.execute`; read the returned object ID and revision before continuing.

Primitive creation is one transaction, supports dry runs, undo/redo, save and
reopen, and command-journal replay. UV0 is authored per face corner so seams
remain explicit during later topology edits. A cylinder without caps is
intentionally open and is useful as a modeling starting point; a capped
cylinder and UV sphere are closed manifold meshes.
