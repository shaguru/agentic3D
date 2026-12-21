---
name: Bug report
about: Report a repeatable problem in the editor or automation tools.
title: ""
---

<!-- For suspected vulnerabilities, contact the owner privately as described in SECURITY.md. Do not paste bridge descriptors, tokens, original projects or journals. Inspect any log excerpts or screenshots for private paths, names and images. -->

**What happened, and what did you expect?**

**Smallest steps that reproduce it**

1. Start with a new scene or name a bundled starter scene.
2. Describe the selection, frame and modifiers that matter. List the exact actions or a minimal synthetic command sequence.
3. Say how often it reproduces and whether Undo, reopening the file, or retrying changes the result.

**Build and entry point**

- Build/package identifier or local source revision, plus OS version:
- Editor: keymap (3ds Max, Blender, Maya, or EZEE), relevant overrides, and whether a tool preview or dialog was open. For a viewport issue, include GPU, driver and backend if known.
- Automation: CLI/Python/MCP, headless service or live editor bridge, and client version if known. Include the command or tool name and returned error code if applicable.
- For input issues: actual mouse/keyboard, injected events, native action, or headless command?

**Optional evidence**

A reviewed excerpt or a fresh, synthetic reproducer is usually enough. See `docs/SUPPORT_POLICY.md` for the project's reporting guidance.
