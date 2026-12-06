# Plan: Make shortcuts editable from F1.

- Status: complete
- Created: 2026-12-05T15:50:50.843Z
- Project: `/home/e/dev/quickpost`

## Steps

- [x] 1. Make shortcuts editable from F1.
- [x] 2. Expand the shortcut editor and overlay the imag...
- [x] 3. Make Ctrl+1 through Ctrl+9 select the visible t...
- [x] 4. Reorder and relabel the composer.
- [x] 5. With offline fixtures and update the guide.

## Plan

Plan:
1. **Make shortcuts editable from F1.** Add an **Edit shortcuts** control: select an action, press the new combination, then save or cancel. Use the same binding for keyboard dispatch, help text, tooltips, and button hints. Store overrides in Quickpost’s config directory, not in the draft, and offer **Restore defaults**. While recording, a key such as `Ctrl+Enter` must never send the post. Reject conflicting bindings and leave ordinary typing, selection, and IME input alone. Files: `apps/desktop/src/composer/{editor,shortcuts}.rs` (`shortcuts.rs` new), `apps/desktop/src/{composer,main}.rs`, `apps/desktop/src/view/compose.rs`, `apps/desktop/Cargo.toml`, `Cargo.lock`.
2. **Expand the shortcut editor and overlay the image close button.** Reuse the image preview’s display-aware window sizing for shortcut editing, with larger labels and keycaps. Restore the previous size and focus on exit. In image preview, draw **×** over the image’s top-right corner on a contrasting background; don’t reserve a header row. Keep Esc working and make long shortcut lists scroll on small displays. Files: `apps/desktop/src/view.rs`, `apps/desktop/src/view/compose.rs`.
3. **Make `Ctrl+1` through `Ctrl+9` select the visible tabs from left to right.** Use the same tab order and remembered account as a mouse click; don’t hard-code Zernio or Karakeep. Show the binding in each tab’s tooltip and in F1. Missing slots do nothing, and switching never sends or clears the draft. The distinction matters: today’s tabs represent *platforms*, so two publishers serving X can share one tab. Files: `apps/desktop/src/composer/{actions,editor,shortcuts}.rs`, `apps/desktop/src/view/{channels,compose}.rs`.
4. **Reorder and relabel the composer.** Show `[tabs] [method] [account, if applicable]`. For Zernio, that reads `[tabs] [Post ▾] [@enesbala_ ▾]` with **Send** on the right. Karakeep has one `Save` method, not a missing method: show **Karakeep** as plain text in the method slot and **Save to Karakeep** as the button. Move the clickable **Shortcuts F1** tip beneath `Post X … with Zernio`, removing the separator after `Post`. Keep the tip out of the caret’s way and preserve F1 access once typing hides the placeholder. These are presentation changes; the selected adapter method still controls what happens. File: `apps/desktop/src/view/compose.rs`.
5. **Verify with offline fixtures and update the guide.** Extend the GUI smoke test for rebinding across a restart, conflict rejection, numbered tab selection with multiple X accounts, and window-size restoration. Move click targets that depended on the old footer and preview header. Check screenshots for both footer variants and confirm the close button overlays the image. Files: `scripts/smoke-gui`, `README.md`, unit tests in the new `shortcuts.rs`.

Before execution: should the **draft composer itself** also grow and use larger text while writing, or only the **shortcut editor**? And should `Ctrl+number` follow the **visible tabs** as proposed, or switch **publishers** even when two share the same tab?
