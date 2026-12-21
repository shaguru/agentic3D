# Seeded robustness campaign tooling — 2026-11-04

The bounded campaign runner is implemented. Its smoke capture and the first
completed ten-minute Boolean-pair campaign pass. They supply repeatable
process-level evidence for the next qualification step; they do not close
sustained-fuzzing, generalized arbitrary-geometry Boolean, sanitizer, or
public-alpha gates.

## Implemented boundary

- `crates/ezee-core/tests/robustness_campaign.rs` generates attributed and sparse
  meshes with explicit SplitMix64 seeds. Four families cover malformed mesh
  JSON, malformed command bytes (including duplicate fields, invalid UTF-8,
  depth and non-finite encodings), Boolean pairs, and rejected command batches.
- Boolean pairs exercise the original disjoint API and the new bounded box API.
  Union, intersection, and both ordered differences use analytic AABB volumes;
  output edge incidence/winding and volume are derived directly from polygon
  records. The harness checks provenance/UV coverage, cleared normals,
  deterministic output, unchanged operands, and typed empty/contact errors.
- Failed command batches preserve a real redo branch and compare serialized
  state, digest, journal and history availability. A clean retry must allocate
  identically to a control, including subsequent undo and redo.
- `tools/run_robustness_campaign.py` records source and executable identities,
  metadata, exact seeds, logs, durations, memory observations, replay witnesses,
  and failures. Every case is evaluated twice per process; every process batch
  is replayed independently. Each scheduled case therefore has four evaluations.
  Counts identify family/batch-seed/case-index coordinates; generated inputs may
  repeat. Reports retain that distinction.
- The runner enforces a process timeout and an observed process-memory ceiling,
  checkpoints evidence, and rejects source/executable drift. It does not claim
  an allocator/address-space hard cap. Unknown memory observations stay explicit.

## Executed verification

```powershell
cargo test -p ezee-core --test robustness_campaign --no-fail-fast
cargo clippy -p ezee-core --test robustness_campaign -- -D warnings
python -m unittest tools/test_robustness_campaign.py -v
python -m py_compile tools/run_robustness_campaign.py tools/test_robustness_campaign.py
python tools/run_robustness_campaign.py --cases 128 --seed 0x5eed20261104 --output artifacts/robustness-campaign-smoke-20261104
```

- Rust: **1 passed / 1 explicit opt-in ignored**. The active test covers all four
  families, zero seed, sparse IDs and repeatable campaign witnesses.
- Runner guards: **9 passed**. They cover strict evidence metadata, missing
  fields, replay mismatches, disjoint seed ranges including `u64` wrap,
  checkpoint replacement, real child timeout/termination, child failure,
  observed memory-limit failure and unavailable memory observations.
- Focused Clippy and Python compilation pass.
- Smoke campaign: **512 scheduled cases / 2,048 evaluations**, all four
  process-level replays verified, zero findings. Source and executable stayed
  stable during capture. The elapsed capture including build is **9.688 s**;
  the largest observed process peak working set is **9,932,800 bytes**. These are
  diagnostic process measurements rather than application performance targets.

The authority is
`artifacts/robustness-campaign-smoke-20261104/campaign.json`, SHA-256
`8d76be4aee2be31ba9028a63696d29fbbc7b44cb99b302c7ef2fe12232828f7a`.
Its source fingerprint is
`1312edecbc4ebd614c367b881a68aa5bafc4f81d6320cdc5c2e2161db6e210e0`;
the debug-test executable SHA-256 is
`082ce934ef5c9ce6ae446d6fe200a4f8c4bb7df0d255e25d79481cde2d6a03bf`.
The report contains the full source-file inventory, build command, per-family
seeds and witnesses, logs and their hashes. Later core changes need a new
capture and a new evidence directory.

## Completed ten-minute Boolean-pair campaign

The corrected run at
`artifacts/robustness-boxes-ten-minute-fixed-20261104/campaign.json` completed
74 batches in **602.234 seconds** of family time (**602.813 seconds** including
build), with **18,944 scheduled cases** and **75,776 case evaluations**. Every
batch launched two independent process replays; all **148 batch reports and 148
logs** have matching recorded SHA-256 values. All replays matched their input
and outcome BLAKE3 witnesses. The candidate source fingerprint remained
`e92e08b1aeb4b46f911d112cd34dd80edc9a5af8a8de98d8ba6203609cfc5cd2` before and
after the run, and the test executable remained
`082ce934ef5c9ce6ae446d6fe200a4f8c4bb7df0d255e25d79481cde2d6a03bf`. There were
zero findings, zero timeout or memory-limit events, and a maximum observed
process peak working set of **10,940,416 bytes**. The largest batch duration
was **5.344 seconds**, below its 60-second bound. The disjoint API rejected
**14,208** generated pair cases as expected by its current contract.

An independent audit reloaded the report, recomputed all report/log hashes,
revalidated every batch schema and seed, checked every replay pair, confirmed
the source and executable fingerprints, and verified the counts and explicit
false gate flags. Audit result: **passed**. Report SHA-256:
`7e730f6b59373090fc5d844cf7f43f2488ab83ecac798ceed579b54db2614c2d`.

This is a completed ten-minute Boolean-pair soak, not the four-family release
qualification. It is also not coverage-guided fuzzing or sanitizer evidence;
`sustained_fuzzing_verified`, `boolean_coverage`, and
`public_alpha_gates_complete` remain false.

## Read-only evidence verifier

`tools/run_robustness_campaign.py --verify CAMPAIGN_JSON` now audits terminal
evidence without compiling, launching tests, writing checkpoints, or changing
the artifact. It rejects incomplete/failed campaigns, missing evidence,
duplicate JSON fields, non-finite metadata, changed hashes, invalid seeds or
counts, missing or differing replays, unproven test execution, contradictory
durations, and unsupported release-gate promotion. Report and log paths are
restricted to the expected per-process artifacts inside the evidence directory.

Verification rejects explicitly supplied run-only options such as `--families`
and `--seconds-per-family`; use `--require-families` and `--require-seconds`
to request audit coverage. Run defaults are applied only after mode dispatch.
The strict JSON reader also rejects exponent overflow (`1e999` / `-1e999`)
in any metadata, in addition to `NaN` and `Infinity` literals.

The verifier checks the source manifest's canonical fingerprint and recorded
before/after identity, executable before/after identity, every batch schema,
both process log/report hashes, input/outcome witnesses, requested family/time
coverage, process timeout/memory observations and final campaign totals. By
default, the recorded source and executable must also match current files;
stale current-candidate evidence fails. `--require-families` and
`--require-seconds` allow a reviewer to demand a particular scope rather than
accepting a smaller successful capture. `--expected-report-sha256` anchors the
audit to a known campaign checksum, including its top-level metadata.

The existing ten-minute capture predates the verifier's source update. It can
be checked explicitly as historical evidence with its known checksum:

```powershell
python tools/run_robustness_campaign.py --verify artifacts/robustness-boxes-ten-minute-fixed-20261104/campaign.json --historical --require-families boolean_pair --require-seconds 600 --expected-report-sha256 7e730f6b59373090fc5d844cf7f43f2488ab83ecac798ceed579b54db2614c2d
```

Result: **verified, historical artifact** — **74 batches / 148 batch reports /
148 logs / 18,944 scheduled cases / 75,776 evaluations**; measured family
duration remains **602.234 s**, with zero findings. Its report bytes and checksum
remain unchanged. The result explicitly reports that the current source no
longer matches the recorded source because the runner changed. Historical mode
checks preserved identities and evidence consistency; it does not qualify the
current checkout or rebuild missing historical executables. All release-gate
flags remain false.

Focused validation now passes **36 tests** (the existing 12 runner guards plus
24 evidence-verification tests), and Python compilation passes. Negative cases
include tampered JSON/log bytes, updated hashes hiding a replay or test mismatch,
missing files/batches/replays, wrong seeds/counts, short or contradictory
durations, stale source/executables, source-manifest identity changes, promoted
gates, duplicate fields, non-finite values, path escapes and checksum changes.
A CLI test verifies that successful evidence verification performs no build,
execution or checkpoint write and leaves every artifact byte unchanged.

## Open qualification work

### Integrated checkpoint fix and recapture — 2026-11-04

The first extended Boolean run at
`artifacts/robustness-boxes-ten-minute-20261104/campaign.json` stopped with
Windows `WinError 5` while replacing an evidence checkpoint held by a reader.
Its geometry batches were clean and its candidate remained stable; the report
is a preserved failed tooling run. Checkpoint replacement now retries only
Windows access/sharing errors within a bounded 1.63-second delay budget.
Persistent errors propagate and preserve both the old checkpoint and pending
payload; unrelated filesystem errors are not retried. **12 runner guard tests
pass**, including transient, persistent, and unrelated-error cases.

The corrected four-family capture at
`artifacts/robustness-integrated-smoke-fixed-20261104/campaign.json` passes
**512 scheduled cases / 2,048 evaluations**, with stable candidate identity,
all process replays verified, and zero findings. The corrected ten-minute
Boolean-only run is now complete; its authoritative result is recorded above.
All-family long-run, sanitizer, and release qualification remain open.

Run `--seconds-per-family 600` after the candidate freezes, then the documented
four-hour duration and lower-resource-host checks. Coverage-guided fuzz targets,
corpus growth/coverage measurement, automatic shrinking, sanitizers, strict
memory allocation limits, wider arbitrary geometry and independent review are
still open. The smoke result is not a sustained-run record, and every generated
report keeps the release gates false.
