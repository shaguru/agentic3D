# Simple Deform: Bend, Twist, and Taper

Simple Deform is an editable object-local modifier. It changes vertex
positions at its position in the stack while retaining the source cage,
component IDs, polygon loops, material slots, UVs, and shape targets. It adds
the familiar Bend/Twist/Taper family to the existing Max-style modifier stack.

## Human workflow

1. Prepare enough geometry along the deformation axis. Insert loop cuts or
   place Subdivision before the deformer; a modifier moves existing vertices
   and does not add tessellation itself.
2. In Object mode, add **Simple Deform** from Properties. Choose **Bend**,
   **Twist**, or **Taper**, then an object-local X, Y, or Z axis.
3. Set the local **Origin** and **Length**. For Bend/Twist, **Angle (degrees)**
   defines the angular change over that length. For Taper, **Factor** defines
   the change in transverse scale over that length.
4. Optionally enable **Limit deformation**. Set Lower and Upper limits along
   the chosen local axis, measured from Origin. Set Falloff in meters for a
   smooth entry/exit; it must fit within half the interval span. All four
   controls have named keyboard targets and support Tab, Space and numeric entry.
5. Update settings, or use Save to commit the draft with other pending edits.
   Reset settings discards the draft. Use the normal stack controls to move,
   mute, restrict viewport/render visibility, apply, or remove the modifier.
6. In **Property Animation**, key `simple_deform_angle` or
   `simple_deform_factor`, then scrub the timeline. These use the existing
   Linear/Step property tracks and preserve the authored base parameter.

The axis and origin are object-local and follow earlier modifiers. Object TRS
is applied afterward. Moving Simple Deform before/after another modifier
changes its input intentionally. The existing Freeze/Reset commands and
component editing retain their established source-cage behavior.

## Coordinates and units

Subtract Origin from the incoming position, then use a right-handed local
frame `(u, v, w)`, with `w` along the selected axis:

| Axis | u | v | w |
|---|---|---|---|
| X | Y | Z | X |
| Y | Z | X | Y |
| Z | X | Y | Z |

Coordinates and Length use local meters. There is no automatic bounding-box
normalization. Changing an earlier modifier's bounds therefore does not
silently change the deformer length or origin. Negative axial positions work
relative to the same origin; Length is a reference span, not a clipping region.

**Twist:** rotate `(u, v)` around `w` through
`theta = radians(angle_degrees) * w / length`. Axial coordinates and radial
distance stay unchanged. A point at Origin has zero twist; a point one Length
along the axis receives the full Angle.

**Taper:** multiply `(u, v)` by `s = 1 + factor * w / length` and retain `w`.
At Origin the transverse scale is one; one Length along the axis it is
`1 + factor`. Scale must stay positive over the evaluated input. Singular or
inverted results reject instead of collapsing or reversing the mesh.

**Bend:** with `k = radians(angle_degrees) / length` and `theta = k * w`,
the neutral line follows a circular arc in the `u/w` plane:

```text
u' = u*cos(theta) + (1-cos(theta))/k
v' = v
w' = (1/k-u)*sin(theta)
```

Angle zero is exact identity. Small angles use a numerically stable identity
limit. Positive bend curves toward positive `u`; the circular center is at
`u = 1/k`, `w = 0`. The local Jacobian must retain a positive determinant.
Restore the selected axis frame and add Origin after deformation.

## Axial limits and falloff

With limits disabled, the formulas above retain their previous calculations,
serialization and digest behavior. Enabling limits stores an explicit
`limits: [lower, upper]` interval in local axial meters after subtracting Origin.
This is independent of the reference Length and any preceding geometry bounds.

Below Lower the incoming position is unchanged. Inside the interval, activation
is integrated from Lower. A positive Falloff ramps activation from zero to one
using cubic smoothstep over the entry span and back to zero over the exit span.
The integrated distance `t` replaces `w` in the Twist angle and Taper scale.
It stops increasing above Upper, so those regions continue with constant twist
or constant transverse taper scale rather than additional twist/taper.

For interval span `S = upper - lower` and Falloff `f`, the final integrated
distance is `S - f` (or `S` for zero Falloff). Angle and Factor remain rates
over Length; enabling Falloff therefore reduces the accumulated amount. The
modifier does not renormalize to force the original total Angle or Factor.
In the interior outside either ramp, `t = w - lower - f/2`.

Bounded Bend uses `theta = radians(angle_degrees) * t / length` and adds the
remaining axial distance `r = w - lower - t` along the bent tangent:

```text
u' = u*cos(theta) + (1-cos(theta))/k + r*sin(theta)
v' = v
w' = lower + sin(theta)/k - u*sin(theta) + r*cos(theta)
```

Small/zero angles retain the stable identity limit. Above Upper the Bend tail
continues as a rigidly rotated/translated straight section. With positive
Falloff, the entry/exit derivatives are continuous; zero Falloff deliberately
uses hard activation boundaries. Analytic Jacobians transport authored corner
normals for all three modes and axes.

Lower and Upper must be finite with `lower < upper`. Falloff must be finite,
nonnegative, and no greater than half the interval span; a nonzero Falloff
requires explicit limits. Invalid fields remain visible, correctable drafts.
Update/Save reports the shared validation error and preserves the committed
scene, history, existing file, and the correctable draft. A valid Update or
Save publishes the complete modifier as one undo step; a pending draft never
changes the command journal until that commit succeeds. Reset settings (or
Undo while a draft is pending) discards the draft without consuming committed
history. Disabling limits also clears Falloff to zero.

## Surface quality and limits

Authored corner normals use the inverse-transpose deformation Jacobian at
their source corner. This keeps normals tangent to the deformed surface under
nonuniform Taper, Twist, and Bend. A later Weighted Normal modifier can instead
compute normals from the evaluated polygon cage. A muted/hidden deformer does
not discard authored corner normals.

The modifier does not create subdivisions, weld vertices, change topology,
or provide a separate gizmo object. Axial limits localize the deformation on
the incoming mesh. Sparse geometry cannot form a smooth curve; add
segments before the deformer. Existing evaluated convexity/finite-geometry
validation remains in force. Large twists/bends on coarse polygons may reject
with a modifier diagnostic. Global distant self-intersections remain outside
the current mesh validator; a positive local Jacobian is not a global
intersection test.

## Agent contract

`modifier.add_simple_deform` appends the modifier and returns the existing
`ModifierChanged` result with object/modifier IDs. Python and async object
handles expose `add_simple_deform`; returned modifier handles support normal
inspection, set, reorder, apply, remove, and property-key helpers.

The command defaults are Bend, Z, Angle 45 degrees, Factor 0, Length 2, and
Origin `[0,0,0]`, with limits omitted and Falloff 0. Native Add starts with
Angle 0 for a safe identity modifier.
Angle is bounded to ±3600 degrees, Factor to ±1000, Length to
`[0.000001,1000000]`, and Origin components to absolute values ≤100000000.
All numbers must be finite. Parameter validity alone does not guarantee valid
geometry; every evaluated frame still passes the existing mesh diagnostics.

```python
deform = object_handle.add_simple_deform(
    mode="twist", axis="z", angle_degrees=45,
    length=2, origin=[0, 0, 0], limits=[-0.75, 0.75], falloff=0.25,
)
deform.set_keyframe("simple_deform_angle", 0, 0)
deform.set_keyframe("simple_deform_angle", 24, 90)
```

Commands use the same revision guards, dry-run, transactions, history, journal,
and structured errors through CLI batches, JSON-RPC, Python, MCP, or the live
editor. Pending native settings participate in dirty tracking and atomic Save;
live-agent writes wait while a human draft is pending.

Simple Deform was introduced in schema 21. Saving now writes schema 22;
schemas 1–21 migrate in memory. The optional limits/falloff extension omits default fields
to preserve legacy serialized bytes and digests. Native `.ezee` files retain editable deformation and
animation. Standard glTF receives the sampled render geometry; nonlinear
deformation cannot be represented by the supported linear morph-target export
and reports an explicit fallback. Property-track export keeps its existing
sampled-frame warning. See [Interchange](INTERCHANGE.md).

Run `examples/simple_deform_model.py` for the source/result fixtures, journal
replay, and endpoint renders. See `docs/PROGRESS.md` for completed validation.
Run `examples/bounded_deform_model.py` for animated Bend/Twist/Taper bars with
limits `[-0.6, 0.8]`, Falloff `0.2 m`, an editable project, replay journal and
render. In a portable build, open `START_BOUNDED_DEFORM_DEMO.cmd`.

The `--smoke-simple-deform` native workflow exercises unbounded and bounded
Bend/Twist/Taper on every axis for every input profile. It checks disposable
preview versus committed/replayed geometry, Reset, failed Save, Save/reopen,
the two native commit paths (Update then Save and direct Save), exactly one
history step, invalid draft/file/history preservation, and live-agent write
guards, then displays a bounded three-deformer sample. A
`.simple-deform.json` report is written beside the capture. Its `case_count`
and per-case `commit_path` fields make the coverage auditable. This synthetic
controller workflow does not establish actual Windows input or screen-reader
speech acceptance.

![Bend, Twist, and Taper animation endpoints](images/simple-deform-render.png)

![Native Simple Deform settings](images/simple-deform-native.png)
