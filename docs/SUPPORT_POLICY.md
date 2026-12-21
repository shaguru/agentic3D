# Development candidate support and compatibility

Date: 2026-11-11

EZEE is a development build with a testable compatibility contract. A supported
public alpha has not been published. This policy defines what a candidate is
expected to contain, how to test an update, and what evidence a useful problem
report needs. It does not close the remaining release gates in
[Alpha readiness](ALPHA_READINESS.md).

The platform floor and local diagnostic boundary are recorded in
[decision 0048](decisions/0048-platform-support-floor.md) and
[decision 0051](decisions/0051-local-crash-and-log-redaction.md). Those records
are part of the candidate policy; they do not turn unverified configurations or
automatic redaction into support guarantees.

## Platform scope and evidence

The current packaged target is **Windows x64**. Rust is required to build from
source, but the portable native application and CLI require no Rust or Python
installation. Python is needed only for the SDK, examples, MCP adapter, and
Python-based tools. The SDK declares Python 3.10 or newer; the current release
suite was run on Python 3.10.4.

| Configuration | Current evidence | Candidate policy |
|---|---|---|
| Windows 10 Pro 22H2, build 19045, x64 | Current reference host reports `10.0.19045`; native GPU captures, SDK/MCP bridge tests, and extracted-package launchers pass | Reference validation configuration; this does not establish the oldest usable Windows version |
| NVIDIA GeForce RTX 3090 Ti, Vulkan | Native guide, material/lighting, modeling, and live-editor smoke pass; host driver reports `32.0.15.7247` | Reference GPU/backend; minimum GPU, VRAM, and driver requirements remain unverified |
| Intel Core i9-10980XE | Current reference host | Measurement reference, not a CPU minimum or performance guarantee |
| Other Windows versions, GPUs, drivers, or graphics backends | No complete acceptance matrix recorded | Candidate testing is welcome; support is not established by a successful launch alone |
| Linux headless core/CLI | A Linux core/CLI test job is configured in CI | Experimental; the checked-in workflow is not evidence that a particular candidate passed that job |
| Linux/macOS native UI | No packaged native acceptance evidence | Outside the current candidate distribution; evaluate separately before adding a supported target |

The native viewport needs a working wgpu-compatible adapter. An RTX 3090 Ti is
the tested device, not a stated minimum. The headless CLI/CPU renderer is a
separate path and does not need the native viewport. Device-loss recovery,
backend parity, and the lower-end hardware matrix remain open.

Source builds use the pinned Rust 1.88.0 toolchain and `Cargo.lock`. Build/test
results from a different toolchain or dependency resolution should be identified
as such in a report.

## Candidate identity and contents

Keep each ZIP in its own extracted directory and retain its adjacent SHA-256
file. Use the **package name and archive hash** to identify a development
candidate. Multiple development candidates currently report application version
`0.1.0`; that string alone does not identify the exact binary pair.

Each portable candidate should contain:

- `ezee.exe`, `ezee-app.exe`, launchers, Python SDK/MCP sources, documentation,
  and redistributable examples/sample assets.
- `BUILD_INFO.json` with the platform, schema/registry counts, and SHA-256 hashes
  of the two binaries.
- `TEST_THIS_BUILD.md`, the changelog, known limitations, and a fresh-extraction
  verification record maintained alongside the delivery artifact.

Use the CLI, SDK, and adapter shipped together. Do not replace only one binary or
copy an SDK from a different candidate into the same directory. A verified
package is still a development candidate until the complete public-alpha gates
pass.

## File, API, and journal compatibility

The running binary is authoritative. Query it before integration or a handoff:

```powershell
.\ezee.exe compatibility --json
.\ezee.exe registry --json
```

The same compatibility document is available through JSON-RPC
`protocol.compatibility`, Python `Client.compatibility()`, and MCP
`ezee_compatibility`. Native actions additionally require an explicitly connected
editor; they cannot execute in a headless service.

| Surface | Current contract | Update rule |
|---|---|---|
| Native project | Reads schemas 1–22; writes schema 22 | Schemas 1–21 migrate in memory. Opening does not rewrite the source; an explicit save writes the current schema. Keep an original copy before saving with a newer candidate |
| Unknown project schema | Rejected | Open with a compatible build; do not edit the schema number manually |
| Scene commands | Registry version 1; command version 1; typed inputs/results | Discover names and schemas. Command names are stable within registry version; result fields are stable within each command version. Unknown typed envelope fields reject |
| Public/native action registries | Both version 1 | Discover the current inventory and context; counts may grow without changing the native file schema |
| Writes | Project UUID plus expected scene revision | Reinspect after a conflict. Never blindly retry a timed-out mutation, because it may have committed |
| Journal | Format version 1; cross-version replay disabled | Replay requires the exact application/schema/registry/revision/digest/allocation-state contract. Keep the producing candidate, original project, and journal together; shared `0.1.0` version strings are insufficient to prove identical development builds |
| Wire transport | JSON-RPC 2.0 stdio; optional native `ezee-local-1`, descriptor schema 1 | Choose the transport explicitly. Do not infer or scan for a running native document |
| Settings/keymaps | Versioned local preferences and separate per-profile overrides | Keep a backup when testing a new candidate. Project data and user preferences have separate lifecycles |

Schema 22 adds saved camera aperture radius and axial focus distance. Earlier
camera data defaults to radius `0` and distance `10`, retaining pinhole output.
This native-file migration does not relax the exact-version journal replay
contract or establish lens support in interchange formats. CPU Rendered preview
and PNG output trace depth of field; GPU Solid/Material preview stays pinhole.

The current schema-22 development candidate also accepts optional shape-key
`blend_mode: "additive"` and `default_weight` fields plus resolved import
`shape_keys`. Legacy defaults are omitted, retaining existing project/journal
bytes and evaluation behavior. Older candidates reject these new explicit
fields; keep this candidate with projects containing imported additive targets.
Discover the current typed command schemas before constructing them. See
[morph import](GLTF_MORPH_IMPORT.md) for blend and precision semantics.

glTF/OBJ interchange covers the documented subset and can report losses or bake
fallbacks. `.ezee` is the editable native format. Interchange success does not
prove complete round-trip preservation; see [Interchange](INTERCHANGE.md).
Undo/redo history is session-local and is reset by reopening a project. Exported
journals are the explicit reproducibility artifact.

The existing development compatibility promise comes from
[decision 0022](decisions/0022-command-compatibility.md) and the typed runtime
contract. This policy does not grant a Python plug-in ABI, embedded interpreter,
remote-service guarantee, or cross-version journal migration.

## Updating and rollback

Candidate updates are manual; the current package does not define an automatic
download, install, or in-place update service.

1. Retain the previous candidate and copy the project before testing a new ZIP.
2. Verify the new archive against its adjacent SHA-256, extract the entire
   package into a fresh writable directory, and inspect `BUILD_INFO.json`.
3. Run the packaged quick-start/sample workflow. Query compatibility and asset
   diagnostics, then open a project copy, save to a new path, reopen, and render.
4. Test the scripts and journal workflows that matter to the project. A changed
   registry inventory or schema must be reflected in release notes and examples.
5. Roll back by launching the retained previous package with the original
   pre-update project copy. A newer-schema save is not promised readable by an
   older binary. Do not replace binaries while a process is running.

For a project handoff with external textures, use a verified
[project pack](PROJECT_PACKAGING.md) rather than copying only the `.ezee` file.

## Reporting a problem

During local development, report problems to the project owner in the current
development channel. A public issue tracker URL, private security contact, and
response commitment must be published before supported public distribution.
There is no established support SLA for development candidates.

For a first report, run the optional local summary from the repository or portable package:

```powershell
$env:PYTHONPATH = "python"
python -m ezee.support my-scene.ezee --binary .\ezee.exe
```

Review the JSON printed in the terminal. It contains the CLI executable SHA-256, project schema and aggregate source mesh, material, object and asset-status counts, or a known error code if the scene cannot be read. The exporter selects those fields explicitly. It does not emit file paths, project IDs or digests, names, free-text messages, tokens, command payloads, or images. It does not modify a project, collect console logs or send anything. This is a support summary, not a scene-validity verdict: it can successfully summarize a failed probe.

If the summary is insufficient, provide a small report containing:

- Package name, ZIP SHA-256, `BUILD_INFO.json`, and the runtime compatibility
  output. Include Python version if the SDK or MCP is involved.
- OS version/build, GPU model, driver, and the adapter/backend line from the
  native console log.
- Exact numbered steps or the smallest command array/Python script, expected
  result, actual result, active keymap and overrides, frame, selection mode,
  modifier state, and whether a draft/dialog was open.
- Start with a description or a synthetic scene. If files are needed and you
  choose to share them, make a separate minimized project copy, inspect any
  packed assets and command payloads, and attach only the reviewed copy.
  Keep the original project and journal local. For a replay bug, generate a
  new journal from the synthetic scene. Include mesh diagnostics, scene digest,
  and render metadata only where they help reproduce the issue.
- Reproduction frequency and a screenshot or render for visual problems. State
  whether inputs were actual OS mouse/keyboard events, injected egui events,
  direct native actions, or headless commands.

Do not include an agent bridge descriptor/token in an ordinary report. Inspect
files and logs before sharing, because local paths, object names, images, and
project content may be present. Only the optional support summary above applies automatic field filtering; arbitrary logs, screenshots and attachments are not sanitized. Follow [Security](../SECURITY.md) for suspected
vulnerabilities; a public reproducer must not expose user data.

## Before a supported public alpha

The following decisions/evidence remain required:

- Establish the oldest Windows build, minimum GPU/driver/VRAM, and any
  additional supported backend through actual acceptance runs. Choose whether
  Windows 11 joins the matrix; do not infer it from the Windows 10 result.
- Complete real OS mouse/keyboard modeling and document-safety workflows,
  accessibility acceptance, expert Max/Maya/Blender reviews, and documented
  reference-machine performance targets.
- Name the distribution location, public issue tracker and private security
  contact, update/withdrawal communication, and maintainer response policy.
- Publish a versioned SDK/CLI/native/MCP set with known limitations, samples,
  compatibility output, archive checksum, and verification evidence.

No public alpha, installer, hosted SDK package, or remote bridge is published by
this document.
