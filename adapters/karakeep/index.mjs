import { randomUUID } from 'node:crypto';
import { closeSync, constants, fstatSync, openSync, readFileSync, readSync } from 'node:fs';
import { request as httpRequest } from 'node:http';
import { request as httpsRequest } from 'node:https';
import { homedir } from 'node:os';
import { isAbsolute, join } from 'node:path';
import { isMain, serve } from './vendor/quickpost.mjs';

function fail(code, message) {
  throw Object.assign(new Error(message), { code });
}

const imageExtensions = new Map([
  ['image/png', 'png'], ['image/jpeg', 'jpg'], ['image/webp', 'webp'], ['image/gif', 'gif'],
]);
const maxImageBytes = 32 * 1024 * 1024;
const validId = value => typeof value === 'string' && /^[a-z\d_-]{1,128}$/i.test(value);

function unknown(upload = false) {
  fail('outcome_unknown', upload
    ? 'Karakeep may have stored the image, but no bookmark was requested. Check Karakeep before trying again.'
    : 'Karakeep may have saved this bookmark. Check Karakeep before trying again.');
}

function prepareImage(media, text) {
  if (media.length !== 1 || !imageExtensions.has(media[0].mime)) {
    fail('unsupported_media', 'Karakeep accepts one PNG, JPEG, WebP, or GIF image per bookmark.');
  }
  if (text.length > 1000) fail('invalid_input', 'Karakeep image titles must be 1,000 characters or fewer.');

  const { path, mime } = media[0];
  let fd, bytes;
  try {
    fd = openSync(path, constants.O_RDONLY | constants.O_NONBLOCK);
    const stat = fstatSync(fd);
    if (!stat.isFile() || stat.size === 0 || stat.size > maxImageBytes) throw new Error();
    bytes = Buffer.alloc(stat.size + 1);
    let offset = 0;
    while (offset < bytes.length) {
      const count = readSync(fd, bytes, offset, bytes.length - offset);
      if (count === 0) break;
      offset += count;
    }
    if (offset !== stat.size) throw new Error();
    bytes = bytes.subarray(0, offset);
  } catch {
    fail('invalid_media', 'Use a readable, nonempty image file no larger than 32 MiB.');
  } finally {
    if (fd !== undefined) closeSync(fd);
  }
  const fileName = `image.${imageExtensions.get(mime)}`;
  const boundary = `quickpost-${randomUUID()}`;
  const body = Buffer.concat([
    Buffer.from(`--${boundary}\r\nContent-Disposition: form-data; name="file"; filename="${fileName}"\r\nContent-Type: ${mime}\r\n\r\n`),
    bytes,
    Buffer.from(`\r\n--${boundary}--\r\n`),
  ]);
  return { body, contentType: `multipart/form-data; boundary=${boundary}`, fileName };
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
  return { key, origin };
}

function send({ origin, key }, path, body, contentType, signal) {
  const endpoint = new URL(path, origin);
  const request = endpoint.protocol === 'https:' ? httpsRequest : httpRequest;
  // One request on a fresh connection. Unlike fetch, this can't internally
  // replay a POST after a 421 response.
  return new Promise((resolve, reject) => {
    const req = request(endpoint, {
      method: 'POST', agent: false, signal,
      headers: {
        Authorization: `Bearer ${key}`,
        'Content-Type': contentType,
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

async function readJson(response, upload = false) {
  try {
    let size = 0;
    const chunks = [];
    for await (const chunk of response) {
      size += chunk.length;
      if (size > 2 * 1024 * 1024) throw new Error();
      chunks.push(chunk);
    }
    return JSON.parse(Buffer.concat(chunks).toString('utf8'));
  } catch { unknown(upload); }
}

function checkRejection(status, upload = false) {
  if (status === 401 || status === 403) {
    fail('auth_error', `Karakeep denied the request. Check the API key, ${upload ? 'asset' : 'bookmark'} write access, and account limits.`);
  }
  if (status === 400) fail('rejected', `Karakeep rejected the ${upload ? 'image upload' : 'bookmark request'}.`);
  if (upload && status === 413) fail('rejected', 'The image exceeds your Karakeep server’s upload limit.');
  if (status === 429) fail('rate_limited', 'Karakeep rejected the request due to rate limits.');
}

async function uploadImage(config, image, signal) {
  let response;
  try { response = await send(config, '/api/v1/assets', image.body, image.contentType, signal); }
  catch { unknown(true); }
  checkRejection(response.statusCode, true);
  if (response.statusCode !== 200) unknown(true);
  const uploaded = await readJson(response, true);
  if (!validId(uploaded?.assetId)) unknown(true);
  if (!imageExtensions.has(uploaded.contentType)) fail('rejected', 'Karakeep did not recognize the upload as an image.');
  return uploaded.assetId;
}

export async function save(input) {
  if (input.target.platformId !== 'karakeep' || input.target.accountId !== 'default') {
    fail('invalid_input', 'Select the default Karakeep destination.');
  }
  if (Object.hasOwn(input, 'schedule')) fail('unsupported_schedule', 'Remove the schedule before posting to Karakeep.');
  const image = input.media.length ? prepareImage(input.media, input.text) : null;
  let payload = image ? null : bookmark(input.text);
  const config = connection(settings(process.env));

  // Leave time to report uncertainty before the Quickpost host's 30s deadline.
  // Never retry or follow a redirect, even if the client received no response.
  const controller = new AbortController();
  const timeout = setTimeout(() => controller.abort(), 15_000);
  try {
    if (image) {
      const assetId = await uploadImage(config, image, controller.signal);
      payload = { type: 'asset', assetType: 'image', assetId, fileName: image.fileName };
      if (input.text.trim()) payload.title = input.text;
    }
    let response;
    try {
      response = await send(config, '/api/v1/bookmarks', JSON.stringify(payload), 'application/json', controller.signal);
    } catch { unknown(); }
    const status = response.statusCode;
    checkRejection(status);
    if (status !== 201 && !(status === 200 && payload.type === 'link')) unknown();

    const saved = await readJson(response);
    const field = { asset: 'assetId', link: 'url', text: 'text' }[payload.type];
    if (!validId(saved?.id) || saved.content?.type !== payload.type ||
        typeof saved.content[field] !== 'string') unknown();
    if (image && (saved.content.assetType !== 'image' ||
        (Object.hasOwn(payload, 'title') && saved.title !== payload.title))) unknown();
    if (status === 200) {
      fail('already_exists', 'Karakeep returned an existing link bookmark, not a new creation. Check it in Karakeep.');
    }
    if ((saved.alreadyExists !== undefined && saved.alreadyExists !== false) ||
        saved.content[field] !== payload[field]) unknown();

    return { status: 'completed', reference: saved.id };
  } finally {
    clearTimeout(timeout);
    controller.abort();
  }
}

if (isMain(import.meta.url)) {
  process.stdin.setEncoding('utf8');
  await serve({ save });
}
