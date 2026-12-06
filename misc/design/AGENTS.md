# design workspace

This is the QuickPost project layer for interface design. The shared design module at `<config>/misc/modules/design/` chooses one intent and hands the request here. Do not open that module again, and do not call its skill again.

There is no local lessons guide. Do not invent lesson paths or copy rules from another repository.

This file holds the hard gates only. Intent files add the sequence.

## Start here

The router is `<repo>/.agents/skills/design/SKILL.md`. It routes to one intent:

- **make** — `<repo>/misc/design/intents/make/README.md`
- **revise** — `<repo>/misc/design/intents/revise/README.md`
- **verify** — `<repo>/misc/design/intents/verify/README.md`
- **study** — `<repo>/misc/design/intents/study/README.md`

## Nested files

- Load the chain, root first: this file, then the intent file the request names. A nested file only adds or overrides.
- Cross-file references use root-anchored repo tokens, never relative chains.
- Do not open a second intent for the same request.

## Records

One record per surface, at `<repo>/misc/design/<slug>/`. `<repo>/misc/design/PROJECTS.md` is the index. The shape is in `<repo>/misc/design/projects/README.md`.

## Providers

No external providers. `<repo>/misc/design/providers/README.md` is the index. A backend is added later with `extend` (`target: provider`). Gates for using one live here, not in that index.

## Authority

The user approves direction for a surface before any product code changes. The current QuickPost UI in `apps/desktop` is the surface being changed, not a mock to replace wholesale.

## Approval

- **make** and **revise** stop before implementation until the user has approved the direction for that surface.
- **verify** is read-only. A requested fix is a separate **revise**.
- **study** records principles only. It does not approve a build.

## Product gates

- The interface is the native GPUI app in `apps/desktop`. Do not treat a screen as a web page.
- Change only the surface named in the request.
- Keep the existing palette and compact composer unless the user asks to change them.
