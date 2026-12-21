"""Verify the delivered ZIP from a new extraction path, including its SDK demo.

Run after packaging, for example:
python tools/verify_windows_package.py artifacts/ezee-3d-VERSION.zip \
    --destination "artifacts/verify property keying shipped" \
    --example property_keying_model.py --sample property-keying.ezee \
    --launcher START_PROPERTY_ANIMATION_DEMO.cmd --native-smoke=--smoke-property-keying
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import zipfile


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def verify_archive_checksum(archive: Path) -> str:
    """Bind the external checksum to both the ZIP's bytes and its filename."""
    checksum = Path(str(archive) + ".sha256").read_text(encoding="utf-8-sig").strip()
    match = re.fullmatch(r"([0-9a-fA-F]{64})[ \t]+\*?([^\r\n]+)", checksum)
    if match is None or match[2] != archive.name:
        raise ValueError("adjacent checksum must identify this archive filename")
    actual = sha256(archive)
    if match[1].lower() != actual:
        raise ValueError("archive SHA-256 does not match its adjacent checksum")
    return actual


def verify_binary_manifest(root: Path, manifest: dict, package_name: str) -> None:
    """Verify both shipped executables, including omissions and duplicate rows."""
    if manifest.get("package") != package_name or root.name != package_name:
        raise ValueError("package root/manifest differs from the archive name")
    entries = manifest.get("binaries", [])
    if (not isinstance(entries, list) or len(entries) != 2
            or {entry.get("name") for entry in entries if isinstance(entry, dict)}
            != {"ezee.exe", "ezee-app.exe"}):
        raise ValueError("binary manifest must identify both packaged executables exactly once")
    for entry in entries:
        binary = root / entry["name"]
        if binary.stat().st_size != entry.get("size") or sha256(binary) != entry.get("sha256"):
            raise ValueError(f"binary manifest mismatch: {entry['name']}")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("--destination", required=True, type=Path)
    parser.add_argument("--example", default="property_keying_model.py")
    parser.add_argument("--sample", default="property-keying.ezee")
    parser.add_argument("--launcher", default="START_PROPERTY_ANIMATION_DEMO.cmd")
    parser.add_argument("--native-smoke", default="--smoke-property-keying")
    parser.add_argument("--feature-doc", default="docs/PROPERTY_ANIMATION.md")
    parser.add_argument("--snapshot-review", action="store_true",
                        help="compare the shipped compact snapshot with CLI summary/wireframe reads")
    parser.add_argument("--human-guide", action="store_true",
                        help="verify migration guides and run the packaged getting-started CMD launcher")
    parser.add_argument("--alpha-evidence", action="store_true",
                        help="verify accessibility/support docs and headless measurements for the packaged CLI")
    args = parser.parse_args()
    archive = args.archive.resolve(strict=True)
    destination = args.destination.resolve()
    if destination.exists():
        parser.error("destination already exists; choose a fresh extraction path")
    actual = verify_archive_checksum(archive)
    destination.mkdir(parents=True)
    with zipfile.ZipFile(archive) as bundle:
        for member in bundle.infolist():
            target = (destination / member.filename).resolve()
            if not target.is_relative_to(destination):
                raise ValueError(f"unsafe ZIP member: {member.filename}")
        bundle.extractall(destination)
    roots = [path for path in destination.iterdir() if path.is_dir()]
    if len(roots) != 1:
        raise ValueError("expected one package root in the archive")
    root = roots[0]
    manifest = json.loads((root / "BUILD_INFO.json").read_text(encoding="utf-8-sig"))
    verify_binary_manifest(root, manifest, archive.stem)

    env = dict(os.environ, PYTHONPATH=str(root / "python"),
               EZEE_BINARY=str(root / "ezee.exe"), PYTHONDONTWRITEBYTECODE="1")
    hidden = subprocess.CREATE_NO_WINDOW if os.name == "nt" else 0

    def run(command: list[str], label: str, *, timeout: int = 240) -> str:
        completed = subprocess.run(command, cwd=root, env=env, encoding="utf-8",
                                   capture_output=True, timeout=timeout,
                                   creationflags=hidden)
        (destination / f"{label}.stdout.log").write_text(completed.stdout, encoding="utf-8")
        (destination / f"{label}.stderr.log").write_text(completed.stderr, encoding="utf-8")
        if completed.returncode:
            raise RuntimeError(f"{label} failed ({completed.returncode}); inspect logs")
        return completed.stdout

    registry = json.loads(run([str(root / "ezee.exe"), "registry", "--json"], "registry"))
    compatibility = json.loads(run([str(root / "ezee.exe"), "compatibility", "--json"], "compatibility"))
    schema = compatibility["project"]["writable_schema_version"]
    if schema != manifest["native_schema"]:
        raise ValueError("compatibility schema differs from package manifest")
    for key, manifest_key in (("commands", "command_count"), ("actions", "native_action_count"),
                              ("entries", "public_registry_entry_count")):
        if registry["counts"][key] != manifest[manifest_key]:
            raise ValueError(f"registry count differs from package manifest: {key}")
    sample = root / "samples" / args.sample
    if not sample.is_file() or not (root / args.launcher).is_file():
        raise ValueError("demo sample or launcher is missing")
    if f"%~dp0samples\\{args.sample}" not in (root / args.launcher).read_text(encoding="utf-8"):
        raise ValueError("demo launcher does not reference its packaged sample")
    # Check the actual shipped sample too: regenerating the example can create
    # fresh assets and would otherwise hide a missing copied texture folder.
    sample_assets = json.loads(run([str(root / "ezee.exe"), "assets", str(sample)], "sample-assets"))
    if any(asset["status"] != "ready" or asset.get("objects_without_complete_uv0")
           for asset in sample_assets):
        raise ValueError("the shipped sample has missing texture assets or UV0")
    for name in ("README.md", "ROADMAP.md", "CHANGELOG.md", args.feature_doc):
        if not (root / name).is_file():
            raise ValueError(f"missing packaged documentation: {name}")
    project = destination / "packaged-example.ezee"
    example_output = run([sys.executable, str(root / "examples" / args.example),
                          "--binary", str(root / "ezee.exe"), "--output", str(project)], "example")
    native_capture = destination / "packaged-native.png"
    if args.native_smoke:
        powershell = shutil.which("pwsh") or shutil.which("powershell")
        if not powershell:
            raise RuntimeError("PowerShell is required to verify START_EZEE.ps1")
        # The native smoke mode owns its deterministic fixture and cannot be
        # combined with --project. The launcher check above proves that the
        # packaged demo points at the copied feature sample.
        run([powershell, "-NoProfile", "-ExecutionPolicy", "Bypass", "-File",
             str(root / "START_EZEE.ps1"), "--smoke", str(native_capture),
             args.native_smoke], "native", timeout=180)
        if not native_capture.is_file():
            raise ValueError("native smoke exited without the requested screenshot")
    snapshot_review = None
    if args.snapshot_review:
        sample_review = json.loads(sample.with_suffix(".snapshot.json").read_text(encoding="utf-8"))
        cli_summary = json.loads(run([str(root / "ezee.exe"), "summary", str(sample),
                                      "--max-objects", "8", "--json"], "sample-summary"))
        cli_snapshot = json.loads(run([str(root / "ezee.exe"), "snapshot", str(sample),
                                       "--max-objects", "8", "--max-vertices", "512",
                                       "--max-edges", "1024", "--json"], "sample-snapshot"))
        if cli_summary != sample_review["summary"] or cli_snapshot != sample_review["snapshot"]:
            raise ValueError("shipped SDK sample differs from CLI summary/snapshot")
        if cli_snapshot["truncated"] or len(cli_snapshot["wireframes"]) != 2:
            raise ValueError("shipped visual review fixture is incomplete")
        svg = sample.with_suffix(".svg")
        png = sample.with_suffix(".png")
        if not svg.is_file() or not png.is_file():
            raise ValueError("shipped visual review SVG/PNG is missing")
        if "all edges" not in svg.read_text(encoding="utf-8"):
            raise ValueError("wireframe SVG does not disclose its transparent view")
        native_report = None
        if args.native_smoke:
            native_report = json.loads(native_capture.with_suffix(".snapshot.json").read_text(encoding="utf-8"))
            if not native_report["reads_preserved_revision_and_history"]:
                raise ValueError("native snapshot reads changed committed state")
        snapshot_review = {"shipped_sdk_cli_equal": True, "wireframe_rows": 2,
                           "svg_sha256": sha256(svg), "png_sha256": sha256(png),
                           "native_committed_state_preserved": native_report is not None}
    human_guide = None
    if args.human_guide:
        required_docs = ["HUMAN_QUICKSTART.md", "MAX_TO_EZEE.md", "BLENDER_TO_EZEE.md",
                         "MAYA_TO_EZEE.md", "ALPHA_READINESS.md", "ROADMAP_AUDIT.md"]
        for name in required_docs:
            if not (root / "docs" / name).is_file():
                raise ValueError(f"missing getting-started documentation: {name}")
        guide_launcher = root / "START_GETTING_STARTED.cmd"
        if 'START_EZEE.cmd" --guide %*' not in guide_launcher.read_text(encoding="utf-8"):
            raise ValueError("guide launcher must pass --guide and forward arguments")
        guide_capture = destination / "packaged-guide.png"
        # The process cwd is the extracted package root. Keep the launcher as
        # an unquoted relative token so Python's Windows argv quoting handles
        # only the capture path; nested command strings acquire literal \".
        run(["cmd.exe", "/d", "/c", ".\\START_GETTING_STARTED.cmd",
             "--smoke", str(guide_capture), "--smoke-help"],
            "guide-launcher", timeout=180)
        help_report = json.loads(guide_capture.with_suffix(".help.json").read_text(encoding="utf-8"))
        if (not guide_capture.is_file() or not help_report["guide_open"]
                or not help_report["reads_preserved_revision_and_history"]
                or help_report["native_os_input"] is not False):
            raise ValueError("guide launch did not preserve the committed document")
        human_guide = {"launcher": guide_launcher.name, "docs": required_docs,
                       "capture": str(guide_capture), "report": help_report,
                       "native_os_input_verified": False}
    alpha_evidence = None
    if args.alpha_evidence:
        for name in ["ACCESSIBILITY.md", "SUPPORT_POLICY.md", "PERFORMANCE.md"]:
            if not (root / "docs" / name).is_file():
                raise ValueError(f"missing alpha evidence documentation: {name}")
        for name in ["SECURITY.md", "CONTRIBUTING.md", "tools/benchmark_alpha.py",
                     "tools/compare_alpha_performance.py"]:
            if not (root / name).is_file():
                raise ValueError(f"missing support/benchmark file: {name}")
        evidence_path = manifest.get("performance_evidence")
        if evidence_path != "evidence/alpha-performance.json":
            raise ValueError("manifest must identify the bundled headless benchmark")
        evidence = json.loads((root / evidence_path).read_text(encoding="utf-8"))
        if (evidence.get("benchmark") != "ezee_alpha_performance"
                or evidence.get("binary_sha256") != sha256(root / "ezee.exe")):
            raise ValueError("headless benchmark does not identify the packaged CLI")
        alpha_evidence = {
            "docs": ["ACCESSIBILITY.md", "SUPPORT_POLICY.md", "PERFORMANCE.md"],
            "headless_performance": evidence_path,
            "cli_sha256_verified": True,
            "fixture": evidence["fixture"],
            "native_os_input_verified": False,
            "native_screen_reader_verified": False,
            "public_alpha_gates_complete": False,
        }
        baseline_path = manifest.get("performance_baseline")
        if baseline_path is not None:
            if baseline_path != "evidence/alpha-performance-before.json":
                raise ValueError("manifest has an unknown performance baseline location")
            if evidence.get("harness_sha256") != sha256(root / "tools/benchmark_alpha.py"):
                raise ValueError("bundled performance harness differs from measured harness")
            comparison = json.loads(run([
                sys.executable, str(root / "tools/compare_alpha_performance.py"),
                str(root / baseline_path), str(root / evidence_path),
            ], "performance-comparison"))
            if comparison.get("contract_equal") is not True:
                raise ValueError("bundled benchmark output contracts differ")
            alpha_evidence["before_after_contract_equal"] = True
            alpha_evidence["performance_comparison"] = comparison
    report = {
        "archive_sha256": actual,
        "root": str(root),
        "binary_hashes": "verified",
        "registry": registry["counts"],
        "schema": schema,
        "example": args.example,
        "python_workflow": "passed",
        "example_report": json.loads(example_output),
        "demo_launcher": args.launcher,
        "sample_assets": "verified",
        "native_launcher": "START_EZEE.ps1" if args.native_smoke else None,
        "native_capture": str(native_capture) if args.native_smoke else None,
    }
    if snapshot_review is not None:
        report["snapshot_review"] = snapshot_review
    if human_guide is not None:
        report["human_guide"] = human_guide
    if alpha_evidence is not None:
        report["alpha_evidence"] = alpha_evidence
    output = destination / "verification.json"
    output.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
