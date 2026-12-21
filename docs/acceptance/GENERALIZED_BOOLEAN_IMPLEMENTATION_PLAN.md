# Generalized Boolean implementation and verification plan

Prepared: 2026-11-04. Status: **G0/G1 groundwork, bounded G2 fragments, and a
disposable f64 G3 result prototype are implemented; the complete stage gates
below remain open**.

The initial Rust-only diagnostic ledger now extracts deterministic source
triangles, retains provenance, checks local closed-mesh requirements and work
budgets, and classifies stable cross-source triangle pairs. Adaptive source
predicates are selected in [decision 0044](../decisions/0044-general-boolean-predicate-boundary.md).
This does not complete numerical qualification, stitching, or any general
Boolean operation. Bounded fragment construction is recorded separately below.
The implementation boundary is recorded in
[the ledger report](GENERAL_BOOLEAN_LEDGER_REPORT.md).

The source-audit slice adds an opt-in bounded same-source surface audit with
prescribed-contact checks, source-record digests, report/reject policies, and
separate pair/candidate/finding caps. Adjacent overlap and intersecting shell
fixtures are covered; see [the audit note](G0_G1_IMPLEMENTATION_NOTE.md).

The current three-agent slice adds a deterministic inclusive X sweep,
[bounded source-shell qualification](GENERAL_BOOLEAN_SOLID_QUALIFICATION_REPORT.md),
and a [guarded transverse event ledger](GENERAL_BOOLEAN_EVENT_LEDGER_REPORT.md).
Source contacts use exact supporting-plane/separating-line interval proofs for
collinear edges meeting only at a prescribed vertex. Independent analytic
event fixtures cover oblique translated planes; source fixtures cover concave
and genus-one boundaries. [Decision 0045](../decisions/0045-general-boolean-construction-and-event-identity.md)
and the [fixture manifest](GENERAL_BOOLEAN_FIXTURE_MANIFEST.json) freeze a
documented numerical/event sub-contract. Full G0/G1 remain open: broader
event-root and numerical evidence, and publishable f32
output have not been qualified. No generalized command or modifier is exposed.

The G2 slice now uses pinned Spade constrained triangulation in normalized
barycentric coordinates. It preserves symbolic event identity, source-edge and
fan-diagonal segmentation, per-triangle attributes, and complete source coverage
including closed-loop interiors. Independent production oracles cover an
area-4 internal loop within an area-128 source triangle; adversarial tests add
disconnected and nested loops. See [the fragment report](GENERAL_BOOLEAN_FRAGMENT_KERNEL_REPORT.md).
The separate source-audit/solid APIs remain prerequisites for G3 consumption;
`complete` in the fragment ledger denotes local coverage, not solid validity.
Responsive upstream cancellation, full numerical/graph qualification, and f32
publication remain open. Additional fragment evidence covers fresh-process byte
replay, all 720 source-node and constraint orders, affine coverage, and finite
extreme-scale acceptance/refusal boundaries.

The G3 prototype now rebuilds fresh source-solid qualification and fragments,
classifies guarded samples with exact-predicate ray parity, applies the three
operation truth tables, and stitches typed source/event vertices into disposable
f64 triangles. It checks edge incidence, connected vertex fans, shell nesting,
cavity orientation, and bounded represented-coordinate volume. Independent
analytic volume, solid-angle membership, incidence, truth-table, provenance,
empty-result, and atomic-limit tests pass. `output_geometry_qualified` remains
false: complete output self-intersection/error propagation, binary32 publication,
hard responsiveness/resource envelopes, and scene integration are still open.
The disposable candidate path now has read-only Mesh-ID/Apply planning guards,
but no generalized command or modifier is exposed.

This plan advances the open roadmap requirement for a robust Boolean modifier
with union, intersection, and ordered difference. It builds on the implemented
box slice without widening that slice's advertised input contract. Its final
deliverable is a scene-aware modifier and its shared human/agent workflow,
followed by destructive Apply through the same evaluator. A pure geometry
prototype alone does not close the roadmap item.

## Existing implementation and the remaining gap

The current evidence is in [the box-kernel report](BOOLEAN_BOX_KERNEL_REPORT.md)
and [the overlapping-cube contract](NEXT_BOOLEAN_INTERSECTION_PLAN.md).
`boolean_axis_aligned_boxes` handles exactly eight-corner, six-outward-quad
axis-aligned solids. It constructs at most 27 rectangular cells, emits stitched
exposed quads, preserves face/material provenance, interpolates UV0 bilinearly,
and clears corner normals. `mesh.boolean_boxes` is a version-1 destructive scene
command with identity-transform, matching-material, and static-source guards.
The native panel and Python/CLI/MCP surfaces use that same command.

The new general kernel must address geometry that cannot use this arrangement:
rotated solids; triangles crossing arbitrary polygon faces; concave solids made
of locally convex faces; multiple intersection loops; disconnected results;
nested shells and cavities; and repeated evaluation with dependencies in a
modifier stack. The existing editable mesh validator does **not** prove absence
of distant surface self-intersections. Its local manifold and convex-face
checks cannot substitute for general solid-input qualification.

The current box implementation remains a separate stable contract. Its exact
coincident-plane support, topology counts, bilinear UV policy, allocator order,
diagnostics, and release fixtures must not silently change when a general
backend is introduced. The old disjoint command remains stable as well.

## Scope and explicit version boundary

The first general version accepts finite, strictly editable planar-convex face
meshes that together describe bounded orientable solids. A globally concave
solid is in scope; a concave individual polygon must be triangulated by an
explicit source operation before entering this version. Non-planar evaluated
faces require a separately specified deterministic bake/triangulation path.

Closed inputs may have disconnected solid components and properly nested
cavity shells. Bounded source-only containment qualification is implemented;
classification and qualification of constructed result shells remain in G3.
Open surfaces, inconsistent shell orientation, self-intersections, overlapping
shell interiors, and degenerate triangles reject. Initial transverse-surface
support rejects arbitrary coplanar area overlap, tangency, and intersections
that cannot be constructed within the declared precision budget. Those are
typed unsupported/ambiguous findings, not empty results. Box-only exact
coincident-plane behavior remains available through its existing API.

Union and intersection are geometrically commutative. Difference is ordered:
target minus operand. Provenance and material tie-breaking preserve target/tool
identity, so byte equality after swapping operands is not promised. Empty
results remain structured `invalid_argument` failures in this first version,
matching the current box-command safety contract. A future empty-mesh result
requires a new explicit lifecycle contract.

The general result is triangulated. Triangles fit the existing strict editable
face contract, avoid introducing concave output polygons, and make source
interpolation unambiguous. Coplanar dissolution into larger editable polygons
is optional later work with its own tests; it is not a prerequisite for a valid
solid result. New command/modifier names and exact schemas remain proposals
until the relevant implementation stage is reviewed.

## Invariants required from every accepted result

1. Every output vertex and face has a unique positive ID. Allocation is checked,
   target-local, monotonic, and deterministic from the target allocator; failed
   work consumes no persisted IDs.
2. Every triangle has distinct known corners, finite coordinates, non-zero area,
   valid per-corner attributes, and a source-surface provenance record. Unused
   vertices, duplicated triangles, zero-length edges, and T junctions reject.
3. Every undirected boundary edge has exactly two oppositely directed uses, and
   every vertex has one connected incident surface fan. The output has no
   boundary edge and no distant self-intersection.
4. Shell orientation follows occupied solid volume. An outer shell is outward;
   a cavity shell is inward. Requiring positive volume for every disconnected
   surface shell would reject a correct cavity. Shell containment and per-shell
   orientation must agree, and total occupied volume must be positive.
5. For finite validated inputs and accepted operations, geometric volume obeys
   `V(union) + V(intersection) = V(left) + V(right)` and
   `V(left difference right) + V(intersection) = V(left)` within the recorded
   construction/measurement budget. These are necessary checks, not substitutes
   for topology and set-membership checks.
6. Geometry predicates cannot be determined by source array order, hash-map
   iteration, allocator magnitude, or worker scheduling. Repeating an identical
   persisted input and option set produces byte-identical output/provenance.
7. Every output corner's UV derives from its source triangle independently.
   Source seams remain separate even where geometric vertices are welded.
   Missing UVs remain explicit. Cut surfaces use reversed operand geometry and
   corner order for difference. Corner normals are cleared in the first version.
8. Both source meshes remain byte-equivalent on success and failure. Scene
   previews are disposable; a failed commit preserves content/state digests,
   revision, history and redo, allocator watermarks, selections, and journal.
9. Exceeding a deterministic work limit, unsupported contact, or cancellation
   returns an explicit failure. No path silently drops a fragment, emits a
   partial result, snaps unrelated features, or falls back to concatenation.

## Proposed geometry pipeline

### 1. Prepare and qualify source solids

Run strict source validation before geometry work. Derive stable triangle
records from each face's persisted corner order, retaining operand, source face
ID, triangle index, source corner IDs, material slot, and original corner UVs.
Use the same fan diagonal convention as source rendering rather than silently
changing a non-affine UV quad's triangulation. The triangle record is internal;
it does not mutate or reserve source IDs.

Build deterministic AABB acceleration ordered by source identity on equal
spatial keys. Check self-intersection within each operand. Adjacent triangles
may share their prescribed source edge/vertex, but must still reject any
additional crossing or positive-area overlap; do not skip every adjacent pair
blindly. Build oriented shell adjacency and validate solid nesting separately
from mesh edge incidence.

### 2. Classify triangle pairs and build an intersection ledger

Use `f64` constructions with robust orientation predicates. The prerequisite
numerical spike must choose and license-review an adaptive/exact predicate
implementation and verify its supported toolchains. A filtered predicate may
fall back to exact signs; a large epsilon is not a substitute for an uncertain
sign. Exact predicates alone do not make inexact constructed coordinates safe.

Separate diagnostic outcomes: disjoint, transverse segment, source-prescribed
shared endpoint/edge, unsupported coplanar overlap, tangent contact, and
ill-conditioned construction. Retain both source support identities and
barycentric construction parameters for every endpoint. Canonical event keys
use source support identity first, not floating-point rounding alone.

Keep one shared ledger for a cut on an original edge, its incident source
triangles, and the opposite operand. All participants must see the same split
positions and order. Distinct events closer than the accepted resolution are
rejected unless they are proved to represent the same topological event.
Global distance-only welding can join unrelated surfaces and is prohibited.

### 3. Split each source triangle consistently

Project source triangles into a deterministic local 2D frame. Insert original
edges and ledger segments into a planar constraint graph; split every crossed
edge at every ledger event. Use deterministic constrained triangulation whose
degeneracy/tie rules are specified and tested. Original fan diagonals and
shared source-face boundaries must receive compatible splits on both sides.

Assert that the new fragments cover the source triangle exactly once within
the construction budget, without overlap or uncovered strips. Every fragment
corner retains barycentric provenance in the original source triangle. Stage
G2 can validate these graphs and fragments before any public Boolean result is
exposed.

### 4. Classify fragments against occupied solids

Select a point strictly inside each fragment and classify it against the
opposite solid. Use a deterministic robust ray-crossing implementation with
explicit edge/vertex hit handling and signed shell crossings, including cavity
orientation. An unresolved boundary sample is an ambiguity error. Testing a
centroid against the opposite AABB or accepting an approximate winding number
near an integer is insufficient.

Keep target-outside and operand-outside fragments for union; target-inside and
operand-inside fragments for intersection; target-outside plus **reversed**
operand-inside fragments for difference. With no surface intersections, use
validated shell containment to distinguish disjoint, nested, and cavity cases.

### 5. Stitch, attribute, and validate the candidate

Resolve equal event identities to shared geometric vertices, propagate common
edge segmentation, and emit triangles in stable provenance/fragment order.
Allocate IDs only in the disposable candidate. Preserve material-slot lineage;
initial scene integration can retain the existing matching-material guard until
an explicit slot-merging contract is implemented. Interpolate UVs barycentrically
from the original rendered source triangle, not from a bilinear box formula.
This interpolation distinction is versioned and documented.

Build an independent topology inventory from emitted records, check edge/fan
closure and shell containment/orientation, and detect output self-intersections.
Then run `Mesh::validate` as an additional safety check. Reject rather than
repairing by arbitrary shell flips or deleting tiny triangles. Publish the
result only after all checks pass.

## Numerical and work-budget decision

G0 must freeze a versioned numerical policy before G1 implementation. Record a
geometry scale based on operand extents, a construction-distance budget, a
coordinate-magnitude/representability check, and the supported minimum feature
size. Translation in exact arithmetic should not change topology; extreme
translations that lose source `f32` feature resolution must reject rather than
pretend to preserve it. Near-contact outcomes must be stable under recorded
perturbations and distinguish an unsupported case from malformed topology.

The following are initial engineering caps to measure and freeze in G0, not
current supported limits:

| work item | proposed cap | failure behavior to verify |
| --- | ---: | --- |
| source triangles per operand | 16,384 | reject before pair generation |
| candidate triangle pairs | 1,000,000 | explicit work-limit finding |
| distinct ledger endpoints | 262,144 | explicit work-limit finding |
| emitted fragments | 524,288 | reject before further allocation |
| candidate geometry bytes | 256 MiB | checked-accounting failure |
| subdivision depth per source triangle | 64 | explicit construction-limit finding |

These caps may be lowered after profiling; a change in accepted inputs must be
documented with the operation version. Counters are deterministic so the same
input does not succeed or fail according to machine speed. An external watchdog
also detects hangs, and cooperative cancellation allows a human or agent to
stop work, but elapsed time is not used to choose a different geometric answer.
Resource limits require checked arithmetic and tests immediately below, at,
and above each bound.

## Staged deliverables and acceptance gates

All combined stage checkboxes below are open. The diagnostic groundwork above
implements only part of G0/G1/G2. Checked sub-deliverables identify their narrower
implemented scope. File names marked "proposed" are implementation targets,
not existing evidence.

### G0 — Freeze numerical, solid, and dependency contracts

- [x] Record the adaptive predicate dependency and represented-source boundary
  in decision 0044; record implemented f64 event tolerance, support identity,
  deterministic limits, and future f32 output proposals in decision 0045.
- [x] Freeze a categorized fixture manifest with analytic targets and explicit
  implemented-versus-proposed numerical policies. This is a contract inventory,
  not evidence that all fixtures execute successfully.
- [x] Select pinned Spade CDT for bounded diagnostic fragments in decision 0046;
  retain licenses, observed Rust 1.88 compatibility, normalized coordinate and
  graph boundaries, deterministic insertion order, and weighted accounting.
- [ ] Add a reviewed decision record selecting predicate and triangulation
  dependencies or in-tree implementations, their license/toolchain evidence,
  exact-sign/construction boundary, deterministic tie rules, and work budgets.
- [ ] Freeze empty/contact/coplanar diagnostics and a fixture manifest with
  expected accepted/rejected categories. Keep box-v1 behavior separate.
- [ ] Define shell-containment/orientation semantics, attribute interpolation,
  provenance fields, target-local transform space, and scene dependency errors.
- [ ] Preserve canonical fixture files and independent analytic expectations.

Done means every later stage can use a fixed contract; it is not geometry
implementation or a closed roadmap checkbox.

### G1 — Qualification and intersection ledger

- [x] Extract attributed source fans, classify bounded cross-source pairs, and
  accelerate primitive AABB candidates with deterministic inclusive X sweeping.
- [x] Audit same-source contacts/crossings under separate limits and qualify
  bounded source shells with exact-predicate containment and alternating winding.
- [x] Construct guarded f64 transverse segments with support-based reuse,
  canonical-point barycentrics/UVs, and explicit ambiguity/resource rejection.
- [x] Add independent dyadic endpoint oracles and concave/genus-one source
  fixtures, plus negative overlap/contact and source-preservation regressions.
- [ ] Implement internal source triangulation, deterministic acceleration,
  self-intersection qualification, robust pair classification, and shared event
  ledger across the complete declared numerical/fixture scope. The implemented
  `boolean_general`, `boolean_solid`, and `boolean_intersection` modules cover
  narrower bounded slices.
- [ ] Add unit/integration tests for transverse pairs, prescribed adjacent
  source topology, duplicate support events, unsupported coplanar contact,
  tangent/near-contact, sparse IDs, extreme scales, and bounded resource errors.
- [ ] Emit test-only diagnostic ledger snapshots with source support identities
  so failures can be reproduced without a scene or native editor.

Done means the intersection topology is correct and replayable; there is no
public general Boolean command yet.

### G2 — Constrained fragments and triangle provenance

- [x] Implement a bounded diagnostic splitter that rebuilds source/event records,
  constructs a normalized constrained graph, retains canonical event points,
  and verifies local coverage, incidence, and constraint preservation.
- [x] Add focused production, independent analytic, and adversarial coverage for
  closed internal loops, multiple/nested loops, shared edges, source-fan
  segmentation, UV/material lineage, sparse IDs, replay, and exact limits.
- [x] Canonicalize private CDT insertion by symbolic vertex/edge identity and
  check all 720 node and 720 constraint orders plus endpoint reversals.
- [x] Add byte-identical fresh-process fragment replay and independent affine/
  finite-extreme-scale coverage checks for the bounded fixtures.
- [ ] Split source triangles using the shared ledger; verify complete,
  non-overlapping source coverage and identical segmentation on shared edges
  across the complete declared numerical/constraint scope. The bounded
  `boolean_fragments` implementation is narrower evidence.
- [ ] Validate deterministic constrained triangulation across record reorderings,
  repeated processes, broader event insertion permutations/degeneracies, and
  source ID sparsity.
- [ ] Add barycentric UV/provenance and reversal fixtures, including UV seams,
  non-affine source quads, missing UVs, and material boundaries across the
  remaining qualification matrix; source attribute and private reversal
  sub-fixtures now pass.
- [x] Add cooperative cancellation across source/event/fragment loops with
  deterministic checkpoint tests and unchanged source bytes.
- [ ] Qualify extreme/near-parallel frames, near-distinct events, and the
  complete checked-accounting boundary before closing G2. Weighted accounting
  is not peak process memory, and cancellation has no hard latency claim.

Done means a valid fragment arrangement exists. Unstitched fragments are not
returned as a successful solid result.

### G3 — Pure general-solid result

- [x] Add a bounded disposable f64 result prototype with fresh source-solid and
  fragment identity binding, guarded classification, operation truth tables,
  canonical event/source stitching, UV/material lineage, and deterministic
  graph output. No editable Mesh or IDs are published.
- [x] Check edge/fan closure and shell containment/orientation, with preallocation
  caps and represented-volume cancellation bounds. Keep
  `output_geometry_qualified` false until the remaining output checks pass.
- [x] Pass five focused API tests, two private sample regressions, eleven
  independent oracle tests, and five adversarial tests covering transverse,
  internal-loop, nested/cavity/island, disconnected, empty, provenance, budgets,
  immutable failures, and storage replay. See the
  [result report](GENERAL_BOOLEAN_RESULT_KERNEL_REPORT.md),
  [independent oracles](GENERAL_BOOLEAN_RESULT_ORACLE_REPORT.md), and
  [review](GENERAL_BOOLEAN_RESULT_REVIEW.md).
- [ ] Implement robust point-in-solid classification, operation truth tables,
  event-based stitching, deterministic IDs, and full output qualification
  across the complete declared numerical/contact scope. The bounded prototype
  is narrower evidence; interval propagation, geometric embedding/feature
  checks, binary32 publication, and responsive cancellation remain open.
- [ ] Support rotated transverse boxes, globally concave closed solids, nested
  shells/cavities, disconnected solids/results, and no-crossing containment.
- [ ] Pass independent incidence/fan, shell orientation, set-membership, analytic
  volume, determinism, attribute, failure-atomicity, and budget tests.
- [ ] Keep empty/ambiguous/unsupported cases explicit and retain every box and
  disjoint legacy regression.

The next bounded output slice now adds a source-bound represented-output audit
and disposable f32 candidate. It rebuilds the fresh result before checking
provenance, audits both f64 and rounded f32 topology/embedding/feature gaps,
and preflights an all-new target-local ID range before creating a candidate
`Mesh`. Independent output tests cover binary32 collisions, extrema, folded
contacts, self-intersecting closed graphs, actual operation candidates,
rounded cavities/disconnected components, tamper rejection, exact caps, and
fresh-process allocation replay. The candidate remains disposable with
`output_geometry_qualified: false`; this slice does not close G3.

The scene layer now has a read-only `Scene::general_boolean_preview` boundary.
It evaluates two existing object dependency branches at an explicit frame and
target, transforms the operand into target-local space, rejects malformed or
singular transforms, and reverses winding only for a future signed-determinant
policy. Its combined key includes both evaluated branches, sampled transforms,
ordered operation, operand identity, and a canonicalized dependency edge list.
The read-only scene helper validates object existence and rejects direct or
indirect cycles with deterministic path diagnostics. Its two explicit preview
roots now expand through a canonical transitive closure with duplicate-edge
normalization, so downstream dependency edits participate in cache identity;
full modifier reference resolution remains reserved for the future Boolean
modifier. The returned trace records target-then-operand IDs, branch keys, and
sampled transforms, and the canonical closure edges for auditable cache
invalidation. Focused coverage now verifies modifier-stack edits, animated
frame/key changes, transform changes, and stable edge traces do not reuse a
stale preview key. It returns the disposable
diagnostic result with no scene mutation or component-ID allocation. This is
preview/cache plumbing only: it does not add a Boolean modifier, publish a
Mesh, or relax the output qualification flags. A later scene modifier must use
the same dependency key and commit transaction after the numerical G3 gate is
complete.

Done means a pure kernel can return qualified general results for its declared
contact/numerical scope. It still does not close the modifier or agent workflow.

### G4 — Scene-aware Boolean modifier

- [ ] Introduce a scene evaluation context for cross-object references. Current
  `Object::evaluate_at` evaluates an object's own mesh/stack; it cannot silently
  resolve a referenced object without a scene. Preserve standalone APIs by
  returning an explicit missing-context error where necessary.
- [ ] Use stable operand `ObjectId` references and a validated dependency graph.
  Reject direct/indirect cycles, missing operands, and recursive evaluation;
  dependency resolution and diagnostics must be deterministic.
- [ ] Evaluate both operands at the same frame and evaluation target. Transform
  operand geometry into target-local space, reject singular transforms, and
  handle negative-determinant winding explicitly. Invalidate caches on changes
  to either object's mesh, stack, transform, animation, materials, or dependency.
- [ ] Add a versioned modifier and project-schema migration using the next
  schema at implementation time. Defaults must preserve old project behavior;
  old unsupported readers must reject rather than misinterpret the new data.
- [ ] Specify viewport/render enable flags, modifier ordering, operand deletion,
  duplication, undo, save/reopen, and tool visibility. Do not implicitly change
  the operand's hidden/render state while merely evaluating a target modifier.
- [ ] Ensure evaluation failures preserve the source stack and committed scene;
  show the existing modifier error mechanism rather than a partial result.

Done means a robust general Boolean is usable non-destructively through scene
evaluation. Source shape keys and animation are never overwritten by derived
topology. Any unsupported animated/evaluated input remains an explicit guard.

### G5 — Human and agent surfaces

- [ ] Add versioned shared command descriptors for modifier creation/settings,
  discovery/JSON schemas, generated Python sync/async methods, CLI, and MCP.
  New contracts are generated from the registry; generated files are not
  hand-maintained copies of geometric semantics.
- [ ] Add native operation/operand controls with disposable preview,
  Apply/Reset/Cancel, accessible names, keyboard focus, explicit unsupported
  feedback, cancellation, and operation-order visibility.
- [ ] Prove dry-run, stale revision/project, native `ui_busy`, preview/commit,
  undo/redo, save/reopen, command-log export/replay, and normalized transport
  parity. Readers and dry-runs remain safe during human drafts.
- [ ] Run real OS pointer/keyboard workflows and actual reader acceptance on
  the final binary when claiming human/accessibility readiness; synthetic egui
  tests alone do not close those gates.

Done means users and agents can operate the same versioned feature. Command
parity does not establish general geometry qualification by itself.

### G6 — Destructive Apply and lifecycle

- [ ] Route modifier Apply and any new direct general command through the same
  qualified kernel. Specify whether a direct operation removes or keeps the
  tool; do not inherit this implicitly from box-v1.
- [ ] Make retained target IDs, fresh component IDs, material remapping,
  selection-set pruning, active selection, shape-key restrictions, animation,
  and dependency cleanup explicit and atomic.
- [ ] Prove failed Apply preserves the modifier stack, operands, history/redo,
  allocators, saved state, digests, and journal; successful Apply is one undo
  transaction and replays identically.

Done means the original "modifier first; direct apply later" roadmap contract
has the required destructive workflow without a second geometry implementation.

### G7 — Qualification and release decision

- [ ] Extend the seeded campaign with general pair/fragment/dependency families
  and minimized replayable regressions for every failure.
- [ ] Add coverage-guided corpus exploration, shrinking, and supported sanitizer
  runs. Record coverage/corpus growth separately from seeded execution counts.
- [ ] Complete the ten-minute and four-hour-per-family stages and reference plus
  lower-resource-host runs in [the fuzz plan](NEXT_BOOLEAN_FUZZ_PLAN.md).
- [ ] Measure preview/Apply/cancel responsiveness on declared general-solid
  fixtures and record unsupported limits; a fast box case is insufficient.
- [ ] Bind feature, native, performance, transport, file-compatibility, and
  package evidence to exact final source/binary hashes before a release decision.

Done requires evidence for the entire declared feature scope and every release
gate. The plan itself, a smoke run, or a successful rotated-box example is not
a generalized-Boolean or public-alpha qualification.

## Independent verification matrix

| fixture family | oracle and required evidence |
| --- | --- |
| Canonical box fixture | Preserve box-v1 bounds, counts, attributes and volume; general backend compared geometrically only when its contact contract accepts the input |
| Rotated boxes/tetrahedra | Independently generated convex polyhedron intersection volumes, transform-equivariant set membership, closed incidence, both difference orders |
| Closed concave solids | Construct fixtures as unions of disjoint analytic cells; sample set membership away from boundaries and compare exact cell-volume identities |
| Multiple cut loops | Fragment graph coverage, shared-edge segmentation, loop component count, no T junction, manifold vertex fans |
| Nested and disconnected shells | Independent containment tree, outer/cavity winding signs, occupied volume, disconnected component and cavity counts |
| UV/material seams | Source-triangle barycentric corner oracle, source lineage coverage, reversed tool cuts, source slot/scene material mapping, cleared normals |
| Sparse/reordered IDs | No indexing assumptions; repeat identical persisted inputs byte-for-byte; separate tests for storage reorderings that do not alter source triangulation |
| Perturbations/contact | Accepted transverse cases remain stable within the promised range; boundary/ambiguous cases return the documented structured finding |
| Self-intersection | Non-adjacent crossings and adjacent-pair extra overlap reject before public use; locally manifold topology alone cannot pass |
| Resource/numeric limits | Bounded deterministic error at every cap, no panic, no partial output, finite returned data, no unintended ID allocation |
| Scene dependency graph | Missing/cyclic/deleted/duplicated operands; same-frame evaluation; cache invalidation; save/reopen and journal replay |
| Human/agent conflict | Native draft plus real transport dry-run/commit guard, recovery from stale revision, ordered operation, preview cancellation and one-step history |

Oracles derive facts from persisted raw vertices, loops, attributes, and scene
state rather than calling the production Boolean validator as their only
authority. Differential comparison with a second CSG library is useful evidence
when versions and tolerances are fixed, but disagreements must be triaged
against analytic/topological facts instead of declaring either library correct.

## Safe parallel work and integration ownership

After G0, three concurrent lanes can be productive without shared-file edits:

| lane | owned work | dependency boundary |
| --- | --- | --- |
| Geometry | Source qualification, predicates/ledger, splitting/classification/stitching, focused core tests | Publishes a frozen internal result/provenance contract at each stage |
| Independent verification | Canonical fixtures, raw-record oracles, perturbation/property/corpus runners, regression minimization | Consumes the geometry contract; never weakens expected facts to match current output |
| Scene/human-agent | Evaluation context/dependency graph, modifier lifecycle, native controls, transport/file tests | Can prototype context/guards early, but enables public general operations only after G3 evidence |

The integrating lane owns shared command definitions, project schemas,
generated APIs, roadmap/release records, final full-workspace checks, and final
binary/package hashes. Only one lane mutates those shared records at a time.
Proposed module/test names can be agreed at dispatch; this plan does not
authorize overlapping edits to the existing source snapshot.
