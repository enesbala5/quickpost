# Quickpost CLI automation manual

Quickpost keeps one local, revision-checked draft shared with its GPUI composer.
Use `quickpost --help` and `<command> --help` for the installed command names and
flags. `quickpost --skill` prints this manual without opening state or a display.
`quickpost --skill --json` returns the manual as a JSON result string.

## Commands

- `quickpost compose [--text TEXT] [--image PATH ...] [--target SELECTOR] [--schedule TIME] [--replace]`
- `quickpost buffer show|set|reset` (`set` takes the same content flags)
- `quickpost run CONNECTOR METHOD [--target SELECTOR] [--schedule TIME] [--text TEXT] [--image PATH ...]`
- `quickpost target list|select SELECTOR`; `quickpost module list|link DIRECTORY|unlink ID`
- `quickpost transform ID [--apply]`; `quickpost status ID`; `quickpost receipt`

`quickpost toggle` is the Hyprland shortcut command; it shows or hides the composer without publishing.
No subcommand is equivalent to `compose`. `compose` and `toggle` need Hyprland, hyprctl
and quickpost-ui (use `scripts/quickpost` on NixOS). The other documented commands work headlessly. State isolation
for tests/automation is available through QUICKPOST_HOME; otherwise core uses
its normal XDG directories. Never point tests at your real state.

## Local editing and safe prefill

`buffer show` returns text, managed image paths, publisher, target, optional
schedule and revision. `buffer set` updates only supplied fields: `--text` replaces
text verbatim, repeated `--image PATH` imports managed copies and appends them,
`--clear-images` removes attachments before adding new ones, `--schedule TIME`
sets intent and `--clear-schedule` removes it. `--text ''` clears text. Set with
no fields is an error. Shell metacharacters in text or paths remain literal
process arguments; Quickpost never constructs a shell command from them.

`compose` alone opens/focuses the existing draft. Prefill refuses a draft with
any text (including whitespace), images or schedule unless `--replace` is
explicit. `--replace` discards those contents before applying supplied fields;
it preserves the selected publisher/target unless `--target` changes it.
Replacement is one revision-checked save, not a reset/save pair. Selection alone
is not considered nonempty. Prefill is committed BEFORE launch/focus, so a
launch failure leaves it saved: inspect `buffer show`, then retry plain `compose`
without reapplying the prefill. Compose NEVER publishes.

Hyprland launch/focus matches the exact `quickpost` app ID, not a title. A runtime
lock serializes launches and visibility changes. `compose` restores and focuses
the resident window or starts it if needed. `toggle` parks a shown window and
restores a parked one. The UI rereads shared revisions when focused; no text
travels in a shell command, compositor exec request or ad-hoc IPC message.

`buffer reset` explicitly clears the local draft through core, using its current
revision; it never deletes your original image files. Concurrent edits fail
rather than silently overwriting a newer draft. Inspect and deliberately reapply
changes after a conflict; do not blindly retry a submission.

## Target and modules

`target list` lists linked modules/destinations plus the active target.
`target select SELECTOR` preserves text, images and schedule. SELECTOR can be
`publisher:platform:account`, `publisher:platform`, or an unambiguous platform,
for example `zernio:x:default` or `x`. Core owns resolution and validation.
An ambiguous or unavailable selector is an error, not an arbitrary fallback.
The initial logical selection is `zernio:x:default`.

`module link './my module'` trusts a local module directory containing
quickpost.json. Linked modules execute local code: inspect them first. `module
list` discovers publisher, transform and status IDs and their manifest targets.
`module unlink zernio` is supported and does not select a different publisher.
Submitting with a missing publisher fails without clearing the draft.

`transform ID` previews a proposed draft without saving or posting; `--apply`
explicitly commits it against the previewed revision. `status ID` returns footer
items (text and tone) without saving or posting.

## Explicit submission and receipts

`run CONNECTOR METHOD` runs only an action declared in `module list`. For example, `run karakeep save` creates a private bookmark and retains the local buffer on `completed`. Supply `--target` if the connector has several destinations and none is selected.

`run zernio draft` invokes ONLY Zernio's `draft` method. It is an
explicit save-to-provider action, not local autosave; a schedule records intent
and must not enqueue a post. No compose/set/reset/target command calls a provider
submission method.

`run zernio post` invokes Zernio's `post` method on the current revision.
Optional field changes are saved first, so provider failures preserve the
intended draft. Without a schedule it publishes now; with one it schedules
remotely. TIME is an RFC 3339 instant with explicit offset, for example
`2030-04-12T09:00:00+02:00`. Core/provider reject invalid or past times rather
than treating them as publish-now. Scheduling must not require Quickpost to
remain running. `run zernio post --clear-schedule` explicitly removes an existing schedule
and then publishes now. Never use this as a speculative validation command.

A receipt has `status` and optional `reference`, `url`, `at`. Only confirmed
`published` or `scheduled` clears the matching draft revision. `draft`,
`accepted`, `unknown`, errors and pending outcomes are NOT confirmed success.
Never blindly retry an accepted or unknown outcome: inspect `quickpost receipt`
and reconcile with the provider first. A persisted uncertain/accepted submission
can block another attempt to prevent duplicates. `receipt` returns the most
recent receipt or null if none is recorded; it never submits or opens a browser.

## JSON and exits

`--json` is global and may precede or follow subcommands. Success goes to stdout
as one JSON document: `{"ok":true,"result":...}`. Failures go to stderr as
`{"ok":false,"error":{"code":"...","message":"..."}}`, with no success
output. Runtime failure exits 1; invalid CLI usage exits 2; success/help/version
exit 0. With `--json`, help/version return a result string too. Without it,
errors are human-readable and normal command results are pretty-printed JSON.
Do not depend on exact human-readable error messages.

Core models retain their serde names: target/destination keys are `platformId`
and `accountId`; manifests use `type`, not `kind`. Optional core fields may be
omitted. CLI result wrappers include `action`/`draft` for compose,
`applied`/`draft` for transform and `linked`/`unlinked` for module changes.
`receipt` returns the receipt directly as result (or null).

Error codes: `usage` for clap errors, `conflict` for a stale draft revision,
`outcome_unknown` for core uncertainty/pending-submission errors, otherwise
`operation_failed`. An error is not proof that nothing happened remotely.
Do not retry `post` automatically, even when its error looks transient.

## Headless examples (post is deliberately explicit)

```sh
quickpost buffer show --json
quickpost buffer set --target x --text 'Shipped it' --image './before and after.png' --json
quickpost transform example --json          # preview only
quickpost run zernio draft --json                 # explicit provider draft, never post
quickpost run zernio post --schedule '2030-04-12T09:00:00+02:00' --json
quickpost receipt --json
```

The final post example contacts the configured provider. Tests must instead
link a local fixture publisher and isolate QUICKPOST_HOME; never test using
live credentials, remote posts, or a real GUI.
