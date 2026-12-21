# 0002: Endpoint edge references and quad loop cuts

Date: 2026-10-25
Status: accepted for the initial geometry kernel.

The persisted mesh stores ordered face loops. Maintaining a separate persisted
edge allocator would duplicate adjacency and expand migrations before bevel
and modifier evaluation settle the topology contract. The initial kernel
therefore identifies an edge by a canonical pair of vertex component IDs,
scoped to its object. This survives face reordering and winding changes while
the endpoints remain adjacent. A split retires the original endpoint pair and
returns its inserted vertex and replacement pairs explicitly. This is not an
independent edge UUID; consumers must rediscover topology after edits and use
the project/revision guards for writes.

Loop cut follows the opposite edge of each quad in both directions. Traversal
propagates a side orientation from the seed's lower vertex ID; interpolating
every edge from its own lower ID would produce alternating offsets on meshes
with arbitrary IDs. A boundary terminates the strip. A non-quad or conflicting
path rejects the full edit, avoiding T junctions or silently cutting a partial
region. Two child quads replace every cut face, with new component IDs and
explicit face lineage. Unaffected face and vertex IDs remain unchanged.

All mutations run on a validated candidate and commit through the existing
transaction/history engine. The new connecting edges become the selection.
Edge selection was introduced in schema 2. Schema 3 adds modifier stacks
(decision 0003), schema 4 adds emission/AO materials (decision 0004), and schema 5 adds UV0/texture references.
Schemas 1 through 3 migrate in memory, preserving
geometry, UUID, revision, allocation watermarks, and face selection. Old source
files remain untouched until an explicit save.

Interactive preview, edge slide, distance offsets, multiple cuts, independent
edge attributes, and evaluated modifier identity remain future work. Adding
persistent edge UUIDs later will require an explicit migration and mapping
from endpoint pairs; this decision does not rule that out.
