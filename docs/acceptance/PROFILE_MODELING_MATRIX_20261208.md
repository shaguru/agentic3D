# Native modeling acceptance: 3ds Max, Blender and Maya

On 2026-12-08 all three presets completed the same four-tool Windows desktop exercise on the release editor `6be807a4f4c2e3818004ba4149feedd8b64a1141f6dac0d71b978b42094b58b2`. Each run used a fresh process, project and settings file. The [matrix result](../../artifacts/native-profile-release-20261208/matrix.json) verifies each complete journal, including seven Undo transactions, against that executable. No release rebuild or extra target directory was required. The older release used in the historical Max and Blender reports is retained under `I:\EZEE_3D_builds\retained-native-20261128\`.

| Preset and actual trace | Bevel | Extrude | Inset | Loop cut |
| --- | --- | --- | --- | --- |
| [3ds Max](../../artifacts/native-profile-release-20261208/max-run-1/report.json) | Ctrl+B | Properties | Properties | Ctrl+R |
| [Blender](../../artifacts/native-profile-release-20261208/blender-run-2/report.json) | Ctrl+B | E | I | Ctrl+R |
| [Maya](../../artifacts/native-profile-release-20261208/maya-run-1/report.json) | Ctrl+B | Ctrl+E | Properties | Ctrl+R |

The operator selected **Edge** in Properties and picked actual components in the viewport. For every edit the runner read the active operation heading and its preview counts through Windows UI Automation. The origin in the journal is additional evidence; the runner sends Windows pointer/keyboard packets for the actual actions. The bridge independently read the source scene during preview and after each Apply and Undo. It cannot tell which preview is displayed. The runner refused input if the editor lost the foreground or a requested click was covered by a different window.

Every committed mesh followed **8/6 → 16/10 → 24/18 → 32/26 → 40/34** (vertices/faces). Seven clicks on the native Undo button reversed Loop Cut, edge selection, Inset, Extrude, face selection, Bevel and initial edge selection. Each Undo had the expected button name, restored counts and selection, and reversed the original transaction's content digest. All three returned to the original selected cube, digest `de69f10424303f09b277c9c36542fa72c036c6787e85eda5011264320b7170a7` at revision 15. See [decision 0053](../decisions/0053-modeling-fixture-undo.md) for why selection clicks have their own Undo.

**Numeric scope.** An early input driver sent inset digits one at a time. All three used face 67, targeted `0.0152 m`, and produced the same topology, but the early Max journal recorded `0.015200000256299973 m` while the early Blender and Maya journals recorded `0.015200009569525719 m`. Their resulting content digests differ. This functional fixture proves the preview/apply/undo routes, not identical numeric output for all keyboard entry styles or complete keymap compatibility. The [additional hand-driven Blender run](BLENDER_RELEASE_FOUR_TOOLS_20261208.md) reached the reference geometry digest.

The current runner sends the numeric field as one native text packet sequence, accepts it with Enter, and additionally requires the exact documented final digest. A foreground interruption stopped the first stronger Blender attempt before Inset Apply; subsequent startup interruptions are retained as incomplete. They are not part of the passing functional matrix. No input was sent to the unrelated foreground application.

## Repeat

From the checkout on Windows, keep the test editor visible on an unlocked desktop. Use a fresh output directory for every run. A foreground interruption is recorded as incomplete; earlier attempts are never overwritten.

```powershell
$editor = 'I:\EZEE_3D_builds\target-next\release\ezee-app.exe'
$run = Join-Path $env:TEMP ('ezee-four-tools-' + [guid]::NewGuid())
foreach ($profile in 'max','blender','maya') {
    python tools/verify_profile_modeling.py --binary $editor --profile $profile --output "$run/$profile"
    if ($LASTEXITCODE) { throw "Fixture stopped under $profile" }
}
python tools/profile_modeling_oracle.py --binary $editor "$run/max/report.json" "$run/blender/report.json" "$run/maya/report.json"
```

No user settings, user projects, project history, or render assets are changed. This exercises one finite modeling workflow; it does not establish reader speech, expert usability, navigation performance, or all hotkey bindings.
