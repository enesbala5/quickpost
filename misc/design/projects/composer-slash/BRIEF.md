# Composer slash menu

Status: direction approved. See DECISIONS.md.

The compose screen's `/` menu. It filters composer actions (`/attach`, `/schedule`, and the rest) without sending a post.

## Constraints

- One writing field. The characters being typed, such as `/atta`, stay in that field.
- Esc leaves the saved draft unchanged. The window does not resize while the menu is open.
- Keep the current palette and compact composer.

## Out of scope

- Command list, shortcuts, and what each command does.
