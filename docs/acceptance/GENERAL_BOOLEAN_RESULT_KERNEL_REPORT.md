# Disposable f64 Boolean result prototype

Prepared: 2026-11-04. Status: **bounded G3 diagnostic prototype; full G3 and
publishable output qualification remain open**.

## Implemented boundary

`general_boolean_result(left, right, operation, limits)` accepts immutable
source meshes and returns a disposable f64 graph. The cancellation variant
accepts an `AtomicBool` and checks it between major phases and before returning.
Neither entry point constructs an editable `Mesh`, allocates component IDs,
mutates a scene, or exposes a native/Python/CLI/MCP command or modifier.

The constructor freshly qualifies both source solids, rebuilds the source and
fragment ledgers, and compares their attributed triangle digests. It does not
accept caller-supplied qualification records. Unsupported contact and source
failures are encountered before interpreting an empty operation result.

Each fragment has an original-source barycentric sample. Classification checks
separation from the opposite surface before using bounded deterministic
exact-predicate ray parity. Edge/vertex ray hits retry; unresolved samples reject.
An uncertainty-expanded triangle AABB plus guarded supporting-plane test refuses
possible near-surface samples independently of the projected nearest-point
calculation. The latter also refuses ill-conditioned Gram systems, expands its
simplex region by a condition-aware allowance, and subtracts a distance-error
allowance. These are conservative prototype guards, not a certified interval
proof for arbitrary coordinates. The two private near-plane/sliver regressions
require a failure before any ray tests, including when the represented plane
predicate is exactly nonzero.

The operation truth tables retain outside fragments for union, inside fragments
for intersection, and left-outside plus right-inside fragments for difference.
Retained right fragments reverse their geometry and UV corner order for
difference. Materials and face/fan/fragment provenance remain attached to each
triangle. UV seams stay per corner; geometric stitching uses typed identity.

Source corners use `(operand, component ID)` identity; event vertices use shared
event IDs. A canonical identity mapping to inconsistent coordinates is an error.
No coordinate-distance welding or arbitrary repair is performed. Ordered maps
and upstream canonical fragment order determine result serialization.

## Checks and resource boundaries

The result checks distinct nondegenerate triangles, opposite paired edge uses,
one connected closed fan per vertex, no unused vertices, and edge-connected
shell components. It rebuilds containment, requires strict parent/depth chains,
and checks outward outer shells, inward cavities, and outward depth-two islands.
Total occupied volume must be positive and separated from measurement error.

Shell volume uses translated coordinates, TwoDiff subtraction residuals, all six
absolute determinant-product terms, and accumulated arithmetic allowances.
This bounds measurement of the represented f64 graph; it does not certify
deviation from ideal mathematical CSG or binary32 quantization.

Independent deterministic caps cover fragment classifications, sample/triangle
tests, ray/triangle tests, retry directions per sample, output vertices/triangles,
topology work, shell containment tests, and weighted geometry bytes. Ordered
shell-pair counts and matrix entry products are checked before quadratic matrix
allocation. Upstream source/event/fragment stages retain their own separate
limits. Weighted scratch allowances are not measured process RSS or a hard
allocator budget.

Both sources remain immutable on accepted results and all refusals. Empty
intersection or consumed difference returns an explicit `invalid_argument`
error identifying an empty result, consistent with the current empty-result
lifecycle policy. Cancellation drops all disposable work and returns no graph;
polling inside long G0/G1/G2/result loops remains open.

## Focused evidence

- Five result API tests: analytic tetra volumes/truth tables, deterministic
  immutable inputs, pre-cancel, triangle cap refusal, and empty/contact policy.
- Two private classification regressions: near-parallel sliver and represented
  nonzero-plane-sign sample within construction uncertainty.
- Eleven [independent oracle tests](GENERAL_BOOLEAN_RESULT_ORACLE_REPORT.md):
  five controls and six production-result tests, with 20 accepted operation
  results and three expected empty failures. Independent volume, solid-angle
  membership, edge incidence/components, and analytic fragment decisions cover
  transverse, detached-loop, nested, disconnected, cavity, and island cases.
- Five [adversarial review tests](GENERAL_BOOLEAN_RESULT_REVIEW.md): independent
  half-space volumes, reversed UV/material provenance, operand-scoped IDs,
  cavity winding, empty/cancel/budget failures, and storage-reordering bytes.
- Additional G2 evidence: fresh-process byte replay, 24 dyadic scale/translation/
  oblique coverage configurations, finite extreme-coordinate acceptance/refusal,
  and all 720 node and 720 reversed-constraint insertion permutations.

Frozen-source workspace integration passes **736 Rust tests, zero failures,
15 ignored across 78 suites**, plus formatting, workspace compilation checks,
and strict workspace Clippy. Source and all Rust-file hashes remain unchanged
after every validation stage. Evidence is recorded separately in
`artifacts/validation-g3-result-20261104.json`.
Earlier G2 release/package evidence continues to identify its earlier source.

## Remaining gates

`closed_topology_checked` and `shell_containment_checked` describe completed
prototype checks. `complete` means this bounded diagnostic construction
finished. **`output_geometry_qualified` remains false for every result**.

G3 still requires independent general output-surface intersection and feature
separation checks, rigorous propagated construction/classification intervals,
broader numerical and operation permutation campaigns, binary32 finite/feature/
merge budgets and round trips, editable `Mesh` validation, and an atomic ID
allocation contract. This prototype does not claim arbitrary-mesh CSG support.

G4 and later stages require target-local transforms, dependency cycles and
invalidation, modifier evaluation/cache lifecycle, preview/Apply parity, scene
failure atomicity, and matching public human/agent surfaces. Sustained fuzz,
sanitizer, measured resource, native reader, expert, performance, support, and
public-alpha gates remain independent open requirements. See the
[implementation plan](GENERALIZED_BOOLEAN_IMPLEMENTATION_PLAN.md).
