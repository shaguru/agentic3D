# General Boolean publication plan boundary

Prepared: 2026-11-05. Status: **read-only disposable preflight**.

`general_boolean_mesh_publication_plan` rebuilds a fresh f64 generalized
Boolean result and represented-output audit from immutable source meshes. It
binds source mesh digests, the source component-ID watermark, result and audit
digests, planned vertex/face counts, the checked planned watermark, and the
weighted geometry budget. The plan performs arithmetic ID-range preflight but
does not allocate IDs, construct a `Mesh`, mutate either source, or publish a
candidate.

`GeneralBooleanMeshPublicationPlan::validate` rechecks source bytes and the
source watermark immediately before a future transaction. Source or watermark
drift is rejected deterministically. A stable plan still returns a
diagnostic-only refusal because `propagated_error_certified` and
`output_geometry_qualified` remain false and `can_publish` is false. This
boundary therefore cannot be used as a public modifier or Apply operation.

Focused coverage builds a real tetrahedral difference plan, checks fresh audit
and digest fields, verifies source-byte immutability, and independently
rejects source and allocator drift. The publication plan is evidence for a
future atomic scene transaction, not a publication certificate.
