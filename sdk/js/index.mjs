import { spawn } from 'node:child_process';
import { readFile } from 'node:fs/promises';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

const MAX_STDOUT_BYTES = 1024 * 1024;
const MAX_STDERR_BYTES = 8 * 1024;
const MAX_REQUEST_BYTES = 1024 * 1024;
const isObject = value => value !== null && typeof value === 'object' && !Array.isArray(value);

function protocolError(message) {
  const error = new Error(message);
  error.code = 'INVALID_PROTOCOL';
  return error;
}

const validId = id => typeof id === 'string' && /^[\w.-]{1,128}$/.test(id) && id !== '.' && id !== '..';
const publisherId = id => validId(id) && !['transform', 'status'].includes(id);

function validateInput(method, input) {
  if (!isObject(input) || typeof input.requestId !== 'string' || !input.requestId ||
      !isObject(input.target) || typeof input.target.platformId !== 'string' || !input.target.platformId ||
      typeof input.target.accountId !== 'string' || !input.target.accountId ||
      typeof input.text !== 'string' || !Array.isArray(input.media) ||
      input.media.some(media => !isObject(media) || typeof media.path !== 'string' || typeof media.mime !== 'string') ||
      Object.keys(input).some(key => !['requestId', 'target', 'text', 'media', 'schedule'].includes(key)) ||
      (input.schedule !== undefined && (!isObject(input.schedule) || typeof input.schedule.at !== 'string' ||
        Object.keys(input.schedule).some(key => key !== 'at')))) {
    throw protocolError('Invalid module input');
  }
  if (!validId(method)) {
    throw protocolError('Unsupported method');
  }
}

function validateManifest(manifest) {
  if (!isObject(manifest) || manifest.version !== 1 || typeof manifest.id !== 'string' ||
      !['publisher', 'transform', 'status'].includes(manifest.type) || !Array.isArray(manifest.command) ||
      manifest.command.length === 0 || manifest.command.some(part => typeof part !== 'string') ||
      Object.keys(manifest).some(key => !['version', 'id', 'type', 'command', 'targets', 'methods', 'name'].includes(key)) ||
      (manifest.name !== undefined && (typeof manifest.name !== 'string' || !manifest.name.trim())) ||
      (manifest.methods !== undefined && (!Array.isArray(manifest.methods) ||
        manifest.methods.some(m => manifest.type !== 'publisher' || !isObject(m) || !publisherId(m.id) ||
          typeof m.label !== 'string' || !m.label.trim() || (m.schedule !== undefined && typeof m.schedule !== 'boolean') ||
          Object.keys(m).some(k => !['id','label','schedule'].includes(k))) ||
        new Set(manifest.methods.map(m => m.id)).size !== manifest.methods.length))) {
    throw protocolError('Invalid module manifest');
  }
}

function validateResult(type, method, result) {
  if (type === 'transform') {
    if (method !== 'transform' || !isObject(result) || typeof result.text !== 'string' ||
        Object.keys(result).some(key => !['text', 'media'].includes(key)) ||
        (result.media !== undefined && (!Array.isArray(result.media) || result.media.some(media =>
          !isObject(media) || typeof media.path !== 'string' || typeof media.mime !== 'string')))) {
      throw protocolError('Invalid transform result');
    }
    return;
  }
  if (type === 'status') {
    if (method !== 'status' || !Array.isArray(result) || result.some(item => !isObject(item) ||
        typeof item.text !== 'string' || typeof item.tone !== 'string' ||
        Object.keys(item).some(key => !['text', 'tone'].includes(key)))) {
      throw protocolError('Invalid status result');
    }
    return;
  }
  if (!publisherId(method) || !isObject(result) || !['accepted','published','scheduled','draft','completed'].includes(result.status) ||
      Object.keys(result).some(key => !['status', 'reference', 'url', 'at'].includes(key)) ||
      ['reference', 'url', 'at'].some(key => result[key] !== undefined && typeof result[key] !== 'string')) {
    throw protocolError('Invalid publisher result');
  }
  if (result.status === 'scheduled' && (typeof result.reference !== 'string' || typeof result.at !== 'string' ||
      !/(Z|[+-]\d\d:\d\d)$/.test(result.at))) {
    throw protocolError('Scheduled receipt needs reference and offset-aware at');
  }
}

function parseEnvelope(stdout) {
  let envelope;
  try {
    envelope = JSON.parse(stdout);
  } catch {
    throw protocolError('Module stdout must contain one JSON envelope');
  }
  if (!isObject(envelope) || typeof envelope.ok !== 'boolean' ||
      Object.keys(envelope).some(key => !['ok', 'result', 'error'].includes(key))) {
    throw protocolError('Invalid response envelope');
  }
  if (!envelope.ok) {
    if (Object.keys(envelope).length !== 2 || !isObject(envelope.error) ||
        typeof envelope.error.code !== 'string' || typeof envelope.error.message !== 'string' ||
        Object.keys(envelope.error).some(key => !['code', 'message'].includes(key))) {
      throw protocolError('Invalid error envelope');
    }
    const error = new Error(envelope.error.message);
    error.code = envelope.error.code;
    throw error;
  }
  if (Object.keys(envelope).length !== 2 || !Object.hasOwn(envelope, 'result')) {
    throw protocolError('Invalid success envelope');
  }
  return envelope.result;
}

/** Run a module subprocess using its manifest command and the v1 JSON protocol. */
export async function runModule(directory, method, input, { timeoutMs = 30_000 } = {}) {
  const dir = path.resolve(directory);
  const manifest = JSON.parse(await readFile(path.join(dir, 'quickpost.json'), 'utf8'));
  validateManifest(manifest);
  validateInput(method, input);
  if (manifest.type === 'publisher') {
    const action = manifest.methods?.find(m => m.id === method);
    if (!action) throw protocolError(`Publisher does not support ${method}`);
    if (input.schedule && !action.schedule) throw protocolError('Action does not support scheduling');
  } else if (manifest.type !== method) throw protocolError('Unsupported method');
  const request = JSON.stringify({ version: 1, method, input });
  if (Buffer.byteLength(request) > MAX_REQUEST_BYTES) throw protocolError('Module request exceeds size limit');

  const [executable, ...args] = manifest.command;
  const stdout = await new Promise((resolve, reject) => {
    const child = spawn(executable, args, { cwd: dir, stdio: ['pipe', 'pipe', 'pipe'] });
    let output = '';
    let stderr = '';
    let failure;
    const timer = setTimeout(() => {
      failure = new Error(`Module timed out after ${timeoutMs}ms`);
      child.kill('SIGKILL');
    }, timeoutMs);
    child.stdout.setEncoding('utf8');
    child.stdout.on('data', chunk => {
      if (Buffer.byteLength(output) + Buffer.byteLength(chunk) > MAX_STDOUT_BYTES) {
        failure = protocolError('Module stdout exceeds size limit');
        child.kill('SIGKILL');
      } else output += chunk;
    });
    child.stderr.setEncoding('utf8');
    child.stderr.on('data', chunk => {
      if (Buffer.byteLength(stderr) < MAX_STDERR_BYTES) {
        stderr += chunk.slice(0, MAX_STDERR_BYTES - Buffer.byteLength(stderr));
      }
    });
    child.on('error', error => {
      clearTimeout(timer);
      reject(error);
    });
    child.on('close', code => {
      clearTimeout(timer);
      if (failure) return reject(failure);
      if (code !== 0) return reject(new Error(`Module exited ${code}: ${stderr.trim()}`));
      resolve(output);
    });
    child.stdin.on('error', () => {});
    child.stdin.end(request);
  });

  const result = parseEnvelope(stdout);
  validateResult(manifest.type, method, result);
  return result;
}

/** Convenience host-side wrapper for running publisher modules. */
export function runPublisher(directory, method, input, options) {
  if (!publisherId(method)) return Promise.reject(protocolError('Unsupported publisher method'));
  return runModule(directory, method, input, options);
}

/** Convenience host-side wrapper for running a transform module. */
export function transform(directory, input, options) {
  return runModule(directory, 'transform', input, options);
}

/** Convenience host-side wrapper for running a status module. */
export function status(directory, input, options) {
  return runModule(directory, 'status', input, options);
}

/** Serve exported module methods over the host's one-request stdin/stdout protocol. */
export async function serve(methods, { input = process.stdin, output = process.stdout } = {}) {
  let raw = '';
  for await (const chunk of input) {
    raw += chunk;
    if (Buffer.byteLength(raw) > MAX_REQUEST_BYTES) {
      output.write(JSON.stringify({ ok: false, error: { code: 'INVALID_REQUEST', message: 'Request exceeds size limit' } }) + '\n');
      return;
    }
  }

  let envelope;
  try {
    try { envelope = JSON.parse(raw); } catch { throw protocolError('Expected one JSON request'); }
    if (!isObject(envelope) || envelope.version !== 1 || typeof envelope.method !== 'string' ||
        Object.keys(envelope).some(key => !['version', 'method', 'input'].includes(key)) ||
        !Object.hasOwn(methods, envelope.method) || typeof methods[envelope.method] !== 'function') {
      throw protocolError('Invalid request');
    }
    validateInput(envelope.method, envelope.input);
    const result = await methods[envelope.method](envelope.input);
    const type = publisherId(envelope.method) ? 'publisher' : envelope.method;
    try {
      validateResult(type, envelope.method, result);
    } catch (error) {
      // A publisher has already run: an unusable receipt doesn't prove failure.
      if (type === 'publisher') error.code = 'outcome_unknown';
      throw error;
    }
    output.write(JSON.stringify({ ok: true, result }) + '\n');
  } catch (error) {
    output.write(JSON.stringify({
      ok: false,
      error: { code: error.code || 'MODULE_ERROR', message: error.message || 'Module failed' },
    }) + '\n');
  }
}

/** Detect direct execution for modules that export functions and also serve the host protocol. */
export function isMain(url, argv = process.argv) {
  return Boolean(argv[1] && url === pathToFileURL(path.resolve(argv[1])).href);
}
