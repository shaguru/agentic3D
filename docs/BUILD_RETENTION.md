# Build retention

The user requested removal of accumulated test builds on 2026-11-11.

Keep the current development package and one verified fallback. Reuse the
existing build cache on I:. Preserve project source, original sample assets,
source checkpoints, and small validation records. Avoid creating extra
extractions or a versioned package for every intermediate test run.

The reviewed cleanup plan is `artifacts/build-cleanup-plan-20261111.json`.
It selects 320 generated package/extraction directories and 172 obsolete ZIPs,
about 20.81 GiB logical. It leaves both current/fallback packages, source and
compiler caches intact. Actual reclaimed space may differ under NTFS compression.
Missing targets are skipped. The latest preview selected 392 remaining copies,
about 15.69 GiB logical; run the preview again for the current selection.

Automatic approval review rejected both the bulk deletion and a smaller explicit
ZIP deletion with "blocked by policy". No files were deleted by those attempts.
The user can execute the reviewed PowerShell cleanup directly:

Double-click `CLEANUP_OLD_BUILDS.bat` in the project root to apply the cleanup.
Run `CLEANUP_OLD_BUILDS.bat --preview` for a listing without deleting files.
The BAT file locates the helper relative to itself and keeps its window open
after the cleanup to show results or errors.

```powershell
pwsh -NoProfile -File G:\DEV\EZEE_3D\tools\cleanup_test_builds.ps1 -Apply
```

Without `-Apply`, the script prints a preview. It validates every target remains
an immediate child of the project's artifacts folder, refuses reparse points,
checks generated directories contain both EZEE executables, and preserves
manifests/verification summaries before removing superseded copies. It records
actual reclaimed space in `artifacts/build-cleanup-result-20261111.json`.
