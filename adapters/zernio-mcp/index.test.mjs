import test from 'node:test';
import assert from 'node:assert/strict';
import { execFile } from 'node:child_process';
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';
import { runModule } from '../../sdk/js/index.mjs';
import { publisher } from './index.mjs';

const input = {
  requestId: 'fixture-request',
  text: 'Offline test', media: [],
  target: { platformId: 'x', accountId: 'coverlttr-paid/coverlttr' },
};
function fixture(mode, { accounts, created = 'Post ID: fixture-post', status = mode, id = 'fixture-post' } = {}) {
  const calls = [];
  const adapter = publisher(async (...args) => {
    calls.push(args);
    switch (args[1]) {
      case 'accounts_list': return accounts ?? 'Found 1 connected account(s):\n\n- twitter: coverlttr (ID: fixture-account)';
      case 'posts_create': return created;
      case 'posts_get': return `Post ID: ${id}\nStatus: ${status}\nPlatforms: twitter`;
      default: throw new Error('Unexpected call');
    }
  });
  return { calls, adapter };
}

for (const [method, receipt] of [['draft', 'draft'], ['post', 'published']]) {
  test(`${method} pins the verified account and checks the post afterward`, async () => {
    const { calls, adapter } = fixture(receipt);
    assert.deepEqual(await adapter[method](input), { status: receipt, reference: 'fixture-post' });
    assert.deepEqual(calls, [
      ['coverlttr-paid', 'accounts_list', { platform: 'twitter', search: 'coverlttr', limit: 100 }],
      ['coverlttr-paid', 'posts_create', {
        content: input.text, platform: 'twitter', account_id: 'fixture-account',
        is_draft: method === 'draft', publish_now: method === 'post',
      }],
      ['coverlttr-paid', 'posts_get', { post_id: 'fixture-post' }],
    ]);
  });
}

test('missing or duplicate handles never fall back to another account', async () => {
  for (const accounts of [
    'No accounts match these filters.',
    '- twitter: coverlttr_staging (ID: another-account)',
    '- twitter: coverlttr (ID: fixture-account)\n- twitter: coverlttr (ID: another-account)',
    '- twitter: coverlttr (ID: fixture-account)\nNext cursor: abc',
  ]) {
    const { calls, adapter } = fixture('published', { accounts });
    await assert.rejects(adapter.post(input), { code: 'account_not_connected' });
    assert.equal(calls.length, 1);
  }
});

test('attachments and scheduling are rejected before contacting MCP', async () => {
  const { calls, adapter } = fixture('published');
  await assert.rejects(adapter.post({ ...input, media: [{ path: 'image.png' }] }), { code: 'unsupported' });
  await assert.rejects(adapter.draft({ ...input, schedule: { at: '2030-04-12T09:00:00Z' } }), { code: 'unsupported' });
  assert.deepEqual(calls, []);
});

test('ambiguous creates or mismatched verification never retry or expose replies', async () => {
  for (const opts of [{ created: 'raw provider response' }, { status: 'pending' }, { id: 'different-post' }]) {
    const { calls, adapter } = fixture('published', opts);
    await assert.rejects(adapter.post(input), error => error.code === 'outcome_unknown' && !error.message.includes('raw provider'));
    assert.equal(calls.filter(([, tool]) => tool === 'posts_create').length, 1);
  }
});

test('the generated module manifest works with the host protocol and an on-demand CLI', async t => {
  const directory = await mkdtemp(join(tmpdir(), 'quickpost-zernio-mcp-'));
  t.after(() => rm(directory, { recursive: true, force: true }));
  const executable = join(directory, 'zernio-mcp');
  // Implement the CLI's response envelope without using credentials or the network.
  await writeFile(executable, `#!/bin/sh
case "$1 $2 $3" in
  'call coverlttr-paid accounts_list') printf '%s\\n' '{"result":"- twitter: coverlttr (ID: fixture-account)"}' ;;
  'call coverlttr-paid posts_create') printf '%s\\n' '{"result":"Post ID: fixture-post"}' ;;
  'call coverlttr-paid posts_get') printf '%s\\n' '{"result":"Post ID: fixture-post\\nStatus: published\\nPlatforms: twitter"}' ;;
  *) exit 1 ;;
esac
`, { mode: 0o700 });
  const setup = fileURLToPath(new URL('./setup.mjs', import.meta.url));
  await promisify(execFile)(process.execPath, [setup, directory, executable, input.target.accountId]);
  assert.deepEqual(await runModule(directory, 'post', input), { status: 'published', reference: 'fixture-post' });
});
