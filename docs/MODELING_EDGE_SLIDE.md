# Existing edge slide contract

`mesh.slide_edges` moves an existing, complete edge loop along its adjacent
quad rails. It changes vertex positions only. Component IDs, edge and face
topology, UV corner coordinates, material assignments, and the current source
selection remain attached to their original components. A nonzero edit clears
stale corner normals so the normal stack can recompute them. Shape-key cages
receive the same rail interpolation, including sparse targets that author a
slid vertex or its chosen rail.

## Valid targets

Pass explicit canonical endpoint references discovered with `app.edges()`:

```python
cube = app.create_cube("Slide demo")
cuts = cube.loop_cut({"from": 1, "to": 2})
edges = cuts["selected_edges"]
change = cube.slide_edges(edges, factor=0.35)
print(change["vertex_ids"], change["face_ids"], change["pivot"])
```

The factor is finite and lies in `[-0.99, 0.99]`. Positive values move toward
the deterministic positive rail and negative values move toward the other rail;
the magnitude is a fraction of the adjacent rail distance. Input edge order and
endpoint direction do not change that orientation. A closed loop starts at its
lowest-ID vertex and follows its lowest-ID neighbor. An open chain starts at
its lowest-ID endpoint. For each traversed selected edge, the quad whose
half-edge follows that traversal supplies the positive rail. The other quad
supplies the negative rail. Neighboring selected loops can share reciprocal
rails; their directions are solved together so the group slides coherently.
The lowest-ID connected loop anchors that group's direction.

The selected edges must form complete regular quad loops or open chains ending
at mesh boundaries. Every selected edge must have a quad on both sides, and
every selected vertex must have exactly two unselected rail neighbors. Branches,
partial interior chains, twisted or conflicting rails, missing edges, duplicate
references, same-loop rail intersections, non-reciprocal neighboring rails,
conflicting group orientations, and factors outside the range reject the
complete command before geometry is changed.

The command returns `{object_id, vertex_ids, face_ids, pivot}`. `vertex_ids`
contains the targeted source vertices, `face_ids` contains the affected source
faces (including other incident faces), and `pivot` is the mean source position
of the targeted vertices. A zero factor validates the same targets and returns
the same IDs while leaving the source mesh intact. The operation is atomic,
undoable, dry-runnable, revision guarded, and safe to save/reopen or replay
through the command journal.

## Python, CLI, and MCP

The synchronous and asynchronous facades use the same command and result:

```python
change = app.slide_edges(cube, edges, factor=-0.25)
change = cube.slide_edges(edges, factor=0.25)
change = await async_cube.slide_edges(edges, factor=0.25)
```

`app.commands.mesh_slide_edges`, line-delimited CLI `run`, JSON-RPC
`command.execute`, and MCP `ezee_execute` accept this payload, with the complete
edge list read from the source object:

```python
command = {
    "command": "mesh.slide_edges",
    "args": {"object_id": int(cube), "edges": edges, "factor": 0.35},
}
prediction = app.batch([command], dry_run=True)
```

`dry_run` returns the exact `GeometryChanged` data while keeping revision,
selection, allocations, and history unchanged. Rediscover edge references
after topology edits such as a loop cut; sliding itself preserves the source
references.

The portable example can insert offset loops and slide them as one group,
then save, replay, reopen, and render the result:

```powershell
python examples/loop_cuts_model.py --binary target/release/ezee.exe --offset 0.15 --edge-slide 0.2 --output artifacts/loop-offset-slide.ezee
```

## Deliberate limits and evidence

This first contract handles explicit source loops and boundary-ended chains.
It does not infer a partial loop or slide through triangles and non-quad poles.
Native Edge mode exposes the same
validation and deterministic orientation through **Slide selected edges**
(`ui.edge_slide`).

Kernel coverage is in `crates/ezee-core/tests/edge_slide.rs`. The native action
and keymap are exercised by the app interaction tests. Python integration
coverage in `python/tests/test_edge_slide.py` checks generated methods, sync and
async handles, CLI/MCP parity, dry-run agreement, UV/material/selection and ID
preservation, neighboring loops with coherent direction, open boundary chains,
invalid atomic failures, history, save,
reopen, undo/redo, and command-log replay.

![Native edge slide preview](images/edge-slide.png)
