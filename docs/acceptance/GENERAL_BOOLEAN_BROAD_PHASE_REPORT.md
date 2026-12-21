# Deterministic general Boolean broad phase

Date: 2026-11-04. Status: implemented diagnostic acceleration; general CSG
and combined G0/G1 qualification remain open.

`general_boolean_ledger` now builds cross-source candidates with an inclusive
X-axis sweep. Starts and ends use total floating-point ordering with source
and triangle identities as deterministic ties. Active intervals are removed
only when their maximum is strictly below the new minimum minus the ledger
tolerance. Each cross-source active pair reaches at most one full AABB test.
The retained candidates are sorted by `(left_triangle, right_triangle)` before
pair classification. Source geometry and component allocators are untouched.

`max_aabb_tests` now bounds actual full primitive AABB tests after the sweep.
`max_candidate_pairs` independently bounds retained overlapping AABBs. Source
triangle caps bound sorting and active-set storage. Fully overlapping X ranges
can still require quadratic primitive work; exceeding either cap is an error,
with no partial successful ledger.

The independent `boolean_broad_phase.rs` suite has three tests:

- A raw-record Cartesian oracle matches every candidate and charged X-overlap
  count over 64 rotations, inclusive boundary ties, and reordered storage.
- Two sources with 1,536 triangles each require fewer than 20,000 full tests,
  rather than more than 2.3 million Cartesian combinations.
- Exact test/candidate budgets pass; cap-minus-one rejects atomically. A
  separate fixture charges work even when no full AABB candidate survives.

The source self-intersection audit retains its separate all-unordered-pairs
budget and traversal. This optimization does not alter that audit or implement
fragment splitting, stitching, or Boolean mesh output. Its measurements count
algorithmic work; they do not establish interactive performance or a release
gate. Final integrated test evidence is recorded separately.
