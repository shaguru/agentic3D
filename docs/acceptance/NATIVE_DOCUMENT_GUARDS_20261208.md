# Native document guards: Windows acceptance, December 8, 2026

**Passed on the retained Windows x64 editor.** The [completed native run](../../artifacts/native-document-guards-20261208/windows-3/report.json) records 30 real pointer and keyboard actions on two disposable projects. On December 9 the retained executable's SHA-256 still matched the report: `6be807a4f4c2e3818004ba4149feedd8b64a1141f6dac0d71b978b42094b58b2`. Windows x64 is the only currently packaged native target in the [support policy](../SUPPORT_POLICY.md).

| Action | Observed result |
|---|---|
| Duplicate, open a different file, then click Cancel | The confirmation appeared and Cancel restored the dirty source with the same project ID, revision, digest, object count and journal. |
| Try saving over the file queued for Open, then try a path under a regular file | Each produced a visible refusal. Both left confirmation open with all changes intact. The runner checked that neither project nor the obstruction was changed on disk. |
| Correct the path and choose Save and continue | The editor opened the queued target clean. Independent CLI inspection of the saved source matched the previously unsaved content digest. |
| Modify the target and choose Discard and continue | The original source reopened with its saved edits; the target file remained byte-for-byte unchanged. |
| Modify the source, press Alt+F4, then Escape | The Close confirmation appeared. Escape kept the dirty document open with its revision, digest, object count and journal intact. A second close with Discard exited normally, removed the bridge, and preserved both files. |

The [test runner](../../tools/verify_native_document_guards.py) reads scene state and history through the bridge, checks UI labels, and guards input using foreground window and process identity. The [preflight](../../artifacts/native-document-guards-20261208/preflight/report.json) validates the fixtures. The [first attempt](../../artifacts/native-document-guards-20261208/windows-1/report.json) stopped before input when the foreground guard tripped. The [second attempt](../../artifacts/native-document-guards-20261208/windows-2/report.json) verified dirty Open and Cancel but found two unnamed text fields. The completed run used the save field beneath the visible modal label. This evidence covers the candidate editor on the reference Windows host; repeat it when adding a native platform or qualifying a new release.

On December 9 the source gave the modal text field its own accessible name, `Save current document to`, explicit caption relationship and focus outline. The AccessKit regression verifies its role, name and current path separately from the background Project field. This change was not in the retained executable or tested with reader speech.

```powershell
$out = Join-Path $env:TEMP ('ezee-document-guard-' + [guid]::NewGuid())
python tools/verify_native_document_guards.py --binary I:/EZEE_3D_builds/target-next/release/ezee-app.exe --cli I:/EZEE_3D_builds/target-next/release/ezee.exe --output $out
```

Use `--preflight` with a new output directory to check only the disposable fixtures without opening the editor. The program refuses to send input when its owned editor is not foreground; leave other applications alone if that guard trips.
