# quickpost-adapter-karakeep

A standalone Quickpost v1 publisher that saves the current draft as a **private bookmark in your Karakeep account** when you explicitly choose **Karakeep**. It does not share the bookmark or add it to a list. Karakeep can still crawl links and run its own rules, webhooks, or AI processing according to your instance settings.

## Setup

1. Install Quickpost and Node.js 18+. This directory is the standalone repo root; no package installation, MCP process, or parent Quickpost checkout is needed. Review a pinned checkout before linking: a linked command runs with your user's files and environment.
2. In your Karakeep web UI, go to **Settings → API Keys** and generate a dedicated key for the account that should own the bookmarks. If scopes are available, grant **Bookmarks: Read & write** (`bookmarks:readwrite`) and, for image uploads, **Assets: Read & write** (`assets:readwrite`). No lists or admin access is needed. Older servers may only offer full-access keys.
3. For persistent settings, create `~/.config/quickpost/karakeep.env` with mode `0600` (`chmod 600`), outside the repository. Use two unquoted lines: `KARAKEEP_SERVER_ADDR=https://karakeep.example.com` and `KARAKEEP_API_KEY=your-key`. The adapter reads the file on each save; it is not sourced as shell code. The path honors an absolute `$XDG_CONFIG_HOME` (`quickpost/karakeep.env`) or an absolute `$QUICKPOST_HOME` (`config/karakeep.env`). This file stores the key in plaintext. Use your instance origin (no `/api/v1`, query, or credentials); HTTPS is required except for local loopback HTTP. For a secret manager or interactive shell instead, supply both environment variables (either one set bypasses the file). For example in Bash:

   ```bash
   export KARAKEEP_SERVER_ADDR=https://karakeep.example.com
   read -rsp 'Karakeep API key: ' KARAKEEP_API_KEY; printf '\n'
   export KARAKEEP_API_KEY
   ```

   If using environment variables, the Quickpost CLI or desktop process invoking the adapter must inherit them. Restart a resident desktop process with the new environment if needed; edits to `karakeep.env` do not require a restart. The `default` destination uses the account of this key; there is no account lookup or fallback to the agent's MCP connection.
4. From this directory, run `quickpost module link .`. Select the new Karakeep tab in the composer, or run `quickpost target select karakeep:karakeep:default`. Linking and selecting do not contact Karakeep. Compose a draft as usual; only **Karakeep** (or `quickpost run karakeep save`) submits it.

## What gets saved

- A single absolute HTTP(S) URL, after trimming surrounding whitespace, creates a link bookmark. A lone malformed HTTP(S) URL candidate, non-HTTP(S) `scheme://` URL, or URL with embedded credentials is rejected.
- Other nonblank input creates a text bookmark, preserving the original draft text, including any links embedded in prose. Blank text is rejected.
- One PNG, JPEG, WebP, or GIF (up to 32 MiB, subject to the server's upload limit) creates an image bookmark. Nonblank draft text becomes its title (up to 1,000 characters), even if it looks like a URL. Leave the draft blank for an untitled image.
- Multiple attachments, other media types, remote drafts, and scheduling are rejected before any network request. Keep using Quickpost's local draft for work in progress.

The adapter uses bearer authentication. For an image it sends `POST /api/v1/assets` first, then creates an image bookmark via `POST /api/v1/bookmarks`. Text and links only use the bookmarks endpoint. If bookmark creation fails after upload, the uploaded asset may remain unattached. Only HTTP 201 with a valid bookmark ID and matching content yields Quickpost's `completed` receipt without clearing the local buffer. The receipt includes only the bookmark ID. HTTP 200 for a link means Karakeep returned an existing bookmark; some releases also refresh or unarchive it. This is not reported as new creation. If the connection drops, times out, or the response can't confirm the outcome, the adapter reports `outcome_unknown` and never retries. Check Karakeep yourself before resubmitting. Provider error bodies, bookmark contents, and keys are not emitted as diagnostics.

## Contract and offline development

Discovery used only the configured MCP schemas: `create_bookmark` takes `{type: 'link'|'text', content, title?}`; `get_bookmark` takes `{bookmarkId}`; `search_bookmarks` takes `{query, limit?, nextCursor?, sortOrder?, searchMode?}`. No lookup or write was invoked. The runtime instead uses Karakeep's [REST v1 OpenAPI contract](https://github.com/karakeep-app/karakeep/blob/9a10b1b00679930ba337aa46c68501bebfafa3c3/packages/open-api/karakeep-openapi-spec.json), where create takes `{type: 'link', url}`, `{type: 'text', text}`, or `{type: 'asset', assetType: 'image', assetId, fileName, title?}`. Uploads use a multipart `file` field. No runtime search or lookup is performed, including after ambiguous outcomes.

Run `node --test` here; tests run the manifest command against a loopback fixture with fake keys and drafts. To verify explicit linking without touching your real Quickpost state or contacting Karakeep:

```bash
qp_home=$(mktemp -d)
QUICKPOST_HOME="$qp_home" quickpost module link .
QUICKPOST_HOME="$qp_home" quickpost target select karakeep:karakeep:default
QUICKPOST_HOME="$qp_home" quickpost target list
rm -r -- "$qp_home"
```

For future catalog opt-in only: after approval and license review, the public GitHub repo must be named `quickpost-adapter-karakeep`, with topic `quickpost-adapter`, a description, and this strict root `quickpost.json` on the default branch. Discovery indexes metadata at a pinned revision, not code execution or automatic installation. Nothing has been published as part of this work.
