# Zernio via the social `deliver` CLI

This opt-in Quickpost adapter uses the same on-demand `zernio-mcp call` command as the social `deliver` intent. It uses the CLI's existing workspace credentials, not a Quickpost `.env`, API key, or account ID. It leaves the bundled REST adapter unchanged on other installations.

Run from the Quickpost checkout (replace the example workspace and handle):

```sh
config="${XDG_CONFIG_HOME:-$HOME/.config}/quickpost/zernio-mcp"
node adapters/zernio-mcp/setup.mjs "$config" "$(command -v zernio-mcp)" personal/example
quickpost module link "$config"
```

List additional `workspace/handle` arguments to add destinations. Setup refuses to overwrite an existing manifest; edit its `targets` to change the options. The manifest links back to this checkout. Linking replaces the `zernio` module, so select one of its named accounts in the composer. To go back to REST, link `./adapters/zernio` instead.

A local option does not connect a Zernio account. Before submitting, the adapter uses `accounts_list` in the specified workspace to verify an exact, unique X username and passes that account ID explicitly to `posts_create`. It never falls back to the first account. Only explicit **Post** or **Draft** actions call the create tool. The adapter supports text-only immediate posts and drafts. Attachments and scheduling are rejected before any remote call. It confirms the returned post ID, platform, and status with `posts_get`; if it cannot, check Zernio before resubmitting. Nothing is retried automatically.

The existing `zernio-mcp call` CLI takes tool arguments on its command line, so submitted text can be visible to local processes via process arguments while the command runs. Credentials stay inside the CLI. Test offline with `node --test adapters/zernio-mcp/index.test.mjs`.
