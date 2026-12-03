import { serve, isMain } from '../../sdk/js/index.mjs';

export async function draft(input) {
  return receipt('draft', input);
}

export async function post(input) {
  return receipt('post', input);
}

async function receipt(method, input) {
  if (!['x', 'threads'].includes(input.target.platformId)) {
    throw Object.assign(new Error('Unsupported target'), { code: 'UNSUPPORTED_TARGET' });
  }
  if (input.target.accountId !== 'default') {
    throw Object.assign(new Error('Only the default local account is available'), { code: 'UNSUPPORTED_ACCOUNT' });
  }
  const { platformId, accountId } = input.target;
  const reference = `local-${platformId}-${accountId}-${input.requestId}`;
  if (method === 'draft') return { status: 'draft', reference };
  if (input.schedule) return { status: 'scheduled', reference, at: input.schedule.at };
  return { status: 'published', reference, url: `https://example.invalid/${platformId}/${input.requestId}` };
}
if (isMain(import.meta.url)) await serve({draft,post});
