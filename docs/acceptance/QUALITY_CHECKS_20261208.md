# Windows quality checks — December 8, 2026

The checks below passed locally on Windows. The [CI workflow](../../.github/workflows/ci.yml) runs these categories on pushes and pull requests. This record does not attest to a hosted run, a public release, or a pass on another platform.

| Check | Evidence |
| --- | --- |
| Rust formatting and lint | `cargo fmt --all -- --check` passed; the [toolchain record](../../artifacts/quality-resumed-20261208.json) records Rust 1.88.0 and exit 0 for `cargo clippy --workspace --all-targets --locked -- -D warnings`. |
| Rust unit and integration tests | `cargo test --workspace --locked --quiet`: **1,423 passed, 29 ignored, 0 failed**. Totals independently summed from all 137 harness summaries in the [workspace log](../../artifacts/quality-resumed-workspace-tests-20261208.log). |
| Headless Python SDK and MCP integration | Python 3.10.4, jsonschema 4.26.0: **378 passed, 2 skipped, 0 failed** (`python -m unittest discover -s python/tests -v`). The skips require native GPU bridge/editor opt-in. The async render contract passed after its polling deadline correction. Log: `I:\TEMP\ezee-sdk-ci-20261208-after-render-wait.log`. |
| Runtime and generated schema contracts | All six tests in `test_generated_command_contract.py` and `test_registry.py` passed against the debug CLI, including Draft 7 validation and live MCP/registry agreement. `python tools/generate_commands.py --check` confirmed the seven generated SDK and reference files match the Rust registry and protocol schema. |
| Documentation and examples | `python tools/check_docs.py` passed for repository-relative Markdown links, images and heading fragments. Network URLs and local acceptance artifacts are outside the link check. `python examples/learning_projects.py --binary <cli> --check` reproduced the prop, handle and chair. The four offline native-evidence verifier tests passed without touching the desktop. |

Debug CLI used for the Python, generation, schema and example checks: `I:\EZEE_3D_builds\target-next\debug\ezee.exe`, SHA-256 `3fa2ba655ae03b4f9f56a6e1f31fc8c885c980245014bd954fc4be0350e2b0ab`. The release executable was left in place.

December 9 follow-up: unittest discovery omitted the function-style agent and geometry contract tests. The Windows CI workflow now uses pytest for both styles. The local combined run against the updated debug CLI collected 421 cases: **419 passed, 2 native opt-in skips**. The older unittest count above remains accurate for that discovery command.
