# Records

One record per QuickPost surface. This folder holds the shape only. Records live at `<repo>/misc/design/<slug>/`.

## Slug rules

- Immutable, lowercase kebab-case. The human name is a field inside the record.
- Do not rename a slug. Add an alias in `BRIEF.md` instead.

## Record shape

- `BRIEF.md` — what the surface is, constraints, open questions, and any principles captured by **study**
- `DECISIONS.md` — direction the user has approved

## Index

`<repo>/misc/design/PROJECTS.md` lists one status and one line per surface. It is for discovery, not approval.
