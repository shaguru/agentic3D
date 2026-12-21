# 0036 — Human onboarding and roadmap evidence

Date: 2026-10-29

## Decision

Add a small in-app getting-started guide, reachable from the welcome dialog,
toolbar, Keymap menu, or `--guide`. The guide reads the effective profile's
bindings, including user overrides and unbound actions, and the navigation
profile. It describes creating, selecting, modeling, saving, rendering, and
keying without altering the scene. Escape closes the guide; F3 opens search.
The welcome profile choice must survive between input frames and is persisted
only when the user starts.

The portable package includes `START_GETTING_STARTED.cmd` and separate Max,
Blender, and Maya transition pages. The roadmap is reconciled with source and
existing validation evidence; completed implementation is distinguished from
human usability and supported release acceptance. Raw checkbox counts are
bookkeeping because the document includes principles, non-goals, repeated gates,
and future work.

## Alternatives

Static shortcut text would become wrong after overrides. A long tutorial or
new dependency would add maintenance without improving first-use orientation.
The compact guide uses the existing egui controls and effective keymap data.

## Verification boundary

Focused egui tests cover profile bindings, override/unbound display, and guide
controls. `--smoke-help` captures the real GPU guide and checks that committed
summary and history remain unchanged. Its `.help.json` report explicitly marks
`native_os_input: false`. Package verification exercises the shipped CMD
launcher from a fresh extraction path containing spaces.

The Windows computer-use helper discovered the running window but failed both
initial capture and fresh-window recovery on 2026-10-29. No OS input was sent;
`artifacts/human-ready-native/os-input-attempt.json` records the exact errors.
Complete OS input workflows, accessibility, expert reviews, performance targets,
and supported publication remain open. See `docs/ALPHA_READINESS.md` and
`docs/ROADMAP_AUDIT.md`.
