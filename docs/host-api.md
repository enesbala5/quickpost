# Quickpost module protocol v1

A publisher isn't a social network: it is the implementation that handles a destination (platform + account). Quickpost ships with the `zernio` publisher and the `x:default` destination. Removing or replacing it doesn't affect the editor, local draft, or CLI.

## Author a publisher

Start with [the local example](../examples/local-publisher/) and [JS author SDK](../sdk/js/). The SDK is optional: a Python script, shell tool or compiled executable can implement the exact same protocol.

```json
{
  "version": 1,
  "id": "my-publisher",
  "type": "publisher",
  "name": "My Publisher",
  "methods": [{"id":"post","label":"Post","schedule":true}, {"id":"draft","label":"Draft","schedule":true}],
  "command": ["node", "index.mjs"],
  "targets": [
    {"platformId": "x", "accountId": "personal", "label": "X", "accountLabel": "@example", "icon": "𝕏"}
  ]
}
```

Save this as `quickpost.json` alongside the executable/entrypoint. `quickpost module link /path/to/directory` trusts that local directory. The host runs the command with the module directory as its working directory, passing the argument vector literally (no shell). Use a program on PATH or an explicit `./script`. Declared targets appear in the composer and `quickpost target list`. Optional `limit` advertises a simple character limit suitable for a raw Unicode count; omit it for destinations with weighted URL/emoji rules. Optional `accountLabel` is a display name or handle for the composer; it does not affect routing. X and Karakeep have built-in brand icons; other destinations use text icons. Use `my-publisher:x:personal` when multiple modules offer the same destination.

Declare actions in display order; the first is the default. Each needs a unique `id` and a nonempty `label`; `schedule` defaults to false. Omitted or empty `methods` means no runnable actions. `transform` and `status` are reserved IDs. For example, `{"id":"spawn","label":"Start agent"}` handles `quickpost run my-publisher spawn`. Return `{"status":"completed","reference":"job-id"}` for confirmed custom actions; the host preserves the buffer.

For compatibility, the host also reads v1 publisher manifests with `methods` as a list of `"post"` and/or `"draft"` strings. These actions do not advertise scheduling, and `post` is the default when both are present. Use action objects for new manifests.

### One method per invocation

The process reads **one JSON envelope from stdin through EOF**, writes **one JSON envelope to stdout**, and exits. Do not write logging, prompts or progress to stdout. Keep responses small. The host bounds runtime, input and output; it does not retry the command. The protocol is internal to a trusted local machine: media paths are files, not public URLs. Modules are **not sandboxed** and inherit the user's process environment. Do not echo credentials, drafts or raw service responses in errors.

```json
{
  "version": 1,
  "method": "post",
  "input": {
    "requestId": "791c4a14-5032-4022-bacc-19f7df3c15ac",
    "target": {"platformId": "x", "accountId": "personal"},
    "text": "Shipping tomorrow.",
    "media": [{"path": "/absolute/managed/image.png", "mime": "image/png"}],
    "schedule": {"at": "2030-04-12T09:00:00+02:00"}
  }
}
```

`media` is ordered and may be empty. `schedule` may be **absent** on either publisher method. Pass the `requestId` to the upstream idempotency mechanism when available. Your provider owns uploading, mapping accounts and executing the post. The host does not know provider-specific flags or network APIs.

| Method | Behavior | `result` |
| --- | --- | --- |
| `draft` | Explicit provider draft. With a schedule, save intent only: never submit or enqueue. Local typing/autosave does **not** invoke this method. | `{"status":"draft","reference":"draft-id"}` |
| `post`, no schedule | Submit now. Only report `published` after confirmation for this target. | `{"status":"published","reference":"post-id","url":"https://…"}` |
| `post`, with schedule | Schedule remotely. Do not use a local timer or silently publish a past time. | `{"status":"scheduled","reference":"remote-id","at":"2030-04-12T07:00:00Z"}` (confirmed time with offset and reference required) |
| `post`, not confirmed | Service accepted the request but publication/scheduling is not confirmed. | `{"status":"accepted","reference":"job-id"}` |

Successful envelope: `{"ok":true,"result":{...}}`. On failure return `{"ok":false,"error":{"code":"configuration","message":"Set MY_PROVIDER_TOKEN."}}`. Use **`outcome_unknown`** when the request may have reached the destination, e.g. the connection broke after send. A malformed response or host crash during a post is also treated conservatively. An accepted/uncertain action protects the same draft revision against a second call. Reconcile at the provider before intentionally editing/resetting it. Only a confirmed `published`/`scheduled` clears the draft and plays a success animation. `reference`, `url`, and `at` are optional where not specifically required above.

### Other module types

- `type: "transform"` exports `transform(input)` → `{"text":"replacement", "media":[...]}`. Omit `media` to keep the originals. Return only proposals; applying the result is a separate host action. New image paths are imported into draft storage. [Example](../examples/trim-text/).
- `type: "status"` exports `status(input)` → `[{"text":"25 / 180", "tone":"normal"}]`. The popup renders the items; `warning` or `error` can emphasize a constraint. Modules must not publish from `status` or `transform`. [Example](../examples/char-count/).

## Rust host API

`quickpost_core::App` is the interface used by both binaries. `App::open()` uses XDG paths (`QUICKPOST_HOME` overrides both); `App::at(root)` isolates embedded callers and tests. Methods return `anyhow::Result`.

| Group | Methods |
| --- | --- |
| Local draft | `snapshot()`, `save(draft)`, `reset(revision)`, `import_image(&Path)`, `import_bytes(&[u8])`. Media are copied; `save` and `reset` check the working revision. Stale writes return `Conflict`. |
| Destinations / modules | `modules()`, `link(dir)`, `unlink(id)`, `select(&mut draft, selector)` |
| Submit | `submit(revision, method_id)`, `last_receipt()`. A shared operation lock serializes submissions and writes across processes. Never call potentially blocking provider code on the GPUI thread. |
| Extensions | `transform(id, &draft)` returns a preview; `status(id, &draft)` returns footer items. |

See [the types](../crates/core/src/types.rs), [acceptance tests](../crates/core/tests/application.rs), and `quickpost --skill` for executable examples and the public CLI behavior.
