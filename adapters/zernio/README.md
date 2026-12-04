# Bundled, removable Zernio publisher

Runtime: Node >=18, native fetch, no packages. Only `index.mjs` and
`quickpost.json` are needed by the host. Uses the JSON protocol in
[the Quickpost host contract](https://github.com/enesbala5/quickpost/blob/main/docs/host-api.md); importing the module does not start stdin processing.
Exports regular async `draft`, `post`, `publish`, `handleRequest`, and `main` functions.

From a reviewed standalone checkout, run `quickpost module link .` to replace the bundled link with this copy. Select `zernio:x:default` with `quickpost target select zernio:x:default`.

Configure `ZERNIO_API_KEY` and `ZERNIO_ACCOUNT_ID` in the host environment.
The advertised `x:default` target becomes `twitter:<ZERNIO_ACCOUNT_ID>`.
An explicit X account ID is passed through instead of the default alias.
No credentials are stored or echoed in errors.

## Verified API contract

Public **GET https://zernio.com/openapi.json**, OpenAPI 3.1.0:

- Production base: `https://zernio.com/api`.
- `POST /v1/media/presign`: `{filename,contentType,size}` yields
  `{uploadUrl,publicUrl}`. PUT bytes with the image Content-Type to uploadUrl
  **without** the API authorization header, then use publicUrl in mediaItems.
- `POST /v1/posts`: `{content,platforms:[{platform,accountId}],mediaItems}`.
  `Idempotency-Key` is documented, max 255 characters; requestId is reused
  verbatim. The adapter never automatically retries.
- Draft explicitly sets `isDraft:true`, optionally retaining `scheduledFor`.
  Zernio documents that isDraft overrides publishNow and scheduledFor.
  No queue fields or queue endpoints are used.
- Immediate post sets `publishNow:true`; scheduled post sets `scheduledFor`
  instead. Past schedules are blocked before uploads and again before /posts
  because Zernio otherwise publishes them immediately.
- 200/201 return `{post:{_id,status,platforms,...}}`; accountId can be a string
  or populated account object. Published receipts require matching account
  and platform confirmation, not just HTTP success.
- HTTP 202 means accepted, not published. HTTP 207 can mean terminal failure
  or deferred automatic retry. An immediate post deferred by Zernio remains
  accepted; a scheduled receipt requires an explicit schedule and a confirmed
  remote future offset-aware timestamp. The input is never used as fallback.
- Terminal failed/cancelled outcomes and HTTP rejections return `ok:false`
  with code `rejected` and static actionable guidance. Unexpected or
  contradictory create responses, create network failures, and 5xx return
  `outcome_unknown`: inspect Zernio before retrying. Media-only failures are
  ordinary errors because /posts was not reached.

The host should only clear the local revision for confirmed published/scheduled
receipts. Draft and accepted receipts retain it.

## Offline tests

```sh
node --test index.test.mjs
```

Tests inject mock fetch, use temporary image files, and exercise the CLI only
with invalid requests. No live publishing, account lookup, or media upload is
performed. The public specification GET was the only live API verification.
