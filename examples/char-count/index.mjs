import { serve, isMain } from '../../sdk/js/index.mjs';
export async function status(input) {
  const count=[...input.text].length;
  const limit=input.target.platformId==='x' ? 280 : input.target.platformId==='threads' ? 500 : null;
  return [{text:limit === null ? `${count} characters` : `${count}/${limit} characters`,tone:limit !== null && count>limit ? 'warning' : 'muted'}];
}
if (isMain(import.meta.url)) await serve({status});
