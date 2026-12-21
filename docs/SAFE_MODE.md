# Recover the editor with safe mode

If a shortcut no longer works or the saved layout makes the editor difficult to use, close the editor and start one session with factory settings. In PowerShell, from the directory containing `ezee-app.exe`, run:

```powershell
.\ezee-app.exe --safe-mode
```

To open an existing scene in that session:

```powershell
.\ezee-app.exe --safe-mode --project "D:\Scenes\chair.ezee"
```

Look for **Safe mode** in the status bar and **Keymap: 3ds Max**, the editor’s factory starting preset. You can switch to Blender, Maya or EZEE from the preset menu. The shortcuts and mouse navigation start with the shipped bindings. Changes to preferences, shortcuts, snapping and workspace layouts last only until you close the editor. Normal startup then loads your previous settings again. No reset or deletion is required.

Safe mode skips the preferences file, shortcut override file and saved layouts, including malformed files. `--settings` can still point to a particular installation’s settings location to find its adjacent `recovery` folder. Recovery, opening projects, Save and Save As work as usual. Autosave starts with the factory interval of 120 seconds. Use Save As if you want to keep edits in a separate project.

The editor does not load third-party code from an extension folder or from scene files. Safe mode uses only built-in tools and refuses `--agent-bridge`; no external client can attach to this session through the editor bridge. Diagnostic smoke and performance runs need a separate normal launch. See [troubleshooting](TROUBLESHOOTING.md) for other recovery options.
