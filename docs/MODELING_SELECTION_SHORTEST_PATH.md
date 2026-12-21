# Shortest-Path Selection

`selection.shortest_path` selects the endpoint-inclusive shortest path on one
object's editable source topology. It is deterministic, undoable, and does not
change geometry.

Vertex endpoints traverse source mesh edges. Edge endpoints traverse the
derived edge-adjacency graph, where two edges are adjacent when they share a
source vertex. Equal-length paths use ascending stable component IDs for tie
breaking, and reversing the endpoints returns the reversed path.

Every topological step has equal cost; source edge length, object transforms,
shape-key pose, and evaluated modifiers do not affect the route. This is a
minimum-hop selection, rather than a geometric surface-distance tool. The
persisted selection is sorted by stable source IDs so swapping endpoints
produces the same selection. Identical live endpoints select that one vertex
or edge, and reversed edge endpoint references are canonicalized.

The command accepts either endpoint form:

```json
{
  "command": "selection.shortest_path",
  "args": {
    "object_id": 1,
    "endpoints": {"mode": "vertices", "start": 1, "end": 7}
  }
}
```

```json
{
  "command": "selection.shortest_path",
  "args": {
    "object_id": 1,
    "endpoints": {
      "mode": "edges",
      "start": {"from": 1, "to": 2},
      "end": {"from": 7, "to": 8}
    }
  }
}
```

Invalid or disconnected endpoints fail before changing the selection. A
successful vertex path leaves only vertices selected; an edge path leaves only
edges selected.
