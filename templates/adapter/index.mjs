import { isMain, serve } from './vendor/quickpost.mjs';

// A transform proposes an edit. The user decides whether to apply it.
export async function transform({ text }) {
  return { text: text.trim() };
}

if (isMain(import.meta.url)) await serve({ transform });
