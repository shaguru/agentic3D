# Release gate: multi-object transforms and UV islands — 2026-11-10

The verified 2026-11-10 milestone is packaged as
`artifacts/ezee-3d-0.1.0-dev-20261110-transforms-uv-islands-v6.zip`.

## Source validation

- Core Rust suite: **745 passed / 5 ignored**, including 139 unit tests and the
  six multi-object transform lifecycle and wire-contract tests.
- Native app suite: **263 passed / 10 GPU ignored**.
- Focused UV suite: **14 passed / 1 GPU ignored**.
- Axis-widget focused suite: **6 passed**.
- Python suite: **306 tests, 304 passed / 2 skipped**.
- Native acceptance tooling: **65 passed**; observer-supplied screen-reader
  evidence remains explicitly unqualified.
- Generated command/action surfaces and `cargo fmt --all -- --check` pass.
- Public registry: **103 commands, 55 native actions, 158 entries**.

## Package identity

- Archive SHA-256: `889220cdf9c3cea6c1802c2df6c0ac007aa43f0cd248ce15d34cbbe7229f7521`
- Release CLI SHA-256: `a69e2e99785cd4f1c022f457f8cb27e089bda2d89744a1e52a6d48d5105e4e55`
- Release native app SHA-256: `a3242a7fa01c67f63cd26510f5c767b7f457fd5a633d99110147ce2a4f8873dc`
- Project schema: **21**.

## Fresh extraction evidence

Fresh extraction and verification completed under
`artifacts/verify-20261110-transforms-uv-islands-v7/`.
[`verification.json`](../../artifacts/verify-20261110-transforms-uv-islands-v7/verification.json)
records the bound archive hash, binary manifest, registry counts, packaged
Python snapshot workflow, sample asset checks, native smoke capture, snapshot
parity, and the getting-started guide launcher. The shipped SDK snapshot and
CLI snapshot matched exactly; the native smoke read preserved committed
revision and history.

The native smoke capture is a deterministic launcher check. It does not prove
real OS input, NVDA/Narrator behavior, or expert human acceptance. Those gates
remain open until an interactive Windows observation is available.
