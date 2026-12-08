# Intent: revise

A change to an existing QuickPost surface.

## Read first

`<repo>/misc/design/AGENTS.md`. The current UI in `apps/desktop` for that surface.

## Sequence

1. Name the surface. Open `<repo>/misc/design/projects/<slug>/` or create it from the current UI, with `BRIEF.md`, and index it in `<repo>/misc/design/PROJECTS.md`.
2. State the change against the current UI. Put undecided points in `BRIEF.md`.
3. If the user has not given direction, ask once, then stop.
4. When the user approves the direction, record it in `DECISIONS.md`. Implementation is a separate task after that approval.

## Gates

- Do not write product code in this intent before the direction is approved.
- Do not expand the change to other surfaces.

## Handoff

- On success, with approval recorded → implementation can start outside this intent
- Direction missing → stop and ask
- The request is only an audit → **verify**
- The request is only to learn from a reference → **study**

## Never

- Restyle the composer while revising one control, unless the user asked for that.
- Treat a study note as approval to build.
