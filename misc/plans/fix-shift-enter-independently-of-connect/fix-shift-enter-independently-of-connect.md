# Plan: Fix Shift+Enter independently of connector chan...

- Status: complete
- Created: 2026-12-04T17:22:18.900Z
- Project: `/home/e/dev/quickpost`

## Steps

- [x] 1. Fix Shift+Enter independently of connector chan...
- [x] 2. Make connector manifests the source of truth fo...
- [x] 3. Give custom actions a safe execution path.
- [x] 4. Render the desktop from the same action list.
- [x] 5. Expose quickpost run <connector> <method> and s...

## Plan

Plan:
1. **Fix Shift+Enter independently of connector changes.** The composer uses a multiline editor and handles Ctrl+Enter and Ctrl+Shift+Enter, but has no explicit Shift+Enter path. Verify the focused editor’s binding, then make Shift+Enter insert exactly one newline at the caret or replace the selection through the editor’s normal edit path. Preserve plain Enter, undo, IME composition, and palette navigation. **Files:** `apps/desktop/src/composer/editor.rs`, `scripts/smoke-gui`. **Risk to test:** one keystroke inserting twice or triggering submission.
2. **Make connector manifests the source of truth for actions.** Add an optional connector display name and allow declared actions with an ID, label, and optional scheduling support. Zernio can expose `post` and `draft`; Karakeep can expose just `save`; a future Herdr connector could expose just `spawn`. None needs to implement the others. Keep existing v1 string lists and their legacy omitted-list behavior readable, without granting undeclared custom methods. Update Rust and JS validation together, including the vendored SDK copies. **Files:** `crates/core/src/{types.rs,modules/registry.rs,modules/protocol.rs}`, `sdk/js/{index.mjs,index.d.ts}`, `adapters/{karakeep,zernio}/quickpost.json`, `adapters/karakeep/index.mjs`, `adapters/zernio-mcp/setup.mjs`, and both `vendor/quickpost.mjs` copies. **Risk:** an old linked adapter becoming unusable or exposing a handler it never advertised.
3. **Give custom actions a safe execution path.** Generalize the shared host’s submission code, not just the method-name check: today `post` alone gets duplicate-submit protection, and success is interpreted as publishing or scheduling. Add a neutral confirmed result for actions like `save` or `spawn`; preserve local text by default and retain Zernio’s existing draft/post behavior. Reject unsupported schedules before invoking anything. Keep revision checks, uncertain-outcome protection, and no automatic retries. **Files:** `crates/core/src/{app.rs,types.rs,modules/protocol.rs}`, `sdk/js/index.mjs`, `adapters/karakeep/index.mjs`. **Risk to test:** starting two jobs after a timeout, or clearing the buffer on an unconfirmed result.
4. **Render the desktop from the same action list.** For one action, show **Karakeep** as plain connector text: no `Post` badge, switch affordance, or mode-cycle hint. For multiple actions, show the selected label and cycle only through that connector’s actions. With no runnable action, disable submission. Drive placeholders, shortcuts, slash commands, scheduling, and success text from the same selection so Karakeep never says “Posted” and switching connectors cannot run a stale action. **Files:** `apps/desktop/src/composer.rs`, `composer/{actions,editor,palette,slash,scheduling}.rs`, `view/{compose,panels}.rs` under `apps/desktop/src/`. **Risk:** hiding a control while leaving its keyboard shortcut live.
5. **Expose `quickpost run <connector> <method>` and separate local editing from remote actions.** Examples: `quickpost run karakeep save --text '…'` and `quickpost run zernio draft --target zernio:x:default`. List available methods in `module list`; reject unknown methods, conflicting targets, or ambiguous accounts before changing the buffer. I recommend `quickpost buffer show|set|reset` for local-only operations, with `post` and `draft …` retained as hidden compatibility aliases. Update the manual and examples; test CLI and desktop behavior against an offline custom `spawn` fixture, not a real agent. **Files:** `apps/cli/src/{args,commands,main,platform}.rs`, `apps/cli/{SKILL.md,tests/headless.rs}`, `crates/core/{src/modules/tests.rs,tests/application.rs}`, `sdk/js/index.test.mjs`, adapter tests, `README.md`, `docs/host-api.md`, `sdk/js/README.md`, `templates/adapter/`, `scripts/demo`. **Risk:** breaking existing scripts or sending a buffer to the wrong account.

Before execution: do you want the hidden compatibility aliases, or a clean break that removes the old commands entirely?
