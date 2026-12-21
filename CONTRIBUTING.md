# Contributing

Follow the [code of conduct](CODE_OF_CONDUCT.md). For an ordinary problem, use the
[bug report template](.github/ISSUE_TEMPLATE/bug_report.md); for a missing workflow,
use the [feature request template](.github/ISSUE_TEMPLATE/feature_request.md).
You can copy either template into the current development channel. Review the
[support policy](docs/SUPPORT_POLICY.md) before sharing evidence. Report suspected
vulnerabilities privately according to [SECURITY.md](SECURITY.md).

Start with the current vertical slice in ROADMAP.md. Keep geometry, document
mutation, and validation inside ezee-core. The UI and automation clients must use
the same commands. Add a schema field only when it has actual evaluation behavior.

Before handing off a change:

1. Run cargo fmt --all.
2. Run cargo clippy --workspace --all-targets -- -D warnings.
3. Run cargo test --workspace and cargo build --workspace.
4. Install the test-only dependencies (`python -m pip install "jsonschema>=4.23,<5" "pytest>=8,<9"`), set `PYTHONPATH=python`, and run `python -m pytest -q python/tests`. Set `EZEE_BINARY` if your debug CLI is outside `target/debug`. Pytest collects both the unittest classes and the function-style contract tests.
5. For viewport changes, run ezee-app --smoke artifacts/native-smoke.png and inspect the result.
6. Update the roadmap and docs with the actual implementation boundary.

Use feature branches. Keep a regression fixture for geometry, undo, or project
compatibility failures. Do not mark a combined roadmap checkbox complete when
only one part has shipped. Larger new systems start with a short decision record.
