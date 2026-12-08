# Intent: make

A new QuickPost screen, panel, or control that does not already exist.

## Read first

`<repo>/misc/design/AGENTS.md`.

## Sequence

1. Name the surface in a short slug. If `<repo>/misc/design/projects/<slug>/` does not exist, create it with `BRIEF.md` and add one line to `<repo>/misc/design/PROJECTS.md`.
2. Write the request into `BRIEF.md`: what the surface is, what it must not change, and what is still undecided.
3. If the user has not given direction, ask once, then stop.
4. When the user approves the direction, record that approval in `DECISIONS.md`. Implementation is a separate task after that approval.

## Gates

- Do not write product code in this intent before the direction is approved.
- Do not restyle existing screens as part of making a new one.

## Handoff

- On success, with approval recorded → implementation can start outside this intent
- Direction missing → stop and ask
- The request is a change to an existing surface → **revise**

## Never

- Implement from an unapproved brief.
- Open another intent in the same turn.
