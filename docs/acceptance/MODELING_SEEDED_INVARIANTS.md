# Seeded modeling invariant acceptance

`tools/modeling_seeded_invariants.py` is the repeatable headless acceptance
slice for the four core mesh edits that remain part of the roadmap's broad
modeling checklist. It uses the public Python SDK and the selected `ezee`
binary, so it exercises the same command path used by an agent rather than a
second geometry implementation.

Each dated seed creates four independent cubes with generated dimensions and
parameters. The four edits are:

* all-edge bevel (one to three segments and a bounded width),
* top-face inset (a generated physical amount),
* top-face extrude along local +Z (a generated distance), and
* a basic quad loop cut (a generated position on a discovered edge).

After every successful edit the verifier checks the editable mesh directly and
through the SDK diagnostics/evaluation paths. It requires valid face loops,
known vertex and edge references, finite positions, no boundary edges, no
retired IDs in the selection, and matching source/evaluated statistics. It then
submits one invalid draft for the same operation and proves that the scene
digest, revision, and command journal are unchanged. Finally, the complete
four-edit-per-seed project is saved, reopened, and replayed from its command
log; all three final digests must match.

Run the campaign from the repository root:

```powershell
$env:PYTHONPATH = "python"
python tools/modeling_seeded_invariants.py --binary target/debug/ezee.exe
```

The default run uses seeds `20261107`, `20261108`, and `20261109`: three seeds
times four operations, for **12 successful edits and 12 atomic invalid-draft
checks**. The verifier prints schema-versioned JSON and reports
`save_reopen_verified`, `journal_replay_verified`, and
`native_os_input_verified: false`. A single seed can be isolated with
`--seed 20261107`; repeat `--seed` to build a smaller deterministic probe.

The unittest wrapper runs the same default campaign:

```powershell
$env:PYTHONPATH = "python"
python -m unittest python.tests.test_modeling_seeded_invariants -v
```

This evidence covers headless SDK/agent geometry and persistence invariants. It
does not close native pointer/keyboard acceptance or the separate expert
workflow review for the 3ds Max, Blender, and Maya profiles; those still need
an observed native run against a fixed application build.
