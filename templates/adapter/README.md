# Quickpost adapter starter

Clone or use this repository as a template. It starts as an offline whitespace-trimming transform, not a publisher. Node 18+ is the only dependency; the Quickpost JS SDK is vendored so this checkout runs on its own.

1. Run `node --test` in the checkout. With Quickpost installed, run `quickpost module link .` followed by `quickpost transform example-trim` on a draft to preview the edit.
2. Pick a unique module ID in `quickpost.json`. Replace the handler in `index.mjs` and update the test. For a publisher, change the type to `publisher`, declare targets and actions (e.g. `"methods":[{"id":"save","label":"Save"}]`), and export the matching handler via `serve({save})`. Test it with `quickpost run <id> save` in isolated state. For a footer contribution, use type and method `status`. Keep secrets in the environment.
3. Replace this README with setup, required permissions, supported operations, and offline test instructions. Choose a license before public distribution.
4. To opt into future discovery, publish a public GitHub repository named `quickpost-adapter-<id>`, with topic `quickpost-adapter` and this manifest at its default branch root. Set a repository description. Don't opt in the unchanged starter.

Linking authorizes local execution with your user's files and environment. For development use a disposable `QUICKPOST_HOME` and test with fixtures, not live accounts.
