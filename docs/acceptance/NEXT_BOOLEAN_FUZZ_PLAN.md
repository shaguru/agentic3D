# Next milestone: Boolean coverage and sustained malformed-input fuzzing

**Prepared:** 2026-11-01  
**Updated:** 2026-11-04  
**Status:** disjoint and axis-aligned box Boolean production coverage and bounded seeded campaign
tooling are implemented; generalized Boolean and sustained-fuzzing release
gates remain open.

## Executable campaign tooling — 2026-11-04

`tools/run_robustness_campaign.py` builds the dedicated
`crates/ezee-core/tests/robustness_campaign.rs` test executable and runs four
bounded families: attributed raw-mesh mutations, malformed command bytes,
disjoint/contact/overlap Boolean pairs, and failed command batches. The last
family verifies serialized state, digest, journal, undo/redo availability,
allocator behavior on a clean retry, and a real redo branch. Boolean successes
are checked against independent polygon-edge incidence and signed-volume
calculations. The pair family exercises both the stable disjoint-union API
and the bounded axis-aligned box API. For the latter, union, intersection, and
both ordered differences are compared with analytic AABB volume identities;
UV/provenance coverage, cleared normals, empty-result errors, and contact
rejections are asserted. This does not qualify arbitrary polygon CSG.

The generator uses specified SplitMix64 arithmetic, explicit `u64` seeds,
1–4096 cases per batch, and a 64 KiB serialized input bound. Each case runs
twice in one process; every batch is then replayed in a second process. Input
and outcome BLAKE3 witnesses, candidate-source and test-executable SHA-256
identities, Rust/Python/host/build metadata, timings, process memory observations,
logs, findings, and exact failing generated inputs are retained. Reports are
checkpointed after each process and replay. A changed source/executable,
timeout, observed memory-ceiling breach, malformed report, panic, failed
property, or differing replay prevents a passing campaign result. The runner
never overwrites an existing evidence directory.

Smoke run (one batch per family):

```powershell
python tools/run_robustness_campaign.py --cases 128 --seed 0x5eed20261104 --output artifacts/robustness-campaign-smoke-20261104
```

Ten-minute exploration per family, using a new evidence directory:

```powershell
python tools/run_robustness_campaign.py --cases 256 --seconds-per-family 600 --batch-timeout 60 --memory-mib 512 --output artifacts/robustness-campaign-ten-minute-20261104
```

`--seconds-per-family 14400` requests the four-hour duration per family.
The duration includes replay and process overhead. `--max-batches` bounds the
number of batches; exhausting it before the requested duration is a finding.
The counts refer to family/batch-seed/case-index coordinates; equal generated
inputs can recur. Each scheduled case is evaluated four times including replay.
Per-family execution durations and counts are recorded separately from build
time. Windows peak working set (or Linux high-water RSS) is sampled; this is
an observed process memory ceiling, not an allocator/address-space hard cap.
Unknown memory observations stay explicit.

This is a deterministic seeded property runner, not a coverage-guided
LibFuzzer/AFL harness. Coverage, corpus growth, sanitizers, automatic shrinking,
lower-resource-host qualification, and independent review remain outstanding.
Even a clean long run keeps `boolean_coverage`,
`sustained_fuzzing_verified`, and `public_alpha_gates_complete` false. A smoke
result must never be substituted for the sustained-run checklist below.

Validation commands:

```powershell
cargo test -p ezee-core --test robustness_campaign
python -m unittest tools/test_robustness_campaign.py -v
```

Read-only terminal-evidence verification is available through `--verify`.
Current-candidate mode requires recorded source/executable identities to match
current files, and fails closed on incomplete, altered or missing evidence.
Use `--require-families` and `--require-seconds` to demand a specific acceptance
scope. It verifies all per-process schemas, seeds, counts, hashes, logs and
replays, requested durations and explicit false release-gate flags; it never
builds, dispatches tests, rewrites artifacts or promotes a gate.

Verification rejects explicitly supplied run-only options such as `--families`
and `--seconds-per-family`; use `--require-families` and `--require-seconds`
to request audit coverage. Run defaults are applied only after mode dispatch.
The strict JSON reader also rejects exponent overflow (`1e999` / `-1e999`)
in any metadata, in addition to `NaN` and `Infinity` literals.

For the preserved ten-minute Boolean capture, explicitly select historical
evidence and its known checksum:

```powershell
python tools/run_robustness_campaign.py --verify artifacts/robustness-boxes-ten-minute-fixed-20261104/campaign.json --historical --require-families boolean_pair --require-seconds 600 --expected-report-sha256 7e730f6b59373090fc5d844cf7f43f2488ab83ecac798ceed579b54db2614c2d
```

This passes as historical evidence. The verifier reports the current source
mismatch after its own tooling update, so this command makes no claim about a
later checkout. All 36 focused runner/verifier tests pass; negative coverage
includes missing/tampered files, replay mismatch, insufficient duration, stale
source/executable identities and unsupported gate promotion. The original
artifact remains immutable.

### Completed Boolean-pair ten-minute run

The corrected terminal capture at
`artifacts/robustness-boxes-ten-minute-fixed-20261104/campaign.json` passes
**74 batches / 18,944 scheduled cases / 75,776 evaluations** in **602.234 s**
of Boolean-family time (**602.813 s** including build). All 148 independent
process batch reports and their logs were rechecked against recorded hashes;
every replay matched, the candidate and executable remained stable, and there
were zero findings. Maximum observed process peak working set was
**10,940,416 bytes**. Report SHA-256:
`7e730f6b59373090fc5d844cf7f43f2488ab83ecac798ceed579b54db2614c2d`.

This closes the specific ten-minute Boolean-pair capture. The raw-mesh,
command-wire and command-atomicity families still have smoke evidence only;
the all-family nightly checklist, four-hour runs, lower-resource-host checks,
sanitizers, coverage/corpus-growth measurement and independent release review
remain open. The earlier failed tooling artifact is preserved. See
[`SEEDED_ROBUSTNESS_CAMPAIGN_REPORT.md`](SEEDED_ROBUSTNESS_CAMPAIGN_REPORT.md)
for the checkpoint-race fix and full evidence boundary.

This plan records the smallest useful Boolean milestone and the testing needed
to make it safe for humans, the Rust core, the CLI, Python, MCP, and native
agents. It deliberately keeps Boolean implementation separate from global mesh
repair and from native-input acceptance.

## Current baseline and boundary

The editable kernel currently stores polygon faces with stable object-local
`ComponentId` values, UV0 corner data, optional corner normals, material slots,
and a monotonic component allocator. `Mesh::validate` enforces finite positions,
unique IDs, valid face references, planar convex polygons, UV/corner attribute
shape, manifold/winding rules, and allocator bounds. `Mesh::validate_renderable`
relaxes source planarity for evaluated deformation output. Mesh operations return
`TopologyChange` lineage and build disposable candidates before replacing the
source. Scene commands clone a transaction candidate, apply all commands, prune
derived selections, validate, compute digests, and commit history/journal only
after success.

Existing topology evidence is strong but bounded:

- `crates/ezee-core/tests/topology_invariants.rs` sweeps cubes, sparse/reordered
  IDs, UVs, normals, sizes, face/edge/vertex operations, winding, Euler and
  boundary counts.
- `crates/ezee-core/tests/topology_fuzz_invariants.rs` is a deterministic fixed
  seed explorer: 24 seeds × 12 mixed edits, six edit families, persisted replay
  checkpoints, allocator-exhaustion rollback, and 16 failed Scene batches.
- `crates/ezee-core/tests/topology_edit.rs` and `workflows.rs` cover malformed
  boundary inputs, non-manifold and self-intersecting fixtures, atomic failures,
  allocator exhaustion, previews, history, save/reopen, and journal replay.
- `mesh.boolean_union_disjoint` and the shared mesh-level disjoint union API
  now have core/CLI/Python/MCP/native-panel coverage. The opt-in campaign above
  varies seeds and records process replay evidence. There is no dedicated
  `cargo-fuzz` target, coverage-guided corpus, or sustained-fuzz qualification.

These tests cover the disjoint Boolean boundary. They do not prove generalized
Boolean support, global self-intersection safety, or sustained fuzzing. Keep
the generalized Boolean and sustained-fuzzing release gates false until the
complete acceptance plan has evidence.

## Boolean MVP contract to decide before coding

Record these decisions in a focused design/decision note before adding the
command. The conservative defaults below keep the first implementation
reviewable and prevent silent data loss.

- [ ] **Inputs:** two explicit source objects, each a finite, closed, orientable,
  consistently wound manifold solid. Reject missing objects, empty meshes,
  boundaries, non-manifold edges, self-intersections, zero-area faces, and
  unsupported disconnected components unless the result contract explicitly
  accepts multiple components.
- [ ] **Operations:** `union`, `intersection`, and `difference` with explicit
  operand order. Define empty-result behavior as a typed error or an empty
  object before implementation; do not encode it as an arbitrary deleted
  object.
- [ ] **Contact policy:** initially reject coplanar overlap, tangent contact,
  coincident surfaces, near-zero intersection segments, and ambiguous
  tolerance cases. A later milestone may support these with a separately
  versioned contract.
- [ ] **Numerics:** perform predicates and clipping in `f64`, derive a bounded
  tolerance from input extents, reject non-finite or ill-conditioned scales,
  and record the effective tolerance in diagnostics/results. Never use an
  unbounded epsilon that changes with allocator IDs.
- [ ] **Output topology:** split faces at intersections, classify fragments,
  discard outside/inside fragments according to the operation, stitch cut
  contours, weld only within the declared tolerance, and finish with strict
  editable-mesh validation. Output must have no duplicate IDs, zero-area faces,
  dangling edges, inconsistent winding, or orphan vertices.
- [ ] **Orientation and volume:** preserve outward winding on every closed
  output component. Difference must reverse the tool-facing cut surface as
  needed. Report signed volume and component/boundary counts for review.
- [ ] **Attributes:** define a source-face provenance policy. The safe MVP is
  fresh IDs, deterministic provenance fields in the result, copied material
  slots only where unambiguous, regenerated or cleared UV0 on cut faces, and
  cleared stale corner normals. Do not claim seamless UVs or normal continuity.
- [ ] **Animation and modifiers:** reject source shape keys and unapplied
  topology-changing stacks in MVP, or explicitly bake evaluated inputs before
  the Boolean. Document whether object transforms are baked or evaluated in
  object-local space. Never leave shape-key targets silently mismatched.
- [ ] **Object lifecycle:** choose whether the result replaces the target,
  creates a new object, or preserves both operands. Expose `keep_tool` only if
  its selection, material, animation, and undo semantics are specified.
- [ ] **Determinism:** canonicalize operand order only for commutative
  operations, sort intersection events and fragments by geometric/provenance
  keys, allocate IDs in a documented order, and require byte-identical output
  after save/reopen and journal replay.

## Proposed API and parity checklist

The exact names require a design decision, but the following surface is the
recommended shape because it matches the existing generated command architecture.

- [ ] Add a versioned `mesh.boolean` command descriptor in the single
  `define_commands!` source. Candidate fields: `object_id`, `tool_object_id`,
  `operation`, `tolerance` (optional bounded number), and an explicit lifecycle
  option such as `keep_tool`.
- [ ] Add a typed core result (for example `BooleanApplied`) containing the
  operation, target/tool IDs, created/removed object IDs, output component
  counts, signed volumes, effective tolerance, and deterministic provenance.
- [ ] Implement a public Mesh/Object kernel entry point that does not mutate
  the source until a complete candidate has passed validation. Return a normal
  `TopologyChange` or a Boolean-specific lineage structure; never invent
  lineage for discarded faces.
- [ ] Route Scene application through the same candidate/rollback path used by
  existing topology commands. Failed Boolean commands must leave serialized
  scene content, digest, revision, undo/redo availability, allocation
  watermarks, and command journal byte-equivalent to the preflight state.
- [ ] Expose the generated command through JSON/Serde schemas, command
  discovery, CLI `run`, Python typed and async clients, MCP `ezee_execute`, and
  native operation-panel preview/apply/cancel. Do not hand-edit generated
  Python files; regenerate and verify the registry.
- [ ] Define `dry_run` behavior: predicted result and IDs are returned, but no
  revision, selection, allocator, history, journal, or saved file changes.
- [ ] Define stale project/revision and native `ui_busy` behavior using the
  existing guards. Reads and dry-runs remain available during a native draft.
- [ ] Add save/reopen, undo/redo, command-log export, and replay parity. A
  replayed Boolean must produce the same canonical digest and state digest.
- [ ] Add normalized core/JSON-RPC/CLI/Python/MCP comparison fixtures. Compare
  result data, error codes, changed IDs, counts, digests, and journal entries;
  ignore transport-specific envelope fields only.

## Canonical Boolean fixture matrix

Every accepted fixture must run through the core API and at least one complete
command/agent path. Keep source files and expected reports immutable under an
artifact directory named with the candidate and seed.

- [ ] Two axis-aligned overlapping cubes: union, intersection, both ordered
  differences; compare analytic volume and boundary count.
- [ ] Translated and rotated boxes with transverse intersections; compare
  transform-equivariant topology and signed volume.
- [ ] Nested solids with no surface crossing; specify whether union returns the
  outer shell, intersection returns the inner shell, and difference returns a
  cavity. Reject or support this case explicitly.
- [ ] Disjoint solids; specify multi-component union or return a typed
  unsupported/disjoint result.
- [ ] Cylinder/box and inset/extruded concave source fixtures, after documenting
  whether concave but manifold inputs are in MVP scope.
- [ ] Sparse, high, and reordered component IDs with UV0, material slots, and
  corner normals. Verify no array-index assumptions.
- [ ] Near-contact, coplanar, coincident, tangent, zero-scale, extreme-scale,
  and non-finite numeric fixtures. Each must produce a stable structured error
  or a validated result within the declared tolerance.
- [ ] Shape-key and modifier-stack fixtures. Verify the documented rejection or
  explicit bake path; prove that no target IDs or evaluated attributes are
  silently corrupted.
- [ ] Object lifecycle fixtures for `keep_tool`/replace/new-object behavior,
  selections, named selection sets, materials, hidden state, and undo branches.

## Independent invariant oracle

Do not make the production Boolean validator its own oracle. Add a test-only
oracle that derives facts directly from persisted vertices and polygon loops.

- [ ] Build edge incidence, face adjacency, vertex fans, boundary loops, and
  component membership from face records in stored order.
- [ ] Check unique positive vertex/face IDs, allocator high-water mark, finite
  coordinates, face reference closure, distinct corners, non-zero triangle
  areas, and finite UV/normal data.
- [ ] For closed outputs, require every undirected edge to have exactly two
  oppositely wound uses, connected vertex fans, zero boundary edges, and
  consistently outward signed volume per component. For open/empty results,
  apply the explicit result contract instead of assuming Euler characteristic 2.
- [ ] Compute analytic volume for axis-aligned fixtures and divergence volume for
  general polygonal outputs. Check union/intersection/difference volume
  identities within the declared tolerance.
- [ ] Verify source-face provenance covers every output face exactly once or
  records a deliberate generated-cut category. No output face may reference a
  retired source ID as if it were still live.
- [ ] Verify canonical serialization, digest, and state digest are identical
  across repeated runs, reversed input ordering where permitted, save/reopen,
  and command-log replay.
- [ ] Compare independent triangle extraction with renderable output and ensure
  no generated output causes a panic, NaN, infinite loop, or unbounded growth.

## Malformed-input and property-based fuzzing plan

### Fuzz target families

- [ ] **Wire/schema target:** mutate JSON-RPC packets, command names, tagged
  arguments, unknown fields, duplicate fields, wrong scalar/array/object types,
  missing required values, oversized strings/arrays, invalid UTF-8 transport,
  and nested depth. Assert bounded parse time, structured errors, and no panic.
- [ ] **Raw mesh target:** mutate serialized `Mesh` and `Scene` values: missing
  references, duplicate/zero IDs, allocator underflow/overflow, malformed UV and
  corner-normal maps, non-finite numeric encodings, degenerate/concave/nonplanar
  faces, non-manifold edges, disconnected fans, invalid materials, shape keys,
  modifiers, schema versions, and selection sets. `serde` may reject these;
  accepted values must validate before editing/rendering.
- [ ] **Command target:** generate valid and invalid command sequences from the
  current object/component IDs. Include stale IDs after topology edits, duplicate
  targets, extreme finite values, NaN/infinity at direct Rust boundaries,
  allocator exhaustion, failed prefixes followed by valid commands, undo/redo
  branches, dry runs, and save/reopen boundaries.
- [ ] **Boolean pair target:** generate two bounded manifold fixtures with
  translations, rotations, scales, sparse IDs, operand ordering, and operation
  selection. Bias toward intersection, near-contact, coplanar, nested, and
  disjoint cases because those are the numerical boundary classes.
- [ ] **API differential target:** send the same normalized command to core,
  JSON-RPC, CLI, Python, and MCP. Compare success/error class, result payload,
  final digest, state digest, and journal behavior.

### Generator and shrinker rules

- [ ] Start with a deterministic in-tree generator using explicit seeds and a
  small integer RNG, matching `topology_fuzz_invariants.rs`; persist every
  failing seed and normalized input.
- [ ] Add a separate `cargo-fuzz`/LibFuzzer harness or an equivalent approved
  property-testing harness. Keep fuzz targets outside normal package contents
  and avoid making release builds depend on fuzz-only tooling.
- [ ] Seed the corpus with valid cubes, cylinders, planes, sparse/reordered
  meshes, UV/material/normal variants, existing malformed fixtures, command
  logs, and prior minimized failures.
- [ ] Shrink in this order: command count, object count, face count, vertex
  count, attribute maps, numeric magnitude, then operation parameters. Preserve
  the failure class and exact error/panic signature.
- [ ] Cap input bytes, mesh vertices/faces, command count, Boolean fragments,
  recursion depth, wall-clock time, and memory. A timeout or resource failure is
  a fuzz finding, not a silently skipped case.
- [ ] Run each minimized reproducer in a normal deterministic regression test
  before deleting or rotating a corpus entry. Record toolchain, OS, seed,
  candidate hash, and feature flags.

### Required safety assertions for every target

- [ ] No panic, abort, data race, deadlock, or unbounded allocation.
- [ ] Every accepted mesh/scene validates before it is used by a later command.
- [ ] Every rejected command/input returns a stable `EzeeError`/protocol error
  class and leaves content, digest, revision, history, allocation state, and
  journal unchanged.
- [ ] Every successful Boolean result validates strictly and obeys the
  operation's component/boundary/volume contract.
- [ ] Repeating the same seed and input produces byte-identical result,
  diagnostics, digest, and state digest.
- [ ] A failed prefix in a batch cannot consume IDs, clear redo, append journal
  entries, mutate selection, or alter the next successful allocation.

## Sustained-run and acceptance evidence

- [ ] **PR smoke:** deterministic seeds and all canonical fixtures complete with
  zero failures; run the malformed wire and raw-mesh corpus at a bounded small
  budget. Preserve stdout, seed list, and candidate hash.
- [ ] **Nightly soak:** run all targets for at least 10 minutes per target on a
  fixed host, then extend to a four-hour soak before a release candidate. Keep
  new-coverage, execution count, peak memory, timeout, crash, and corpus-growth
  records. A clean short run is not a sustained-fuzzing pass.
- [ ] **Release qualification:** repeat the four-hour soak on the supported
  Windows reference host and one lower-resource host. Require zero unexplained
  crashes/hangs, no sanitizer findings where available, and all findings either
  fixed with a regression or explicitly triaged as an open gate.
- [ ] **Boolean acceptance:** attach fixture reports showing operation, input
  hashes, tolerance, result stats, volume checks, provenance, digest, save/reopen,
  undo/redo, and replay. Include normalized CLI/Python/MCP parity output.
- [ ] **Failure evidence:** preserve minimized malformed inputs, exact error
  codes/messages, atomic before/after digests, and a reproducer test path.
- [ ] **Artifact schema:** each run records candidate/package hashes, Rust/Python
  versions, host/OS/backend, seed/corpus hash, duration, execution count,
  coverage summary, peak memory, timeout/crash counts, and open findings.
- [ ] Keep `boolean_coverage`, `sustained_fuzzing`, and
  `public_alpha_gates_complete` false until an independent reviewer signs the
  complete artifact set.

## Explicit non-goals for this milestone

- [ ] Exact Boolean behavior compatibility with 3ds Max, Maya, or Blender.
- [ ] Automatic global self-intersection repair or arbitrary non-manifold input.
- [ ] Coplanar/tangent/coincident tolerance support without a dedicated robust
  predicate and test contract.
- [ ] Seamless UV unwrapping, normal smoothing, arbitrary material blending,
  topology-changing modifier animation, or shape-key remapping through Boolean.
- [ ] Native OS-input, screen-reader, FPS, or support-policy acceptance. Those
  remain separate gates in the V15 acceptance record.

## Exit checklist

- [ ] Boolean contract decision recorded and reviewed.
- [ ] Kernel implementation passes independent invariant oracle and atomicity
  tests across canonical fixtures.
- [ ] Core/CLI/Python/MCP/native preview surfaces have matching schemas and
  normalized parity evidence.
- [ ] Save/reopen, undo/redo, dry-run, stale revision, native `ui_busy`, and
  journal replay are covered for Boolean.
- [ ] Deterministic seeds, minimized corpus, and sustained-run artifacts are
  reproducible from a clean checkout.
- [ ] Open limitations and support boundaries are visible in feature docs.
- [ ] A named reviewer accepts the Boolean and fuzzing evidence, while the
  public-alpha gates remain false until all other independent gates pass.
