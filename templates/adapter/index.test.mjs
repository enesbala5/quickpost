import test from 'node:test';
import assert from 'node:assert/strict';
import { fileURLToPath } from 'node:url';
import { runModule } from './vendor/quickpost.mjs';

test('the manifest command serves a transform over stdin/stdout', async () => {
  const input = { requestId: 'test', target: { platformId: 'x', accountId: 'default' }, text: ' hello ', media: [] };
  const dir = fileURLToPath(new URL('.', import.meta.url));
  assert.deepEqual(await runModule(dir, 'transform', input), { text: 'hello' });
});
