# Quickpost

Quickpost is an idea for a tiny desktop composer: press a hotkey, type or paste a thought into a floating window, attach a screenshot or image, and post without opening a social feed.

## First version

- Build one focused GPUI window. On Hyprland, let the compositor bind `Super+T` and place the window in the bottom-right corner. `Esc` dismisses it.
- Support pasted text, pasted images, and file attachments.
- Start with one connected X account. Offer **Post now** and **Schedule** through Zernio; scheduled posts should go out even after Quickpost closes.

## Direction

Use GPUI to keep the composer portable across Linux, macOS, and Windows, with OS-specific hotkey and window placement as needed. Use Zernio for media uploads, publishing, and scheduling so adding destinations doesn’t require building a separate integration for every network.

Keep it small: no feed, calendar, custom backend, or in-app account setup for the first version.
