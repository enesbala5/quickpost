# Quickpost v0.1 — composer brief

[Issue #1](https://github.com/enesbala5/quickpost/issues/1) · Design brief and acceptance criteria. The implemented interfaces are documented in the [module protocol](../../docs/host-api.md) and `quickpost --skill`; see the [README](../../README.md) to run the app.

## What ships

`Super+Shift+T` toggles a single bottom-centered `520×200` GPUI composer on Hyprland. It is pinned and focused when shown, and stays loaded when hidden. Type, paste a screenshot, paste an existing local image path or attach an image; the composer renders the image, not its filename. The CLI can open and prefill the same popup or explicitly submit without a GUI. Publish now or schedule through one connected X account. A scheduled post does not need Quickpost to stay open. No feed, calendar, account setup UI, marketplace or custom backend.

One local draft survives `Esc`, restart and provider failure, including its images, selected target and intended schedule. Keep app-owned attachment copies so clipboard content or an original file going away doesn't break the draft. Clear only on confirmed success or explicit reset; reset never deletes the user's original files. An example transform and an extensible footer count are enough for v0.1; no built-in AI service required.

## Publisher is not destination

Zernio is the default configured **publisher**; X is the first **destination**. Zernio uses exactly the same public interface as a replacement. Unlinking it is supported: the editor still opens, and submit reports that the selected target needs a publisher rather than silently selecting another account. No credentials are bundled. Adding another publisher for X must not require modifying the composer. Likewise a publisher can advertise more than one destination.

The footer shows a clickable **Draft ▾ / Post ▾** mode control and the active channel badge. Select a destination via the channel control, the targets picker, or keyboard (`Ctrl+Tab`, `Alt+←/→`). Switching preserves text and images and recalculates counts and constraints for the new target. Use provider-supplied display names/icons with an accessible text fallback. Only X needs to work at launch; multiple destinations appear in the picker. Treat this as switching one active destination, not cross-posting.

## Module boundaries (proposed)

| Piece | Owns | Does not own |
| --- | --- | --- |
| `core` | Draft, media reference, target, schedule and result types | GPUI, CLI flags or network clients |
| `app` | Typed state owners (`DraftStore`, `ModuleRegistry`, `SubmissionService`), commands and observable snapshots | Widget layout or Zernio branches |
| `modules` | Manifest discovery, protocol version, typed method dispatch, process errors | Platform rules or theme |
| `providers/zernio` | Credentials, target metadata, media upload, provider drafts, posting, scheduling and receipts | The user's local draft or popup placement |
| `ui` | GPUI composer, destination picker, attachments, scheduling; shared badge, key hint, footer and receipt components | A second posting path |
| `cli` | Compose, draft, post and module commands; `--json`, `--help`, `--skill` | A second store or validator |
| `platform/hyprland` | Example binding/window rule and transport to focus/prefill the running composer | Posting logic |

Use Rust for the host and GPUI, not as a requirement for extensions. These boundaries need not each be a crate. The UI and CLI dispatch the same application commands, and CLI-only operations do not require a display server.

### Authoring a publisher

`quickpost module link ./my-module` registers a trusted local manifest and executable. Declare a version, module ID, provider type and available targets (stable platform/account IDs, human label, icon and constraints). No hard-coded platform enum in the UI. Use versioned JSON over stdin/stdout; provide a JS/TS adapter so authors export functions instead of hand-writing a protocol loop. No automatic execution from downloaded projects; linked scripts are not sandboxed.

```ts
// Sketch of the public author interface; the host supplies JSON-safe data.
interface Publisher {
  type: 'publisher';
  draft(input: PostInput): Promise<DraftReceipt>;
  post(input: PostInput): Promise<PostReceipt>;
}
interface PostInput {
  requestId: string;
  target: { platformId: string; accountId: string };
  text: string;
  media: { path: string; mime: string }[];
  schedule?: { at: string }; // RFC 3339 instant with offset
}
```

- `draft(input)` prepares/saves a provider draft on explicit invocation; it must **never enqueue or publish**, even with `schedule`. The optional time records intent. A draft receipt is `{status: 'draft', reference?: string}`. Local autosave does not call this method. With Zernio, an explicit invocation creates a remote draft.
- `post(input)` publishes without `schedule`, or schedules remotely with it. A receipt distinguishes `published` (may carry a URL), `scheduled` (confirmed time and provider reference), and `accepted` (not yet confirmed as either). Errors have a stable code, message and, where known, outcome. Never blindly retry an unknown submission. Reject past times instead of treating them as publish-now.
- Typed modules for `transform` and `status` have narrower contracts: draft snapshot → proposed text/media replacement, or draft snapshot → footer items such as `{text: '25 / 180', tone: 'normal'}`. A transform is explicitly applied/discarded and never posts. The counter uses the destination's actual rule, not a hard-coded 180.

[Zernio's API schema](https://zernio.com/openapi.json) exposes `/v1/media/presign` for upload and `/v1/posts` for drafts, publish-now and scheduled submissions. Its explicit `isDraft: true` is distinct from `scheduledFor`; sending a timestamp alone can enqueue a post. Inspect per-target status, not just HTTP success. Test live submission only with separate authorization.

## Keyboard and CLI

Use a rounded, icon-only channel strip with a sliding active pill and destination labels on hover. Keep the other footer hints quiet: **Ctrl ↵ Post · Esc · ⇧Tab Mode · Ctrl+Tab Channel**. Change Post to Schedule when a time is set, or Draft when mode is Draft. `F1` expands the full keymap in place; picker/reset states show their own hints. No hover-only shortcuts. Proposed bindings:

| Action | Behavior |
| --- | --- |
| `Enter` / `Ctrl+Enter` | Newline / submit using the current mode (Draft saves remotely; Post publishes or schedules). |
| `Shift+Tab` | Cycle Draft ↔ Post. The mode control is also clickable (label + chevron). |
| `Ctrl+Tab` | Cycle the active channel/destination. |
| `Ctrl+Shift+Enter` | Open date/time picker, display timezone, return to compose before submit. |
| `Alt+←` / `Alt+→` | Switch destination. `Tab` also reaches controls, attachment removal, transforms and actions. |
| `Esc` | Back out of the picker, or hide the composer; keep the draft. |
| `Ctrl+C` | Copy selected text. With nothing selected, show **Reset draft? Enter reset · Esc keep** before clearing text, attachments and schedule. This binding is for the popup, not the terminal. |

Support clipboard image bytes, file URIs and standalone existing image paths (including spaces). Paths embedded in prose or missing files remain text. Keep previews faithful; dither is a UI treatment, not a media transform.

```sh
quickpost --skill
quickpost compose --target x --text 'Shipped it' --image './before and after.png'
quickpost draft show --json
quickpost post --target x --schedule '2030-04-12T09:00:00+02:00' --json
quickpost module unlink zernio
```

`compose` opens/focuses and never publishes. CLI prefill must not silently overwrite a nonempty draft. Explicit `post` works headlessly on the current draft; posting immediately versus at a time is one command, not two provider methods. Document target selection, side effects, receipt states and structured errors in the installed `--skill` manual.

## Motion and reference direction

![A quiet charcoal composer alternates between a hand-inked check and clock at the center of the panel](post-feedback.svg)

One matte near-black surface (`#111211`), a hairline edge (`#30312e`), soft chalk text (`#d2d1ca`). No title bar, card within a card, colored success badge or permanent tool shelf. The writing surface gets the space. Keep the destination badge flat and monochrome; attach thumbnails, counters and extra controls only where useful. If used, dither stays at the outer edge, never behind text or images.

Only **confirmed** publication or scheduling replaces the editor with a receipt. Draw one slightly irregular, round-ended 30 px mark in muted stone (`#aaa9a1`, 3.7 px stroke) at the center of the panel. The check is one gesture; the clock is a loop followed by the hands. Beneath it, just **Posted to X** or **Scheduled · Fri 09:00 UTC** using the confirmed local date/time and zone. Draw for 350–450 ms, hold for about two seconds, fade mark and caption together over 280 ms. Play once; the reference alternates outcomes only for comparison. In reduced motion, show the complete labeled mark without drawing or fading. Expose the result as accessible status text. While pending, use a quiet text status; accepted, unknown and failed results never get the completion animation or clear the draft.

- Motion references: [Line MD · animated confirm](https://icon-sets.iconify.design/line-md/confirm/) for a single stroke resolving; [Lucide Animated · clock](https://lucide-animated.com/icons/clock) for hand motion. The preview uses original ink paths; render the reveal natively in GPUI without a web animation runtime.
- Refero: Zed's **A ruled workbench** (style `e2010bdd-9e68-4467-970d-2b759356b5b8`) for hairline rules and compact controls, [Raycast](https://refero.design/pages/d907406e-b209-461b-a53a-bf87e3c406b6) for keyboard cues, [X](https://refero.design/pages/b5a863cb-d640-4077-8927-ba55ff638b7a) for the action row and [B150's publication receipt](https://refero.design/pages/713cb129-3336-42b8-bc3b-563784ef0be6) for pairing an icon with an explicit outcome. [Clearful's focus view](https://refero.design/pages/b6060a93-4ebe-4888-8e28-ca3bc0abb596) informed the dark writing surface and empty space, not its floating formatting palette. Render the receipt in the same panel, not another modal.

## Acceptance checks

1. From an installed build, unlink Zernio and link a fixture publisher that advertises X and Threads. Switch targets on the same draft. Its text, images, placeholder, limits and active indicator agree in the popup and CLI; no rebuild or account needed.
2. Send identical fixtures through GPUI and headless CLI. The fake publisher sees equivalent inputs; a `draft` with a time never submits. An explicit `post` with a time returns a scheduled receipt. Unlink the fixture and both clients report the missing publisher.
3. Paste a clipboard image and an image path; dismiss and restart. Both thumbnails survive, copying selected text does not clear the draft, and reset removes only draft-owned copies.
4. Use fixture results to exercise published, scheduled, accepted, error and unknown. Only the first two play their distinct success animation; no duplicate submit while waiting. The count and example transform work against the replacement publisher too.

**Decision:** Autosave is local. `quickpost draft save` explicitly creates a provider draft; only `post()` may actually publish or schedule.
