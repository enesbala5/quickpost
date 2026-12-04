import { execFile } from 'node:child_process';
import { promisify } from 'node:util';
import { isMain, serve } from '../../sdk/js/index.mjs';

const exec = promisify(execFile);
const token = /^[A-Za-z0-9_-]{1,128}$/;

function fail(code, message) {
  throw Object.assign(new Error(message), { code });
}

export function cli(executable = 'zernio-mcp') {
  return async (workspace, tool, args) => {
    const { stdout } = await exec(executable, ['call', workspace, tool, JSON.stringify(args)], {
      encoding: 'utf8', timeout: 8000, maxBuffer: 256 * 1024,
    });
    const { result } = JSON.parse(stdout);
    if (typeof result !== 'string') throw new Error('Unexpected Zernio MCP response');
    return result.replace(/\r\n/g, '\n');
  };
}

export async function resolveAccount(call, workspace, handle) {
  let reply;
  try {
    reply = await call(workspace, 'accounts_list', { platform: 'twitter', search: handle, limit: 100 });
  } catch {
    fail('account_lookup_failed', 'Could not verify the X account. Check zernio-mcp and the workspace connection.');
  }
  const matches = [...reply.matchAll(/^- twitter: ([A-Za-z0-9_]+) \(ID: ([A-Za-z0-9_-]{1,128})\)$/gm)]
    .filter(([, username]) => username.toLowerCase() === handle.toLowerCase());
  if (/next cursor/i.test(reply) || matches.length > 1) {
    fail('account_not_connected', `Could not verify one X account for @${handle} in Zernio workspace ${workspace}.`);
  }
  if (matches.length === 0) {
    fail('account_not_connected', `Zernio did not return an X connection for @${handle} in workspace ${workspace}. Check the workspace and its key’s access.`);
  }
  return matches[0][2];
}

function field(reply, key) {
  const matches = reply.split('\n').filter(line => line.startsWith(`${key}: `));
  return matches.length === 1 ? matches[0].slice(key.length + 2).trim() : '';
}

export function publisher(call) {
  async function submit(input, isDraft) {
    const [workspace, handle, extra] = input.target.accountId.split('/');
    if (input.target.platformId !== 'x' || !token.test(workspace) || !/^[A-Za-z0-9_]{1,15}$/.test(handle ?? '') || extra !== undefined) {
      fail('invalid_target', 'Select an X account configured for Zernio MCP.');
    }
    if (input.media.length || input.schedule) {
      fail('unsupported', 'Zernio MCP in Quickpost currently supports text only, without scheduling.');
    }
    if (!input.text.trim()) fail('invalid_input', 'Enter some text first.');
    const accountId = await resolveAccount(call, workspace, handle);
    try {
      const created = await call(workspace, 'posts_create', {
        content: input.text, platform: 'twitter', account_id: accountId,
        is_draft: isDraft, publish_now: !isDraft,
      });
      const id = field(created, 'Post ID') || field(created, 'ID');
      if (!token.test(id)) throw new Error('Missing post ID');
      const confirmed = await call(workspace, 'posts_get', { post_id: id });
      const state = field(confirmed, 'Status');
      if (field(confirmed, 'Post ID') !== id || field(confirmed, 'Platforms') !== 'twitter' ||
          state !== (isDraft ? 'draft' : 'published')) throw new Error('Post outcome not confirmed');
      const receipt = { status: state, reference: id };
      return receipt;
    } catch {
      fail('outcome_unknown', 'Zernio did not confirm the outcome. Check the selected workspace before retrying.');
    }
  }
  return { draft: input => submit(input, true), post: input => submit(input, false) };
}

if (isMain(import.meta.url)) await serve(publisher(cli(process.argv[2])));
