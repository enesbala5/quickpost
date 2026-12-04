import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtemp, writeFile, rm, readFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { spawnSync } from 'node:child_process';
import { draft, post, publish, handleRequest } from './index.mjs';

const now = () => Date.parse('2030-01-01T00:00:00Z');
const at = '2030-02-01T12:00:00+02:00';
const env = { ZERNIO_API_KEY: 'SECRET_API_KEY', ZERNIO_ACCOUNT_ID: 'account-1' };
const input = () => ({ requestId: 'request-1', target: { platformId: 'x', accountId: 'default' }, text: 'Hello', media: [] });
const remote = (status, targetStatus, extra = {}) => ({ post: {
  _id: 'post-1', status,
  platforms: [{ platform: 'twitter', accountId: 'account-1', status: targetStatus }], ...extra,
} });
function mock(responses) {
  const calls = [];
  const fetch = async (url, options) => {
    calls.push({ url, ...options });
    assert.ok(responses.length, 'Unexpected request: tests never use real fetch');
    const response = responses.shift();
    if (response instanceof Error) throw response;
    if (typeof response === 'function') return response(url, options);
    const [status, body] = response;
    return { status, json: async () => body };
  };
  return { calls, options: { fetch, env, now } };
}
async function errorCode(fn, code) {
  await assert.rejects(fn, e => {
    assert.equal(e.code, code);
    assert.ok(!e.message.includes('SECRET'));
    return true;
  });
}

test('manifest and exports follow the removable Node module contract', async () => {
  const manifest = JSON.parse(await readFile(new URL('./quickpost.json', import.meta.url), 'utf8'));
  assert.equal(manifest.version, 1);
  assert.equal(manifest.id, 'zernio');
  assert.equal(manifest.type, 'publisher');
  assert.deepEqual(manifest.command, ['node', 'index.mjs']);
  assert.deepEqual(manifest.targets[0], { platformId: 'x', accountId: 'default', label: 'X', icon: '𝕏' });
  assert.equal(Object.hasOwn(manifest.targets[0], 'limit'), false);
  for (const fn of [draft, post, publish, handleRequest]) assert.equal(fn.constructor.name, 'AsyncFunction');
});

test('publishNow request maps X/default, carries stable idempotency, reads actual published target', async () => {
  const body = remote('published', 'published');
  body.post.platforms[0] = { ...body.post.platforms[0], accountId: { _id: 'account-1' },
    platformPostUrl: 'https://x.com/example/status/1', publishedAt: '2030-01-01T00:00:01Z' };
  const m = mock([[201, body]]);
  assert.deepEqual(await post(input(), m.options), { status: 'published', reference: 'post-1',
    url: 'https://x.com/example/status/1', at: '2030-01-01T00:00:01Z' });
  assert.equal(m.calls[0].url, 'https://zernio.com/api/v1/posts');
  assert.equal(m.calls[0].method, 'POST');
  assert.equal(m.calls[0].headers.Authorization, 'Bearer SECRET_API_KEY');
  assert.equal(m.calls[0].headers['Idempotency-Key'], 'request-1');
  assert.equal(m.calls[0].redirect, 'error');
  assert.ok(m.calls[0].signal instanceof AbortSignal);
  assert.deepEqual(JSON.parse(m.calls[0].body), { content: 'Hello', platforms: [{ platform: 'twitter', accountId: 'account-1' }], mediaItems: [], publishNow: true });
});

test('explicit remote draft, with and without schedule, never publishes or enqueues', async () => {
  for (const schedule of [undefined, { at }, { at: '2020-01-01T00:00:00Z' }]) {
    const m = mock([[201, remote('draft', 'pending')]]);
    const i = { ...input(), ...(schedule && { schedule }) };
    assert.deepEqual(await draft(i, m.options), { status: 'draft', reference: 'post-1' });
    const body = JSON.parse(m.calls[0].body);
    assert.equal(body.isDraft, true);
    assert.equal(body.scheduledFor, schedule?.at);
    assert.equal(body.publishNow, undefined);
    assert.equal(body.queuedFromProfile, undefined);
    assert.equal(body.queueId, undefined);
  }
  const m = mock([[201, remote('draft', undefined, { platforms: [] })]]);
  assert.equal((await draft(input(), m.options)).status, 'draft');
});

test('scheduled receipt requires confirmed remote future timestamp, not input fallback', async () => {
  const m = mock([[201, remote('scheduled', 'pending', { scheduledFor: at })]]);
  assert.deepEqual(await post({ ...input(), schedule: { at } }, m.options), { status: 'scheduled', reference: 'post-1', at });
  const body = JSON.parse(m.calls[0].body);
  assert.equal(body.scheduledFor, at);
  assert.equal(body.publishNow, undefined);
  assert.equal(body.isDraft, undefined);
  for (const scheduledFor of [undefined, '2030-01-01T00:00:00', '2020-01-01T00:00:00Z', 'garbage']) {
    const bad = mock([[201, remote('scheduled', 'pending', { scheduledFor })]]);
    await errorCode(() => post({ ...input(), schedule: { at } }, bad.options), 'outcome_unknown');
  }
});

test('offset-aware fractional timestamps may have more than three digits', async () => {
  const precise = '2030-02-01T12:00:00.123456789+02:00';
  const m = mock([[201, remote('scheduled', 'pending', { scheduledFor: precise })]]);
  assert.deepEqual(await post({ ...input(), schedule: { at: precise } }, m.options),
    { status: 'scheduled', reference: 'post-1', at: precise });
});

test('blocks past, equal, ambiguous and impossible post schedules before any request', async () => {
  for (const value of ['2020-01-01T00:00:00Z', '2030-01-01T00:00:00Z', '2030-01-02T00:00:00',
    '2030-02-30T00:00:00Z', '2030-01-02T24:00:00Z', '2030-01-02T00:00:00+24:00', '', 123]) {
    const m = mock([]);
    await errorCode(() => post({ ...input(), schedule: { at: value } }, m.options), 'invalid_schedule');
    assert.equal(m.calls.length, 0);
  }
});

test('actual presign + PUT flow, byte payload, MIME and no API credential on storage request', async () => {
  const dir = await mkdtemp(join(tmpdir(), 'quickpost-zernio-'));
  try {
    for (const mime of ['image/png', 'image/gif']) {
      const path = join(dir, mime === 'image/png' ? 'image.png' : 'image.gif');
      const bytes = Buffer.from([1, 2, 3]);
      await writeFile(path, bytes);
      const m = mock([[200, { uploadUrl: 'https://storage.example/upload?signature=SECRET_SIGNATURE', publicUrl: 'https://media.example/image' }],
        [200, undefined], [201, remote('draft', 'pending')]]);
      await draft({ ...input(), media: [{ path, mime }] }, m.options);
      assert.equal(m.calls[0].url, 'https://zernio.com/api/v1/media/presign');
      assert.deepEqual(JSON.parse(m.calls[0].body), { filename: mime === 'image/png' ? 'image.png' : 'image.gif', contentType: mime, size: 3 });
      assert.equal(m.calls[1].method, 'PUT');
      assert.deepEqual(m.calls[1].headers, { 'Content-Type': mime });
      assert.deepEqual(m.calls[1].body, bytes);
      assert.deepEqual(JSON.parse(m.calls[2].body).mediaItems, [{ type: mime === 'image/gif' ? 'gif' : 'image', url: 'https://media.example/image' }]);
    }
    const path = join(dir, 'image.png');
    const m = mock([[200, { uploadUrl: 'https://storage.example/upload', publicUrl: 'https://media.example/image' }], [200, undefined]]);
    let tick = 0;
    m.options.now = () => tick++ === 0 ? now() : Date.parse(at) + 1;
    await errorCode(() => post({ ...input(), media: [{ path, mime: 'image/png' }], schedule: { at } }, m.options), 'invalid_schedule');
    assert.equal(m.calls.length, 2, 'no /posts after schedule expires during upload');
  } finally { await rm(dir, { recursive: true, force: true }); }
});

test('accepted is distinct from published and scheduled, including 202 and 207', async () => {
  for (const [status, body] of [[202, { postId: 'post-1' }], [202, remote('scheduled', 'pending')],
    [207, remote('scheduled', 'pending')], [201, remote('scheduled', 'pending')],
    [201, remote('publishing', 'processing')], [201, remote('pending_approval', 'pending')]]) {
    const m = mock([[status, body]]);
    assert.deepEqual(await post(input(), m.options), { status: 'accepted', reference: 'post-1' });
  }
  for (const status of ['failed', 'cancelled']) {
    const m = mock([[207, remote(status, status)]]);
    const result = await handleRequest({ version: 1, method: 'post', input: input() }, m.options);
    assert.equal(result.ok, false);
    assert.equal(result.error.code, 'rejected');
    assert.match(result.error.message, /Check the post in Zernio/);
    assert.match(result.error.message, /fix content or account access/);
  }
});

test('malformed, contradictory and ambiguous success bodies never clear draft', async () => {
  const cases = [null, {}, { status: 'published' }, remote('published', 'pending'), remote('partial', 'published'),
    remote('unknown', 'pending'), remote('published', 'published', { _id: '' }),
    remote('published', 'published', { platforms: [] }),
    remote('published', 'published', { platforms: [{ platform: 'twitter', status: 'published', accountId: 'other' }] }),
    remote('published', 'published', { platforms: [{ platform: 'twitter', status: 'published' }] }),
    remote('published', 'published', { platforms: [{ platform: 'twitter', status: 'published', accountId: 'account-1', platformPostUrl: 'javascript:SECRET' }] })];
  for (const body of cases) {
    const m = mock([[201, body]]);
    await errorCode(() => post(input(), m.options), 'outcome_unknown');
  }
  const m = mock([[201, remote('scheduled', 'pending', { scheduledFor: at })]]);
  await errorCode(() => draft(input(), m.options), 'outcome_unknown');
  const contradictory = remote('published', 'published');
  contradictory.platformResults = [{ platform: 'twitter', status: 'failed', error: 'SECRET' }];
  const c = mock([[201, contradictory]]);
  await errorCode(() => post(input(), c.options), 'outcome_unknown');
  const unsupported = mock([[206, remote('published', 'published')]]);
  await errorCode(() => post(input(), unsupported.options), 'outcome_unknown');
});

test('network/5xx/invalid JSON after create are outcome_unknown without leaking remote data', async () => {
  for (const response of [new Error('SECRET_FETCH https://SECRET'), [503, { error: 'SECRET_BODY' }],
    () => ({ status: 201, json: async () => { throw Error('SECRET_JSON'); } }),
    [302, { error: 'SECRET_REDIRECT' }], [409, { code: 'idempotency_conflict' }]]) {
    const m = mock([response]);
    const result = await handleRequest({ version: 1, method: 'post', input: input() }, m.options);
    assert.equal(result.ok, false);
    assert.equal(result.error.code, 'outcome_unknown');
    assert.ok(!JSON.stringify(result).includes('SECRET'));
    assert.equal(m.calls.length, 1, 'no automatic retry');
  }
});

test('known HTTP rejection is safe and does not echo response or key', async () => {
  for (const status of [400, 401, 402, 403, 404, 422, 429]) {
    const m = mock([[status, { error: 'SECRET_BODY' }]]);
    await errorCode(() => post(input(), m.options), 'rejected');
  }
  const m = mock([[409, { code: 'duplicate_content', error: 'SECRET_BODY' }]]);
  await errorCode(() => post(input(), m.options), 'rejected');
});

test('media failures are normal errors before create; bad URLs never receive PUT', async () => {
  const dir = await mkdtemp(join(tmpdir(), 'quickpost-zernio-'));
  try {
    const path = join(dir, 'image.png');
    await writeFile(path, 'image');
    const i = { ...input(), media: [{ path, mime: 'image/png' }] };
    for (const response of [[200, {}], [200, { uploadUrl: 'http://unsafe.example', publicUrl: 'https://media.example/image' }]]) {
      const m = mock([response]);
      await errorCode(() => post(i, m.options), 'invalid_response');
      assert.equal(m.calls.length, 1);
    }
    const m = mock([[200, { uploadUrl: 'https://storage.example/SECRET', publicUrl: 'https://media.example/image' }], new Error('SECRET')]);
    await errorCode(() => post(i, m.options), 'network_error');
    assert.equal(m.calls.length, 2);
  } finally { await rm(dir, { recursive: true, force: true }); }
});

test('validation and configuration errors never reach fetch', async () => {
  const m = mock([]);
  for (const i of [null, {}, { ...input(), requestId: 'bad\nSECRET' }, { ...input(), target: { platformId: 'linkedin', accountId: 'default' } },
    { ...input(), text: '' }, { ...input(), media: [{ path: '/SECRET', mime: 'video/mp4' }] }]) {
    const result = await handleRequest({ version: 1, method: 'post', input: i }, m.options);
    assert.equal(result.ok, false);
    assert.ok(!JSON.stringify(result).includes('SECRET'));
  }
  await errorCode(() => post(input(), { ...m.options, env: {} }), 'configuration');
  await errorCode(() => post(input(), { ...m.options, env: { ZERNIO_API_KEY: 'SECRET' } }), 'configuration');
  assert.equal((await handleRequest({ version: 2 }, m.options)).error.code, 'invalid_request');
  assert.equal((await handleRequest({ version: 1, method: 'delete' }, m.options)).error.code, 'invalid_method');
  assert.equal(m.calls.length, 0);
});

test('JSON CLI emits exactly one envelope, malformed input does not touch network', () => {
  for (const value of ['not JSON', '{}', '{"version":1,"method":"delete"}']) {
    const child = spawnSync(process.execPath, [new URL('./index.mjs', import.meta.url).pathname], { input: value, encoding: 'utf8', env: {} });
    assert.equal(child.status, 0);
    assert.equal(child.stderr, '');
    assert.equal(child.stdout.trim().split('\n').length, 1);
    assert.equal(JSON.parse(child.stdout).ok, false);
  }
});
