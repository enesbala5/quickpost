---
name: design
description: Route a QuickPost interface design request to the local design workspace. Picks one intent, then reads only that intent's entry under the workspace. Use for a new or changed QuickPost surface, a read-only UI check, or studying a reference for this app.
---

# design

This skill only picks an intent and the one file to read next. Hard gates and records live in `<repo>/misc/design/`. Do not restate them here.

This is the QuickPost project layer. The shared design module at `<config>/misc/modules/design/` hands work here after it has chosen an intent. If that handoff already named the intent, read that intent file and do not choose again. If this skill is entered directly, pick one intent below.

Resolve `<repo>` as the working repository root. Read the hard gates first: `<repo>/misc/design/AGENTS.md`.

## Pick one intent

| The user wants | Intent | Read |
| --- | --- | --- |
| A new QuickPost screen, panel, or control | **make** | `<repo>/misc/design/intents/make/README.md` |
| To change or continue an existing QuickPost surface | **revise** | `<repo>/misc/design/intents/revise/README.md` |
| To check a QuickPost surface without editing it | **verify** | `<repo>/misc/design/intents/verify/README.md` |
| To study a reference and capture principles for this app | **study** | `<repo>/misc/design/intents/study/README.md` |

Ambiguous between two intents → ask once. Do not load a second intent for the same request. **verify** is read-only and hands a fix to **revise**.

Stop after naming the intent and reading its file. The intent file and `<repo>/misc/design/AGENTS.md` own approval and any next step.
