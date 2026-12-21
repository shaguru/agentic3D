# Bounded all-family robustness run

Status: passed; read-only verification passed against the current frozen
candidate. The campaign started on 2026-11-03 at 20:59:49.230228 UTC and finished
at 21:05:44.710862 UTC (2026-11-04 in the workspace time zone).

## Scope and limits

The run exercised `raw_mesh`, `command_wire`, `boolean_pair`, and
`command_atomicity` for at least 60 measured seconds per family. It uses 256
scheduled cases per batch, deterministic family seed ranges, two evaluations per
case inside each test process, and a second process replay of every batch. Each
scheduled case therefore has four evaluations. Generated inputs may repeat;
scheduled case counts are not unique input counts.

This is bounded regression evidence. A clean result does not qualify sustained
fuzzing, generalized Boolean operations, coverage-guided corpus growth,
sanitizers, lower-resource hosts, native user acceptance, or public alpha.

## Executed command

The integration owner confirmed the source freeze before this command started:

```powershell
python tools/run_robustness_campaign.py --cases 256 --seconds-per-family 60 --batch-timeout 60 --memory-mib 512 --output artifacts/robustness-all-families-one-minute-20261104
```

The runner rejects an existing output directory. Do not overwrite an earlier
attempt, restart a live campaign because a tool observation times out, or relabel
a failed or interrupted attempt. Preserve its terminal evidence and use a new
directory for any separately justified retry.

After completion, this command verified the terminal report read-only against
the same current source and its recorded SHA-256:

```powershell
python tools/run_robustness_campaign.py --verify artifacts/robustness-all-families-one-minute-20261104/campaign.json --require-families raw_mesh command_wire boolean_pair command_atomicity --require-seconds 60 --expected-report-sha256 3fc6623f3805b0d5b609f87fa1f52b5b58fa4dc0cab2b2a89470834a1ae1d6c8
```

`--historical` must be explicit if the checkout or executable has since changed.
A historical audit cannot qualify the then-current integrated candidate.

## Preflight checks

- [x] Focused tooling suite: 36/36 tests passed, in 8.412 seconds.
- [x] Runner SHA-256:
  `917000f5880d48fb210d95460069c866f8a118cdfbc6b38024d404dc5d747f91`.
- [x] Test tooling SHA-256:
  `d7ec8db8e7098ae733a6643e38f6b95c04b4f5a9231ef4a1d9d47001102d988b`.
- [x] Integrated core source freeze received.
- [x] No campaign process already captured this candidate at launch.
- [x] Bounded all-family campaign reached a terminal state.
- [x] Read-only verification checked the terminal report checksum and every
  replay report/log.
- [x] Exact counts, durations, hashes, and failures recorded below.

## Terminal evidence

The campaign reported `status=passed`. Verification reported
`verification_status=verified`, `scope=current_candidate`, and
`expected_report_checksum_verified=true`. Current source and executable bytes
matched their recorded identities. Neither identity changed during capture.

| Family | Replayed batches | Scheduled cases | Evaluations | Expected rejected cases | Measured duration |
| --- | ---: | ---: | ---: | ---: | ---: |
| `raw_mesh` | 111 | 28,416 | 113,664 | 25,974 | 60.141 s |
| `command_wire` | 256 | 65,536 | 262,144 | 58,880 | 60.125 s |
| `boolean_pair` | 3 | 768 | 3,072 | 576 | 72.703 s |
| `command_atomicity` | 7 | 1,792 | 7,168 | 1,792 | 69.250 s |
| **Total** | **377** | **96,512** | **386,048** | **87,222** | **262.219 s** |

Each family completed a full batch before stopping, so its measured duration
can exceed the requested 60 seconds. Expected rejected cases are inputs the
harness expected a particular operation to reject; they are not campaign
findings. The Boolean family includes the existing box/disjoint
operations and the general Boolean diagnostic ledger. It does not construct or
accept a general Boolean output mesh.

Total elapsed duration including the initial shared Cargo build-lock wait and
build was **355.500 seconds**. The same live campaign was observed until terminal
completion; it was not restarted. Its immutable directory contains 1,511 files:
the terminal campaign report, two build logs, 754 batch reports, and 754 process
logs. The read-only verifier checked all 754 batch reports and all 754 process
logs, including both process replays of every batch.

The maximum observed process peak working set was **12,128,256 bytes**. The
largest measured process duration was **14.266 seconds**. Memory observations
were available for all 754 test processes. There were **zero findings, zero
timeouts, and zero observed memory-limit events**. The 512 MiB memory threshold
is sampled process peak working set, not an allocator or address-space hard cap.
The timeout was 60 seconds per test process.

Evidence files:

- [Terminal campaign report](../../artifacts/robustness-all-families-one-minute-20261104/campaign.json)
- [Saved read-only verification result](../../artifacts/robustness-all-families-one-minute-verification-20261104.json)

SHA-256 identities:

| Evidence | SHA-256 |
| --- | --- |
| Terminal `campaign.json` | `3fc6623f3805b0d5b609f87fa1f52b5b58fa4dc0cab2b2a89470834a1ae1d6c8` |
| Saved verification result | `17834de6bc20e48f26275c2908ec2ef008cf6e9b329c5061a1f834f3ea42d9a3` |
| Candidate source manifest, before and after | `820be40bcb73bb61993fbb1b43e93a185bab988173d1092bd8c2f8cd7492b87b` |
| Test executable, before and after | `c1cec6785dc74f8a15cafb0971a8cd3d26a9d6cc0eece310f01d59a6829ad61b` |
| `crates/ezee-core/src/boolean_general.rs` | `fd68995e0eb230c001ccfc064d0ca83030ce0e4da0320d89896d195fd7fab0fb` |
| `crates/ezee-core/tests/robustness_campaign.rs` | `db25f6c1c97863c35075f77dc83bceacb18066588648401f151dec4a6cc733cf` |

The candidate manifest covers the core Rust source, core manifest, workspace
manifest/lockfile/toolchain, campaign harness, and runner; its complete file list
and per-file hashes are retained in `campaign.json`. The host reported Windows
10.0.19045, AMD64, Python 3.10.4, Rust 1.88.0, and Cargo 1.88.0. The harness was
built in the debug test profile with no extra features. The base seed was
`104372539625732` (`0x5eed20261104`). No code-coverage, corpus-growth, or sanitizer
measurement was made.

The verification JSON was saved outside the immutable campaign directory. Its
creation did not modify the campaign report, batch reports, or process logs;
the terminal report SHA-256 was checked again afterward and remained equal.

## Remaining gates

- [ ] Four-hour qualification at the declared time budget.
- [ ] Lower-resource host execution with recorded host limits.
- [ ] Coverage-guided fuzzing, corpus growth, and minimization/shrinking evidence.
- [ ] Appropriate sanitizer runs.
- [ ] General Boolean geometry construction and output acceptance.
- [ ] Native human and agent input acceptance.
- [ ] Expert review and release acceptance.
- [ ] Public-alpha gates complete.

The campaign and verifier must continue to report `boolean_coverage=false`,
`sustained_fuzzing_verified=false`, and `public_alpha_gates_complete=false`.
