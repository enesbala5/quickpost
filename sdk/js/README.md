# Quickpost JS module SDK

Declare connector actions in `quickpost.json`, e.g. `"methods":[{"id":"save","label":"Save"}]`. Return `{status:"completed"}` for a confirmed custom action. Write ordinary async functions, then pass them to `serve` to expose the Quickpost v1 stdin/stdout protocol. This is the normal module-author workflow; `serve` validates the request, invokes the method, validates its result, and writes one response envelope.

```js
// examples/local-publisher/index.mjs
import { serve, isMain } from '../../sdk/js/index.mjs';

export async function draft(input) {
  return { status: 'draft', reference: `local-${input.requestId}` };
}

export async function post(input) {
  if (input.schedule) {
    return { status: 'scheduled', reference: `local-${input.requestId}`, at: input.schedule.at };
  }
  return { status: 'published', reference: `local-${input.requestId}` };
}

if (isMain(import.meta.url)) await serve({ draft, post });
```

Transform modules export `transform(input)` returning `{ text, media? }`; status modules export `status(input)` returning `[{ text, tone }]`. In-repository examples import the SDK using `../../sdk/js/index.mjs`. Methods can also be imported and called directly in tests or other JS code without starting a subprocess.

## Host-side adapter

`runModule(directory, method, input)` launches a module using the command in its `quickpost.json`, validates the manifest and response, and rejects on protocol/module errors. Its subprocess has bounded request, stdout, and stderr sizes and a configurable timeout (`{ timeoutMs }`). `runPublisher`, `transform`, and `status` are typed convenience wrappers.

Types are declared in `index.d.ts`. Requires Node.js 18+; tests run with `node --test sdk/js/index.test.mjs` from the repository root.
