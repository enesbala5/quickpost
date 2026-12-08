# Intent: verify

A read-only check of a QuickPost surface.

## Read first

`<repo>/misc/design/AGENTS.md`. The current UI for the named surface.

## Sequence

1. Name the surface and the question being checked.
2. Compare the current UI with the approved notes in `<repo>/misc/design/projects/<slug>/` when that record exists.
3. Report what holds and what does not. Do not edit product code or the record.

## Gates

- This intent does not change files.
- A fix the user wants after the report is a new **revise** request.

## Handoff

- On success → done
- A change is requested → stop and name **revise**

## Never

- Edit the UI while auditing it.
- Turn findings into implementation in the same turn.
