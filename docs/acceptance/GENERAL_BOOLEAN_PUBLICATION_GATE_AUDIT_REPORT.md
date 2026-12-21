# General Boolean publication and mutation gate audit

Status: diagnostic-only. This audit does not certify arbitrary CSG geometry,
publish a candidate, or mutate a scene.

The focused audit exercises all three result operations (union, intersection,
and difference) with the same bounded intersecting-tetrahedron fixture used by
the qualification matrix. For each operation it builds the source/contact,
construction, represented-output, Apply-plan, and detailed qualification
artifacts, then verifies:

- the evidence matrix is complete but not fully qualified;
- at least one predicate, construction, contact, or output qualification
  domain remains open;
- publication and mutation remain false;
- the scene-bound Apply preview remains diagnostic-only and `can_apply` is false;
- preview revalidation reports `would_mutate: false`.

The second test enumerates all **16** combinations of the four transaction gate
bits (`propagated_error_certified`, `output_geometry_qualified`,
`scene_dependency_qualified`, and `transactional_apply_ready`). Every
combination leaves the runtime byte-for-byte equivalent. Fifteen combinations
are refused with `QualificationGateClosed`; the all-true combination reaches
the explicit `MutationUnavailable` boundary because the public plan cannot
enable mutation. No gate combination changes a scene, allocator, selection, or
history.

Implementation and focused evidence:

- `crates/ezee-core/tests/boolean_publication_gate_audit.rs`
- two focused Rust tests; publication and mutation remain disabled.

