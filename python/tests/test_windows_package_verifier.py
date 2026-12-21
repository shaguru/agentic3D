"""Integrity regressions for the delivered Windows package verifier."""
from __future__ import annotations

import importlib.util
from pathlib import Path
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[2]
SPEC = importlib.util.spec_from_file_location(
    "ezee_package_verifier_test_tool", ROOT / "tools" / "verify_windows_package.py",
)
assert SPEC is not None and SPEC.loader is not None
VERIFIER = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(VERIFIER)


class WindowsPackageVerifierTests(unittest.TestCase):
    def test_external_checksum_binds_filename_and_detects_changed_archive(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            archive = Path(folder) / "ezee-3d-test.zip"
            archive.write_bytes(b"original archive")
            checksum = VERIFIER.sha256(archive)
            sidecar = Path(str(archive) + ".sha256")
            sidecar.write_text(f"{checksum}  {archive.name}\n", encoding="utf-8")
            self.assertEqual(VERIFIER.verify_archive_checksum(archive), checksum)
            sidecar.write_text(f"{checksum}  another-package.zip\n", encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "archive filename"):
                VERIFIER.verify_archive_checksum(archive)
            sidecar.write_text(f"{checksum}  {archive.name}\n", encoding="utf-8")
            archive.write_bytes(b"modified archive")
            with self.assertRaisesRegex(ValueError, "SHA-256 does not match"):
                VERIFIER.verify_archive_checksum(archive)

    def test_manifest_requires_both_executables_and_matching_package_identity(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder) / "ezee-3d-test"
            root.mkdir()
            entries = []
            for name in ("ezee.exe", "ezee-app.exe"):
                binary = root / name
                binary.write_bytes(name.encode("ascii"))
                entries.append({"name": name, "size": binary.stat().st_size,
                                "sha256": VERIFIER.sha256(binary)})
            manifest = {"package": root.name, "binaries": entries}
            VERIFIER.verify_binary_manifest(root, manifest, root.name)
            for bad_entries in ([], entries[:1], [entries[0], entries[0]]):
                with self.subTest(entries=bad_entries), self.assertRaisesRegex(
                    ValueError, "both packaged executables",
                ):
                    VERIFIER.verify_binary_manifest(
                        root, dict(manifest, binaries=bad_entries), root.name,
                    )
            with self.assertRaisesRegex(ValueError, "archive name"):
                VERIFIER.verify_binary_manifest(root, manifest, "ezee-3d-other")

    def test_manifest_detects_changed_binary_with_same_size(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder) / "ezee-3d-test"
            root.mkdir()
            entries = []
            for name in ("ezee.exe", "ezee-app.exe"):
                binary = root / name
                binary.write_bytes(b"original")
                entries.append({"name": name, "size": 8,
                                "sha256": VERIFIER.sha256(binary)})
            (root / "ezee-app.exe").write_bytes(b"modified")
            with self.assertRaisesRegex(ValueError, "binary manifest mismatch: ezee-app.exe"):
                VERIFIER.verify_binary_manifest(
                    root, {"package": root.name, "binaries": entries}, root.name,
                )


if __name__ == "__main__":
    unittest.main()
