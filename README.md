# Quickpost

A keyboard-first GPUI composer for Hyprland. Open it, type a thought or paste a screenshot, then post now or schedule without opening a feed. The CLI uses the same draft and publisher functions and can do everything headlessly except open the window. No background scheduler, account setup UI or custom backend.

## Install on NixOS

Run `nix run github:enesbala5/quickpost -- --help` or [install with Home Manager](docs/nix.md) to configure adapters and runtime credentials declaratively.

## Try it without a social account

```sh
scripts/demo --headless   # exercise an offline publisher, transformer and footer module
scripts/demo              # open a disposable GPUI composer; Send cannot post online
```

Both commands use a temporary state directory and remove the Zernio link before testing. The first build downloads dependencies. Requires Node.js 18+, Rust, and (for the popup) a graphical session with Vulkan support. On NixOS the script enters the included dev shell. Elsewhere on Linux install the native build dependencies in [shell.nix](shell.nix) and a working GPU driver. **Hyprland is the supported v0.1 desktop**; the Rust workspace separates the platform-specific integration for future ports.

## Use a real account

1. Build both binaries: `scripts/dev-env cargo build --locked --workspace` on NixOS, or `cargo build --locked --workspace` in a suitable Linux development environment. For the CLI alone, use `cargo build --locked -p quickpost-cli`. On NixOS, use `scripts/quickpost` as the launcher; it supplies the dynamically loaded Wayland/Vulkan libraries as well as the UI binary. On conventional Linux, add the directory containing both binaries to your session's `PATH` (a development build is in `target/debug/`).
2. Connect your X account in Zernio. Provide `ZERNIO_API_KEY` and `ZERNIO_ACCOUNT_ID` to the process environment of the CLI **and the compositor launcher**; `.env` files are not read automatically. Don't commit credentials or put them in module manifests. Zernio is linked by default but not contacted until an explicit provider draft or post.
3. Include [examples/hyprland.lua](examples/hyprland.lua) (Lua) or [examples/hyprland.conf](examples/hyprland.conf) (Hyprlang), then run `hyprctl reload`. On NixOS, use `/absolute/path/to/quickpost/scripts/quickpost toggle` in the binding. The build does not change desktop bindings.

**`Super+Shift+T`** toggles the single bottom-centered composer. It starts at `520×200` and resizes to fit the draft or the current panel without scrolling the whole popup. Click an attachment thumbnail for a larger, image-only view; click **×** or press **Esc** to return. When shown, the composer takes keyboard focus and stays pinned across workspaces on its monitor. The Vicinae-inspired styling uses a square, borderless 85% opaque surface, no compositor animation, and blur if `decoration.blur.enabled` is on. `quickpost compose` always opens or focuses; it never hides the window.

The first open starts GPUI. Hiding parks the same window on the reserved `special:quickpost-hidden` workspace (unpinned until shown again). That keeps one process and renderer in memory for fast reopening, without polling the draft while hidden. Don't bind that special workspace to a shortcut of its own. On NixOS, the keyboard toggle only enters the dev shell on a cold launch.

```sh
quickpost compose --text 'A new build' --image './before and after.png'
quickpost buffer show --json             # local, never publishes
quickpost run zernio draft --json             # explicitly create a remote draft, never enqueue
quickpost run zernio post --json                   # REAL submission of the current draft
# For a new scheduled post (also a REAL submission):
quickpost run zernio post --text 'Tomorrow’s update' --schedule '2030-04-12T09:00:00+02:00' --json
```

A new prefill refuses to overwrite an unfinished draft unless you pass `--replace`. Paste image bytes, a standalone image path (spaces OK), or a local file URI for a preview. Quickpost keeps a private copy; resetting never deletes the original. `Esc` saves locally and hides the popup. The [Hyprland Lua bindings](examples/hyprland.lua) also dismiss it on outside clicks or when you press `Esc` while another window has focus. Hovering or switching focus with the keyboard leaves it open. If you use a custom Lua config, add the dismissal bindings from the example and reload Hyprland; the legacy Hyprlang example only handles `Esc` while focused.

`Enter` or `Shift+Enter` inserts a newline, `Ctrl+Enter` runs the selected connector action, `Shift+Tab` switches mode when the active connector offers multiple actions, `Ctrl+Tab` and `Ctrl+Shift+Tab` switch to the next/previous platform (`Alt+→/←` also works). `Ctrl+1` through `Ctrl+9` select the visible platform tabs from left to right. Returning to a tab remembers its account. Click the account after the method to choose a different one; a publisher with a single method shows its name instead of a method switch. `Ctrl+Shift+Enter` sets the time. `Ctrl+C` copies a selection or asks before resetting.

`F1` (or the **Shortcuts** tip under the empty draft prompt) opens the full keymap in a larger window. Choose **Edit shortcuts**, select an action, and press its new combination. **Save** applies changes across restarts; **Cancel** discards them. **Restore defaults** takes effect only after saving. Escape cancels a recording, then leaves editing, then returns to the draft. Bindings are stored in `shortcuts.json` in Quickpost’s config directory; ordinary text editing and clipboard shortcuts stay fixed.

A confirmed result draws a small check or clock in the middle of the panel. An error banner lets you copy the diagnostic before it dismisses after 3.8 seconds; local save failures and draft conflicts stay visible so you can recover. Set `QUICKPOST_REDUCED_MOTION=1` for a static receipt and no error shake.

Type `/` at the start of the draft or after whitespace to open composer commands. `/attach` comes first, and the keycap on the right of a command shows its current shortcut, if any. Keep typing inline to fuzzy-filter commands without resizing the window. The best match is highlighted: use `↑`/`↓` to move and `Enter` (or click) to run it. Press `Esc` to return without changing the draft. Try `/schedule`, `/targets`, `/attach`, `/tools`, `/mode`, `/shortcuts`, or `/reset`. Reset still asks for confirmation; none of these commands sends a post. Type `//` to insert a literal slash where the menu would open. Slashes inside words and URLs, and pasted text, stay literal.

Errors, pending acceptance, and uncertain outcomes are not successes. The draft is preserved. If a submit outcome is unknown, check Zernio before trying again: a provider can publish even if the connection breaks. `quickpost receipt --json` reports the **last recorded** receipt; it is not a live provider query.

## Extend it

A **publisher** is a module; a **destination** is a platform/account advertised by that publisher. Use `/targets` to pick by name. Providers can declare an `accountLabel` to show the handle in the picker and composer. The default is `zernio:x:default`. Linked modules are **trusted local executables** with access to your files and process environment. Catalog discovery never links or runs a module. There is no sandbox. Link only code you trust.

```sh
quickpost module link ./examples/local-publisher
quickpost target select local-publisher:threads:default
quickpost module unlink zernio          # optional; no fallback account is chosen
quickpost module link ./examples/trim-text
quickpost transform trim-text           # preview; pass --apply to commit
```

- [Publisher example](examples/local-publisher/index.mjs): export `draft(input)` and `post(input)` as regular async functions. Both accept an optional `schedule`; only `post` can submit. The [author SDK](sdk/js/) handles stdin/stdout. Any other language can use the same [versioned JSON contract](docs/host-api.md).
- [Transform](examples/trim-text/) and [status](examples/char-count/) modules can propose text/media replacements or contribute footer items. An AI rewrite belongs in a transform, not the editor or publisher.
- `quickpost --skill` is the installed agent manual: commands, side effects, JSON results, error exits and safe retry behavior. `--help` works for each command group.

Start with the [standalone adapter template](templates/adapter/). If you already use the social `deliver` CLI, the [Zernio MCP adapter](adapters/zernio-mcp/) reuses its workspace credentials without a Quickpost `.env`. For private bookmarks, run `quickpost module link ./adapters/karakeep` from this checkout. This adds the Karakeep tab without changing your selected target. See [Karakeep setup](adapters/karakeep/) for the runtime credentials. See [marketplace discovery](apps/web/README.md) for publication, naming and exporting the standalone repositories.

## Repository and verification

| Path | Responsibility |
| --- | --- |
| `crates/core/` | Shared data types, revision-checked draft journal, attachment storage, module registry and submission service. |
| `apps/cli/` | Command groups, agent manual, Hyprland launch/focus. No GUI dependency. |
| `apps/desktop/` | Native GPUI editor, keyboard interaction, attachments, schedule picker and receipt animation. |
| `adapters/zernio/` | Bundled, removable publisher. No Zernio network logic in UI or core. |
| `sdk/js/`, `examples/` | How to author/test a module without rebuilding Quickpost. |

Drafts and media use `$XDG_STATE_HOME/quickpost`; module links use `$XDG_CONFIG_HOME/quickpost` (standard home-directory fallbacks). `QUICKPOST_HOME` isolates both for automation. Run tests against fixtures, not a live account:

```sh
scripts/dev-env cargo test --locked --workspace
node --test adapters/*/index.test.mjs templates/adapter/index.test.mjs sdk/js/index.test.mjs
scripts/demo --headless
scripts/smoke-gui --run   # NixOS: exercise the built popup on a private Xvfb display
```

Design and motion reference: [composer brief](misc/plans/01-composer.md).
