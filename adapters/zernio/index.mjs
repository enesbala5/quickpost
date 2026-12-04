import { readFile } from 'node:fs/promises';
import { basename, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

// Verified against public GET https://zernio.com/openapi.json (OpenAPI 3.1).
// This file and quickpost.json are the entire runtime; tests are not bundled.
const API = 'https://zernio.com/api/v1';
const IMAGES = new Set(['image/jpeg', 'image/jpg', 'image/png', 'image/webp', 'image/gif']);
const object = value => value !== null && typeof value === 'object' && !Array.isArray(value);
const nonempty = value => typeof value === 'string' && value.trim().length > 0;

class ProviderError extends Error {
  constructor(code, message) {
    super(message);
    this.code = code;
  }
}

function fail(code, message) { throw new ProviderError(code, message); }
function unknown() {
  fail('outcome_unknown', 'Zernio may have saved or published this request. Check Zernio before retrying.');
}

// Date.parse alone accepts impossible dates and local timestamps. Require a real
// RFC3339 calendar date and explicit offset, independent of the machine timezone.
function timestamp(value) {
  if (typeof value !== 'string') return null;
  const m = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2}):(\d{2})(?:\.\d+)?(Z|[+-]\d{2}:\d{2})$/.exec(value);
  if (!m) return null;
  const [, year, month, day, hour, minute, second, offset] = m;
  const y = Number(year), mo = Number(month), d = Number(day);
  const days = new Date(Date.UTC(y === 0 ? 400 : y, mo, 0)).getUTCDate();
  if (mo < 1 || mo > 12 || d < 1 || d > days || +hour > 23 || +minute > 59 || +second > 59) return null;
  if (offset !== 'Z' && (+offset.slice(1, 3) > 23 || +offset.slice(4) > 59)) return null;
  const time = Date.parse(value);
  return Number.isFinite(time) ? time : null;
}

function httpsUrl(value) {
  try {
    const url = new URL(value);
    return typeof value === 'string' && url.protocol === 'https:' && !url.username && !url.password;
  } catch { return false; }
}

async function request(fetchImpl, url, options, creating = false) {
  let response;
  try {
    response = await fetchImpl(url, { ...options, redirect: 'error', signal: AbortSignal.timeout(60_000) });
  } catch {
    if (creating) unknown();
    fail('network_error', 'Zernio media request failed.');
  }
  if (!response || !Number.isInteger(response.status)) {
    if (creating) unknown();
    fail('invalid_response', 'Invalid Zernio media response.');
  }
  if (creating && (response.status >= 500 || response.status < 200 || response.status >= 300 && response.status < 400)) unknown();
  if (response.status < 200 || response.status >= 300) {
    // A key already being processed may have created a remote post.
    if (creating && response.status === 409) {
      let body;
      try { body = await response.json(); } catch { unknown(); }
      if (!object(body) || body.code !== 'duplicate_content') unknown();
    }
    fail(creating ? 'rejected' : 'media_error', creating
      ? 'Zernio rejected the request. Check account access, balance, content, and rate limits.'
      : 'Zernio media upload was rejected.');
  }
  return response;
}

async function json(response, creating = false) {
  try { return await response.json(); } catch {
    if (creating) unknown();
    fail('invalid_response', 'Invalid Zernio media response.');
  }
}

function receipt(body, httpStatus, method, account, scheduledAt, now) {
  if (![200, 201, 202, 207].includes(httpStatus) || !object(body)) unknown();
  // Documented in-progress x-request-id retry response (no full post yet).
  if (httpStatus === 202 && !body.post && nonempty(body.postId)) {
    return { status: 'accepted', reference: body.postId };
  }
  const post = body.post;
  if (!object(post) || !nonempty(post._id) || !nonempty(post.status)) unknown();
  const result = { status: 'accepted', reference: post._id };
  if (method === 'draft') {
    if (post.status !== 'draft' || httpStatus === 202 || httpStatus === 207) unknown();
    if (!Array.isArray(post.platforms) || post.platforms.some(p => !object(p) || !['pending', undefined].includes(p.status))) unknown();
    return { ...result, status: 'draft' };
  }
  if (!Array.isArray(post.platforms) || post.platforms.length !== 1) unknown();
  const target = post.platforms[0];
  if (!object(target) || target.platform !== 'twitter') unknown();
  const id = object(target.accountId) ? target.accountId._id : target.accountId;
  if (id !== undefined && id !== account) unknown();
  if (body.platformResults !== undefined) {
    if (!Array.isArray(body.platformResults) || body.platformResults.length !== 1) unknown();
    const detail = body.platformResults[0];
    if (!object(detail) || detail.platform !== 'twitter' || detail.status !== target.status) unknown();
  }
  const pending = ['pending', 'processing', 'uploading'].includes(target.status);
  if (post.status === 'published') {
    if (target.status !== 'published' || id !== account || httpStatus === 202 || httpStatus === 207) unknown();
    result.status = 'published';
    if (target.platformPostUrl != null && target.platformPostUrl !== '') {
      if (!httpsUrl(target.platformPostUrl)) unknown();
      result.url = target.platformPostUrl;
    }
    if (target.publishedAt !== undefined) {
      if (timestamp(target.publishedAt) === null) unknown();
      result.at = target.publishedAt;
    }
    return result;
  }
  if (['failed', 'cancelled'].includes(post.status)) {
    if (target.status !== post.status) unknown();
    fail('rejected', 'Zernio could not publish the post. Check the post in Zernio, fix content or account access, then retry.');
  }
  if (post.status === 'scheduled' && pending) {
    // Inline transient retries / balance holds are accepted, not confirmation
    // of the user's requested schedule. Never invent at from the input.
    if (httpStatus !== 202 && httpStatus !== 207 && scheduledAt !== undefined) {
      const at = target.scheduledFor ?? post.scheduledFor;
      if (id !== account || timestamp(at) === null || timestamp(at) <= now()) unknown();
      return { ...result, status: 'scheduled', at };
    }
    return result;
  }
  if (['publishing', 'pending_approval'].includes(post.status) && pending) return result;
  unknown();
}

export async function publish(method, input, { fetch: fetchImpl = globalThis.fetch, env = process.env, now = Date.now } = {}) {
  if (!['draft', 'post'].includes(method)) fail('invalid_method', 'Supported methods are draft and post.');
  if (!object(input) || !object(input.target) || input.target.platformId !== 'x' || !nonempty(input.target.accountId)
      || typeof input.text !== 'string' || !Array.isArray(input.media)
      || !nonempty(input.requestId) || input.requestId.length > 255 || /[^\x21-\x7e]/.test(input.requestId)) {
    fail('invalid_input', 'Expected requestId, X target, text, and media array.');
  }
  let at;
  if (input.schedule !== undefined && input.schedule !== null) {
    if (!object(input.schedule) || timestamp(input.schedule.at) === null) fail('invalid_schedule', 'Schedule requires an offset-aware RFC3339 timestamp.');
    at = input.schedule.at;
    if (method === 'post' && timestamp(at) <= now()) fail('invalid_schedule', 'Post schedule must be in the future.');
  }
  if (input.media.some(m => !object(m) || !nonempty(m.path) || !IMAGES.has(m.mime))) {
    fail('invalid_media', 'Only JPEG, PNG, WebP, and GIF image files are supported.');
  }
  if (!input.text.trim() && input.media.length === 0) fail('invalid_input', 'A post needs text or an image.');
  if (!nonempty(env.ZERNIO_API_KEY) || /[\r\n]/.test(env.ZERNIO_API_KEY)) fail('configuration', 'Set ZERNIO_API_KEY.');
  const account = input.target.accountId === 'default' ? env.ZERNIO_ACCOUNT_ID : input.target.accountId;
  if (!nonempty(account)) fail('configuration', 'Set ZERNIO_ACCOUNT_ID for the default account.');
  const headers = { Authorization: `Bearer ${env.ZERNIO_API_KEY}`, 'Content-Type': 'application/json' };
  const mediaItems = [];
  for (const media of input.media) {
    let bytes;
    try { bytes = await readFile(media.path); } catch { fail('invalid_media', 'Unable to read an image file.'); }
    if (!bytes.length || bytes.length > 5 * 1024 ** 3) fail('invalid_media', 'Image file size is invalid.');
    const presign = await json(await request(fetchImpl, `${API}/media/presign`, {
      method: 'POST', headers,
      body: JSON.stringify({ filename: basename(media.path), contentType: media.mime, size: bytes.length }),
    }));
    if (!object(presign) || !httpsUrl(presign.uploadUrl) || !httpsUrl(presign.publicUrl)) fail('invalid_response', 'Invalid Zernio upload URLs.');
    await request(fetchImpl, presign.uploadUrl, {
      method: 'PUT', headers: { 'Content-Type': media.mime }, body: bytes,
    });
    mediaItems.push({ type: media.mime === 'image/gif' ? 'gif' : 'image', url: presign.publicUrl });
  }
  // Uploads may take long enough to cross the schedule. Zernio would publish
  // a past scheduledFor immediately, so check again before touching /posts.
  if (method === 'post' && at !== undefined && timestamp(at) <= now()) fail('invalid_schedule', 'Post schedule must be in the future.');
  const payload = { content: input.text, platforms: [{ platform: 'twitter', accountId: account }], mediaItems };
  if (method === 'draft') payload.isDraft = true;
  else if (at === undefined) payload.publishNow = true;
  if (at !== undefined) payload.scheduledFor = at;
  const response = await request(fetchImpl, `${API}/posts`, {
    method: 'POST', headers: { ...headers, 'Idempotency-Key': input.requestId }, body: JSON.stringify(payload),
  }, true);
  return receipt(await json(response, true), response.status, method, account, at, now);
}

export async function draft(input, options) { return publish('draft', input, options); }
export async function post(input, options) { return publish('post', input, options); }

export async function handleRequest(envelope, options) {
  try {
    if (!object(envelope) || envelope.version !== 1) fail('invalid_request', 'Expected protocol version 1.');
    return { ok: true, result: await publish(envelope.method, envelope.input, options) };
  } catch (error) {
    // Never echo remote bodies, fetch errors, paths, input or credentials.
    return { ok: false, error: error instanceof ProviderError
      ? { code: error.code, message: error.message }
      : { code: 'internal_error', message: 'Zernio publisher failed.' } };
  }
}

export async function main() {
  let result;
  try {
    let input = '';
    for await (const chunk of process.stdin) input += chunk;
    let envelope;
    try { envelope = JSON.parse(input); } catch { fail('invalid_request', 'Expected one JSON request.'); }
    result = await handleRequest(envelope);
  } catch {
    result = { ok: false, error: { code: 'invalid_request', message: 'Unable to read one JSON request.' } };
  }
  process.stdout.write(`${JSON.stringify(result)}\n`);
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) await main();
