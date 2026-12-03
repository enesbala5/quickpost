import { serve, isMain } from '../../sdk/js/index.mjs';
export async function transform(input) {
  return {text: input.text.trim().replace(/[ \t]+/g,' ').replace(/\r\n?/g,'\n'), media: input.media};
}
if (isMain(import.meta.url)) await serve({transform});
