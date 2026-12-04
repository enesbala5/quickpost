import { closeSync, constants, fstatSync, openSync, readFileSync } from 'node:fs';
import { request as httpRequest } from 'node:http';
import { request as httpsRequest } from 'node:https';
import { homedir } from 'node:os';
import { isAbsolute, join } from 'node:path';
import { isMain, serve } from './vendor/quickpost.mjs';

function fail(code, message) {
  throw Object.assign(new Error(message), { code });
}

function unknown() {
  fail('outcome_unknown', 'Karakeep may have saved this bookmark. Check Karakeep before trying again.');
}

function bookmark(text) {
  const trimmed = text.trim();
  if (!trimmed) fail('invalid_input', 'Enter bookmark text or a single HTTP(S) URL.');
  if (/\s/u.test(trimmed) || !/^(?:https?:|[a-z][a-z\d+.-]*:\/\/)/i.test(trimmed)) {
    return { type: 'text', text };
  }
  // URL() repairs inputs such as https:/example.com; don't silently do that.
  const authority = /^https?:\/\/([^/?#\\]+)(?:[/?#]|$)/i.exec(trimmed)?.[1];
  if (authority && !authority.includes('@') && !/[\\\x00-\x1f\x7f]/.test(trimmed)) {
    try {
      new URL(trimmed);
      return { type: 'link', url: trimmed };
    } catch { /* Invalid URL candidate. */ }
  }
  fail('invalid_input', 'Bookmark URLs must be absolute HTTP(S) URLs without embedded credentials.');
}

function settings(env) {
  // Keep the server and credential together; never send a file key to an env override.
  if (env.KARAKEEP_API_KEY !== undefined || env.KARAKEEP_SERVER_ADDR !== undefined) return env;
  const dir = isAbsolute(env.QUICKPOST_HOME ?? '')
    ? join(env.QUICKPOST_HOME, 'config')
    : join(isAbsolute(env.XDG_CONFIG_HOME ?? '') ? env.XDG_CONFIG_HOME : join(homedir(), '.config'), 'quickpost');
  let fd;
  let content;
  try {
    fd = openSync(join(dir, 'karakeep.env'), constants.O_RDONLY | constants.O_NONBLOCK);
    const stat = fstatSync(fd);
    if (!stat.isFile() || (stat.mode & 0o077) !== 0) {
      fail('configuration', 'Karakeep settings must be a private file (chmod 600 karakeep.env).');
    }
    content = readFileSync(fd, 'utf8');
  } catch (error) {
    if (error.code === 'ENOENT') return env;
    if (error.code === 'configuration') throw error;
    fail('configuration', 'Could not read karakeep.env. Check its permissions.');
  } finally {
    if (fd !== undefined) closeSync(fd);
  }
  const result = {};
  for (const line of content.split('\n').map(line => line.trim())) {
    if (!line || line.startsWith('#')) continue;
    const entry = /^(KARAKEEP_API_KEY|KARAKEEP_SERVER_ADDR)=(.*)$/.exec(line);
    if (!entry || Object.hasOwn(result, entry[1])) {
      fail('configuration', 'Use one unquoted KEY=value line per Karakeep setting in karakeep.env.');
    }
    result[entry[1]] = entry[2].trim();
  }
  return result;
}

function connection(env) {
  const key = env.KARAKEEP_API_KEY;
  if (!key || !/^[a-z\d._~+/=-]+$/i.test(key)) {
    fail('configuration', 'Set KARAKEEP_API_KEY in karakeep.env or supply both Karakeep environment variables.');
  }
  const address = env.KARAKEEP_SERVER_ADDR;
  let origin;
  try { origin = new URL(address); } catch {
    fail('configuration', 'Set KARAKEEP_SERVER_ADDR to the Karakeep server origin.');
  }
  const loopback = ['127.0.0.1', '[::1]', 'localhost'].includes(origin.hostname);
  if (!/^https?:\/\/[^/?#\\@]+\/?$/i.test(address) || origin.username || origin.password ||
      !(origin.protocol === 'https:' || (origin.protocol === 'http:' && loopback))) {
    fail('configuration', 'Use an HTTPS Karakeep origin (HTTP is only allowed on loopback).');
  }
  return { key, endpoint: new URL('/api/v1/bookmarks', origin) };
}

function send({ endpoint, key }, payload, signal) {
  const body = JSON.stringify(payload);
  const request = endpoint.protocol === 'https:' ? httpsRequest : httpRequest;
  // One request on a fresh connection. Unlike fetch, this can't internally
  // replay a POST after a 421 response.
  return new Promise((resolve, reject) => {
    const req = request(endpoint, {
      method: 'POST', agent: false, signal,
      headers: {
        Authorization: `Bearer ${key}`,
        'Content-Type': 'application/json',
        'Content-Length': Buffer.byteLength(body),
      },
    }, res => {
      res.on('error', reject);
      resolve(res);
    });
    req.on('error', reject);
    req.end(body);
  });
}

async function readBookmark(response) {
  let size = 0;
  const chunks = [];
  for await (const chunk of response) {
    size += chunk.length;
    if (size > 2 * 1024 * 1024) unknown();
    chunks.push(chunk);
  }
  return JSON.parse(Buffer.concat(chunks).toString('utf8'));
}

export async function draft() {
  fail('unsupported_draft', 'Karakeep has no remote drafts. Use Post to save a private bookmark.');
}

export async function post(input) {
  if (input.target.platformId !== 'karakeep' || input.target.accountId !== 'default') {
    fail('invalid_input', 'Select the default Karakeep destination.');
  }
  if (input.media.length) fail('unsupported_media', 'Remove attachments before posting to Karakeep.');
  if (Object.hasOwn(input, 'schedule')) fail('unsupported_schedule', 'Remove the schedule before posting to Karakeep.');
  const payload = bookmark(input.text);
  const config = connection(settings(process.env));

  // Leave time to report uncertainty before the Quickpost host's 30s deadline.
  // Never retry or follow a redirect, even if the client received no response.
  const controller = new AbortController();
  const timeout = setTimeout(() => controller.abort(), 15_000);
  try {
    let response;
    try { response = await send(config, payload, controller.signal); } catch { unknown(); }
    const status = response.statusCode;
    if (status === 401 || status === 403) {
      fail('auth_error', 'Karakeep denied the request. Check the API key, bookmark write access, and account limits.');
    }
    if (status === 400) fail('rejected', 'Karakeep rejected the bookmark request.');
    if (status === 429) fail('rate_limited', 'Karakeep rejected the request due to rate limits.');
    if (status !== 201 && !(status === 200 && payload.type === 'link')) unknown();

    let saved;
    try { saved = await readBookmark(response); } catch { unknown(); }
    const field = payload.type === 'link' ? 'url' : 'text';
    if (typeof saved?.id !== 'string' || !/^[a-z\d_-]{1,128}$/i.test(saved.id) ||
        saved.content?.type !== payload.type || typeof saved.content[field] !== 'string') unknown();
    if (status === 200) {
      fail('already_exists', 'Karakeep returned an existing link bookmark, not a new creation. Check it in Karakeep.');
    }
    if ((saved.alreadyExists !== undefined && saved.alreadyExists !== false) ||
        saved.content[field] !== payload[field]) unknown();

    // v1's confirmed immediate-post status; this bookmark is not made public.
    return { status: 'published', reference: saved.id };
  } finally {
    clearTimeout(timeout);
    controller.abort();
  }
}

if (isMain(import.meta.url)) {
  process.stdin.setEncoding('utf8');
  await serve({ draft, post });
}
