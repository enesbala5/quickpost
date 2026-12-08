# design workspace

QuickPost interface design, as a project layer under the shared design module.

The shared module at `<config>/misc/modules/design/` selects one intent and hands the original request here. This folder owns QuickPost gates, the intent sequence, and per-surface records. It does not restate that module.

After the shared handoff, read `<repo>/misc/design/AGENTS.md` for the QuickPost gates, then open only the local entry for the selected intent below. Do not choose an intent again.

## Intents

- **make** — `<repo>/misc/design/intents/make/README.md`
- **revise** — `<repo>/misc/design/intents/revise/README.md`
- **verify** — `<repo>/misc/design/intents/verify/README.md`
- **study** — `<repo>/misc/design/intents/study/README.md`

## Layers in use

- projects/ — one record per surface. Shape in `<repo>/misc/design/projects/README.md`. Index in `<repo>/misc/design/PROJECTS.md`.

## Providers

`<repo>/misc/design/providers/README.md` declares external backends. None are declared.

## Records

One record per surface at `<repo>/misc/design/projects/<slug>/`. Keep `<repo>/misc/design/PROJECTS.md` current.

## Lesson consumption

`<repo>/misc/design/CONSUMED-LESSONS.yml` stays empty until a lesson materially informs a change. There is no local lessons guide.

## Findings

`<repo>/misc/design/LEARNINGS.md` holds conclusions from real work.

## Not yet needed

- pipeline/ — no stage sequence until one is approved
- rules/ — no separate rule files until a lesson informs one
- references/ — no example gallery until a finished surface should be kept as an example
