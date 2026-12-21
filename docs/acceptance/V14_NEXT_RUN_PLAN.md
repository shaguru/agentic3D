# V14 next acceptance run

This plan prepares one repeatable native acceptance run for the frozen V14
candidate. It is an evidence manifest, not a release approval. The candidate,
host inventory, and prior failed computer-use attempt are bound in
[`V14_NEXT_RUN_MANIFEST.json`](V14_NEXT_RUN_MANIFEST.json).

## Candidate and host

- Package: `ezee-3d-0.1.0-dev-alpha-responsive-v14-verified-20261031.zip`
- Archive SHA-256: `b579451bfea964bc2571aec59f19e2914eb478b154e7c9810c5a857db7e78533`
- CLI SHA-256: `932c155ade7f1aad93ac6872cd79e3e86d6a634ea400712609fcecef02b13012`
- Native app SHA-256: `325e1a09e818342881698ce0b3b4759599a7b20f6f88829baf6faf5c475a22fb`
- Contract: schema 21, 92 commands, 51 native actions, 143 registry entries
- Observed host: Windows 10 Pro build 19045, i9-10980XE, RTX 3090 Ti, NVIDIA
  driver 572.47 (`32.0.15.7247` via WMI), 24,564 MiB reported by
  `nvidia-smi`, and 68,405,411,840 bytes RAM.
- Host inventory artifact: `artifacts/v14-next-run-preparation-20261101/host-evidence.json`

The GPU, memory, and operating-system values are observations from this host.
They do not define minimum requirements or a supported public-alpha matrix.
The WMI `AdapterRAM` value is retained in the raw artifact but is not used as a
VRAM claim because that legacy property is truncated for this adapter.

The workspace-root `ezee.exe` and `ezee-app.exe` are older copies with different
hashes. Launch the verified package for this run. `target/release` matched V14
when this plan was prepared, but a later build can replace it. A later binary
or SDK change requires a new candidate identity and fresh acceptance records.

## Freeze and launch

- [ ] Extract the archive into a new directory and verify its adjacent checksum.
- [ ] Confirm `BUILD_INFO.json` and the two binary hashes before launching.
- [ ] Close other EZEE windows and record monitor layout, scale, keyboard
  layout, foreground window, and selected profile.
- [ ] Create a unique run directory under `artifacts/v14-acceptance-YYYYMMDD-HHmm/`.
- [ ] Keep every screenshot, speech log, project, command transcript, and
  failure record; never replace an earlier failed run.

## Three profile rows

Run the same bounded exercise from a clean document in each profile: create a
primitive, enter component mode, select components, move/rotate/scale, extrude,
inset, loop cut, bevel, preview and cancel an operation, save to a controlled
invalid destination and recover, save validly, reopen, and render. Record the
visible semantic result after every action. A sent packet or a focused window
alone is not a pass.

| Profile | Native input | Reader | Expert | Parity | FPS/responsiveness | Run directory |
|---|---|---|---|---|---|---|
| 3ds Max | open | open | open | open | open | `.../3ds-max` |
| Blender | open | open | open | open | open | `.../blender` |
| Maya | open | open | open | open | open | `.../maya` |

Use the existing prop, handle, and chair exercises from the human guide for the
complete workflow rows in the V14 checklist. The bounded exercise above is a
preflight, and cannot replace those complete runs.

## Windows and GPU support rows

The manifest defines these rows without inferring a floor from the current
high-end host:

| Row | Current evidence | Required next result |
|---|---|---|
| Windows 10 build 19045 / RTX 3090 Ti / Vulkan | Host inventory and historical scripted/package evidence; native acceptance open | Complete the profile, reader, parity, and performance rows against the frozen package |
| Windows 11 x64 / NVIDIA | Unrun; exact host unavailable | If selected as a supported target, record exact OS, adapter, driver, backend, and equivalent acceptance evidence |
| Windows 10 x64 / lower-memory discrete or integrated GPU | Unrun; hardware floor undecided | Test the same fixtures, record adapter memory behavior and failure modes, then decide the minimum configuration |
| Alternative Windows wgpu backend | Unrun; exploratory | Record explicit backend parity before adding a support claim |

- [ ] Choose the oldest supported Windows build from tested evidence.
- [ ] Choose minimum GPU/driver/memory requirements from acceptance results.
- [ ] Decide Windows 11 and supported backend scope explicitly.
- [ ] Keep Linux/macOS native support outside this Windows candidate decision;
  a configured CI job alone does not establish a candidate's platform support.

## Agent and human parity sequence

With a native draft left unapplied, capture the complete ordered sequence:

1. Agent read succeeds and leaves revision, digest, history, and journal unchanged.
2. Agent dry-run succeeds with the same unchanged state.
3. Agent commit returns `ui_busy` while the human draft owns the editor.
4. A human commit makes the original agent revision stale.
5. The original agent commit returns `revision_conflict` without changing content.
6. Agent rediscovery and commit succeed; undo, redo, journal export, and replay
   produce the same final digest.

Attach the human-visible result and the full Python/MCP request/response log.

## Accessibility and expert review

- [ ] Traverse core controls using keyboard-only input with visible focus.
- [ ] Record NVDA and Narrator names, roles, values, state changes, and error
  announcements when available, as required by the V14 checklist. Record an
  unavailable reader as an open limitation, not an accepted result.
- [ ] Give the matching short guide to an experienced Max, Blender, and Maya
  user. Record time to first primitive, component edit, save, and render.
- [ ] Classify each finding as blocker/high/medium/low, fix blocker/high
  findings, and rerun the same task. Keep the original review immutable.

## Performance boundary

- [ ] Run the exact release CLI and native benchmark against this frozen binary.
- [ ] Measure pointer-to-visible-change latency separately from command CPU time.
- [ ] Record presentation FPS with a fixed scene, resolution, camera, and frame
  pacing method, including whether compositor and GPU timestamps are included.
- [ ] Keep the 100 ms committed-edit and 2 s warm interactive-startup gates
  open unless their defined fixtures pass.

## Exit review

- [ ] Fill the support decisions: minimum OS/GPU/driver, supported backends,
  public distribution location, issue tracker, private security contact,
  update/withdrawal communication, and maintainer response policy.
- [ ] Bind the final package, SDK/MCP sources, known limitations, sample assets,
  checksums, and fresh-extraction verification to the same candidate.
- [ ] Obtain a named reviewer and evidence for every `publication_signoff` row.
- [ ] Preserve residual roadmap work, including Boolean and sustained-fuzzing
  coverage, as open until the applicable original requirements are met.
- [ ] Record the independent exit decision. Preparation of this manifest does
  not authorize external publication.

The manifest remains `public_alpha_gates_complete: false` until every row has a
fresh artifact and independent review. The prior attempt in
`artifacts/native-cua-attempt-v14-20261101.json` observed no semantic workflow:
capture timed out, accessibility exposed only window chrome, and no keyboard or
pointer packet reached the editor. That record is retained as evidence and is
not converted into a pass.
