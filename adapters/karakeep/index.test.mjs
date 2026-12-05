import test from 'node:test';
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { chmod, mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { createServer } from 'node:http';

const directory = new URL('.', import.meta.url);
const manifest = JSON.parse(await readFile(new URL('quickpost.json', directory), 'utf8'));
const key = 'offline-test-key';
const privateText = 'Private fixture: naïve Café';
const input = { requestId: 'test', target: { platformId: 'karakeep', accountId: 'default' }, text: privateText, media: [] };
const envelope = (method = 'save', changes = {}) => ({ version: 1, method, input: { ...input, ...changes } });
const saved = (content = { type: 'text', text: privateText }, title) => JSON.stringify({ id: 'bookmark-1', content, title });
const imageBytes = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+jR1sAAAAASUVORK5CYII=', 'base64');
const asset = { type: 'asset', assetId: 'asset-1', assetType: 'image', fileName: 'image.png' };
const uploaded = JSON.stringify({ assetId: asset.assetId, contentType: 'image/png', fileName: asset.fileName, size: imageBytes.length });

async function imageMedia(t) {
  const home = await mkdtemp(join(tmpdir(), 'quickpost-karakeep-'));
  t.after(() => rm(home, { recursive: true, force: true }));
  const path = join(home, 'private.png');
  await writeFile(path, imageBytes);
  return [{ path, mime: 'image/png' }];
}

async function invoke(request, address, env = {}) {
  const [program, ...args] = manifest.command;
  const child = spawn(program, args, {
    cwd: directory, stdio: ['pipe', 'pipe', 'pipe'],
    env: { PATH: process.env.PATH, ...(address === undefined ? {} : {
      KARAKEEP_SERVER_ADDR: address, KARAKEEP_API_KEY: key,
    }), ...env },
    timeout: 20_000,
  });
  let stdout = '', stderr = '';
  child.stdout.setEncoding('utf8').on('data', chunk => { stdout += chunk; });
  child.stderr.setEncoding('utf8').on('data', chunk => { stderr += chunk; });
  child.stdin.end(typeof request === 'string' ? request : JSON.stringify(request));
  assert.deepEqual(await once(child, 'close'), [0, null]);
  assert.equal(stderr, '');
  assert.equal(stdout.trimEnd().split('\n').length, 1);
  assert.ok(!stdout.includes(key) && !stdout.includes(privateText));
  return JSON.parse(stdout);
}

async function fixture(t, reply) {
  const calls = [];
  const server = createServer(async (req, res) => {
    const chunks = [];
    for await (const chunk of req) chunks.push(chunk);
    const raw = Buffer.concat(chunks);
    const contentType = req.headers['content-type'];
    const body = contentType === 'application/json' ? JSON.parse(raw.toString('utf8')) : { contentType, raw };
    calls.push({ method: req.method, path: req.url, authorization: req.headers.authorization, body });
    reply(req, res);
  });
  server.listen(0, '127.0.0.1');
  await once(server, 'listening');
  t.after(() => new Promise(resolve => server.close(resolve)));
  return { calls, address: `http://127.0.0.1:${server.address().port}` };
}

function expectError(result, code) {
  assert.deepEqual(result, { ok: false, error: { code, message: result.error?.message } });
  assert.ok(result.error.message);
}

for (const [name, text, payload] of [
  ['prose including a URL', `  ${privateText}\nhttps://example.test/  `,
    { type: 'text', text: `  ${privateText}\nhttps://example.test/  ` }],
  ['one HTTPS URL', '  https://example.test/page?q=one#two\n', { type: 'link', url: 'https://example.test/page?q=one#two' }],
  ['one HTTP URL', 'http://example.test/', { type: 'link', url: 'http://example.test/' }],
]) {
  test(`creates a bookmark for ${name}`, async t => {
    const { calls, address } = await fixture(t, (_req, res) => res.writeHead(201).end(saved(payload)));
    assert.deepEqual(await invoke(envelope('save', { text }), address),
      { ok: true, result: { status: 'completed', reference: 'bookmark-1' } });
    assert.deepEqual(calls, [{ method: 'POST', path: '/api/v1/bookmarks', authorization: `Bearer ${key}`, body: payload }]);
  });
}

for (const [name, text, title] of [
  ['with a draft title', '  https://example.test/\n', '  https://example.test/\n'],
  ['without a title', ' \n ', undefined],
]) {
  test(`uploads one image and creates a bookmark ${name}`, async t => {
    const media = await imageMedia(t);
    const { calls, address } = await fixture(t, (req, res) => req.url === '/api/v1/assets'
      ? res.writeHead(200).end(uploaded) : res.writeHead(201).end(saved(asset, title)));
    assert.deepEqual(await invoke(envelope('save', { text, media }), address),
      { ok: true, result: { status: 'completed', reference: 'bookmark-1' } });
    assert.equal(calls.length, 2);
    const [upload, create] = calls;
    assert.equal(upload.method, 'POST');
    assert.equal(upload.path, '/api/v1/assets');
    assert.equal(upload.authorization, `Bearer ${key}`);
    const boundary = /^multipart\/form-data; boundary=([\w-]+)$/.exec(upload.body.contentType)?.[1];
    assert.ok(boundary);
    const header = Buffer.from(`--${boundary}\r\nContent-Disposition: form-data; name="file"; filename="image.png"\r\nContent-Type: image/png\r\n\r\n`);
    assert.deepEqual(upload.body.raw, Buffer.concat([header, imageBytes, Buffer.from(`\r\n--${boundary}--\r\n`)]));
    assert.deepEqual(create, { method: 'POST', path: '/api/v1/bookmarks', authorization: `Bearer ${key}`,
      body: title === undefined ? asset : { ...asset, title } });
  });
}

for (const [name, reply, code, paths] of [
  ['asset permission denied', (_req, res) => res.writeHead(403).end(), 'auth_error', ['/api/v1/assets']],
  ['asset too big for server', (_req, res) => res.writeHead(413).end(), 'rejected', ['/api/v1/assets']],
  ['upload response missing ID', (_req, res) => res.writeHead(200).end('{}'), 'outcome_unknown', ['/api/v1/assets']],
  ['upload connection lost', req => req.socket.destroy(), 'outcome_unknown', ['/api/v1/assets']],
  ['bookmark response has wrong asset', (_req, res) => res.writeHead(201).end(saved({ ...asset, assetId: 'other' }, privateText)),
    'outcome_unknown', ['/api/v1/assets', '/api/v1/bookmarks']],
  ['bookmark response has wrong title', (_req, res) => res.writeHead(201).end(saved(asset, 'other')),
    'outcome_unknown', ['/api/v1/assets', '/api/v1/bookmarks']],
  ['bookmark connection lost', req => req.socket.destroy(), 'outcome_unknown', ['/api/v1/assets', '/api/v1/bookmarks']],
]) {
  test(`${name}: does not retry or continue after failure`, async t => {
    const media = await imageMedia(t);
    const { calls, address } = await fixture(t, (req, res) => {
      if (paths.length === 2 && req.url === '/api/v1/assets') res.writeHead(200).end(uploaded);
      else reply(req, res);
    });
    expectError(await invoke(envelope('save', { media }), address), code);
    assert.deepEqual(calls.map(call => call.path), paths);
  });
}

test('reads a private settings file without mixing it with environment overrides', async t => {
  const { calls, address } = await fixture(t, (_req, res) => res.writeHead(201).end(saved()));
  const home = await mkdtemp(join(tmpdir(), 'quickpost-karakeep-'));
  t.after(() => rm(home, { recursive: true, force: true }));
  await mkdir(join(home, 'config'));
  const file = join(home, 'config', 'karakeep.env');
  const env = { QUICKPOST_HOME: home };
  await writeFile(file, `# Local settings\nKARAKEEP_SERVER_ADDR=${address}\nKARAKEEP_API_KEY=${key}\n`, { mode: 0o600 });
  assert.equal((await invoke(envelope(), undefined, env)).ok, true);
  assert.equal(calls[0].authorization, `Bearer ${key}`);
  expectError(await invoke(envelope(), undefined, { ...env, KARAKEEP_SERVER_ADDR: address }), 'configuration');
  await chmod(file, 0o644);
  expectError(await invoke(envelope(), undefined, env), 'configuration');
  assert.equal(calls.length, 1);
});

test('rejects invalid requests, unsupported operations and invalid configuration before HTTP', async t => {
  const { address, calls } = await fixture(t, (_req, res) => res.writeHead(500).end());
  const media = [{ path: '/not/read', mime: 'image/png' }];
  const schedule = { at: '2099-01-01T00:00:00Z' };
  for (const [request, code, env] of [
    [`not JSON ${key} ${privateText}`, 'INVALID_PROTOCOL'],
    [envelope('save', { text: 123 }), 'INVALID_PROTOCOL'],
    [envelope('save', { text: ' \n ' }), 'invalid_input'],
    [envelope('save', { text: 'https:/example.test' }), 'invalid_input'],
    [envelope('save', { text: 'https://user:pass@example.test' }), 'invalid_input'],
    [envelope('save', { text: 'ftp://example.test' }), 'invalid_input'],
    [envelope('save', { target: { ...input.target, accountId: 'other' } }), 'invalid_input'],
    [envelope('draft'), 'INVALID_PROTOCOL'],
    [envelope('draft', { media, schedule }), 'INVALID_PROTOCOL'],
    [envelope('save', { media: [...media, ...media] }), 'unsupported_media'],
    [envelope('save', { media: [{ ...media[0], mime: 'video/mp4' }] }), 'unsupported_media'],
    [envelope('save', { media }), 'invalid_media'],
    [envelope('save', { media, text: 'a'.repeat(1001) }), 'invalid_input'],
    [envelope('save', { media, schedule }), 'unsupported_schedule'],
    [envelope('save', { schedule }), 'unsupported_schedule'],
    [envelope(), 'configuration', { KARAKEEP_API_KEY: '' }],
    [envelope(), 'configuration', { KARAKEEP_SERVER_ADDR: '' }],
    [envelope(), 'configuration', { KARAKEEP_SERVER_ADDR: `https://example.test/?secret=${key}` }],
    [envelope(), 'configuration', { KARAKEEP_SERVER_ADDR: 'http://example.test' }],
  ]) expectError(await invoke(request, address, env), code);
  assert.deepEqual(calls, []);
});

for (const [name, reply, code, url] of [
  ['401 invalid key', (_req, res) => res.writeHead(401).end(`${privateText} ${key}`), 'auth_error'],
  ['403 denied', (_req, res) => res.writeHead(403).end(`${privateText} ${key}`), 'auth_error'],
  ['400 rejected', (_req, res) => res.writeHead(400).end(privateText), 'rejected'],
  ['429 rate limited', (_req, res) => res.writeHead(429).end(privateText), 'rate_limited'],
  ['existing link', (_req, res) => res.writeHead(200).end(saved({ type: 'link', url: 'https://example.test/' })), 'already_exists', 'https://example.test/'],
  ['unexpected 200 for text', (_req, res) => res.writeHead(200).end(saved()), 'outcome_unknown'],
  ['202 pending', (_req, res) => res.writeHead(202).end(saved()), 'outcome_unknown'],
  ['201 malformed JSON', (_req, res) => res.writeHead(201).end(privateText), 'outcome_unknown'],
  ['201 missing receipt ID', (_req, res) => res.writeHead(201).end(JSON.stringify({ content: JSON.parse(saved()).content })), 'outcome_unknown'],
  ['201 wrong content', (_req, res) => res.writeHead(201).end(saved({ type: 'text', text: 'different' })), 'outcome_unknown'],
  ['201 contradictory duplicate flag', (_req, res) => res.writeHead(201).end(JSON.stringify({ ...JSON.parse(saved()), alreadyExists: true })), 'outcome_unknown'],
  ['201 truncated response', (_req, res) => res.writeHead(201, { 'Content-Length': 200 }).end('{'), 'outcome_unknown'],
  ['500 after receiving the request', (_req, res) => res.writeHead(500).end(privateText), 'outcome_unknown'],
  ['421 not automatically replayed', (_req, res) => res.writeHead(421).end(), 'outcome_unknown'],
  ['redirect not followed', (_req, res) => res.writeHead(307, { Location: '/redirect' }).end(), 'outcome_unknown'],
  ['connection lost after receiving the request', req => req.socket.destroy(), 'outcome_unknown'],
]) {
  test(`${name}: ${code} with exactly one request`, async t => {
    const { calls, address } = await fixture(t, reply);
    expectError(await invoke(envelope('save', url ? { text: url } : {}), address), code);
    assert.equal(calls.length, 1);
    assert.equal(calls[0].path, '/api/v1/bookmarks');
  });
}
