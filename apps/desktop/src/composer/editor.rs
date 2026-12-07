//! Multiline editing, key dispatch, and local attachment inputs.
use std::path::{Path, PathBuf};

use anyhow::Result;
use gpui::{
    AppContext, ClipboardItem, Context, Entity, EntityInputHandler, Focusable, Keystroke,
    PathPromptOptions, Subscription, Window,
};
use gpui_component::input::{InputEvent, InputState};

use super::{Command, Composer, Screen, shortcuts::Shortcut};
use crate::clipboard::{self, Content, Paste};

impl Composer {
    pub(super) fn new_editor(
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Entity<InputState>, Subscription) {
        let editor = cx.new(|cx| {
            InputState::new(window, cx)
                .auto_grow(1, 18)
                .default_value(text.to_owned())
        });
        let change = cx.subscribe_in(&editor, window, |this, input, event, window, cx| {
            if let InputEvent::Change = event {
                let value = input.read(cx).value().to_string();
                if this.draft.text != value {
                    this.draft.text = value;
                    this.changed(window, cx);
                }
            }
        });
        (editor, change)
    }

    pub(super) fn replace_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Undo history must never bring back a reset or superseded draft.
        let focused = self.editor.read(cx).focus_handle(cx).is_focused(window);
        (self.editor, self.editor_change) = Self::new_editor(&self.draft.text, window, cx);
        if focused {
            self.focus_editor(window, cx);
        }
    }

    pub fn attach(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.locked() || self.conflict {
            return;
        }
        self.busy = Some("Choose an image…");
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Attach images".into()),
        });
        cx.spawn_in(window, async move |weak, cx| {
            let result = paths.await;
            let _ = cx.update(|window, cx| {
                weak.update(cx, |this, cx| {
                    this.busy = None;
                    match result {
                        Ok(Ok(Some(paths))) => this.import(paths, window, cx),
                        Ok(Err(error)) => {
                            this.failed(error, cx);
                            this.persist(window, cx);
                        }
                        _ => this.persist(window, cx),
                    }
                    cx.notify();
                })
            });
        })
        .detach();
        cx.notify();
    }

    fn import(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        self.busy = Some("Attaching images…");
        let slots = 32usize.saturating_sub(self.draft.media.len());
        self.run(
            window,
            cx,
            move |host| clipboard::import_paths(&host, paths, slots),
            |this, paste, window, cx| {
                this.busy = None;
                this.finish_paste(paste, None, window, cx);
            },
        )
        .detach();
    }

    pub fn remove_media(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        if self.locked() || self.conflict {
            return;
        }
        self.draft.media.retain(|media| media.path != path);
        self.changed(window, cx);
        self.focus_editor(window, cx);
    }

    fn paste(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.locked() || self.conflict {
            return;
        }
        let selection = self
            .editor
            .update(cx, |input, cx| input.selected_text_range(true, window, cx))
            .map(|value| value.range);
        let generation = self.generation;
        let slots = 32usize.saturating_sub(self.draft.media.len());
        self.busy = Some("Reading clipboard…");
        self.run(
            window,
            cx,
            move |host| {
                clipboard::read_wayland()?
                    .map(|content| content.prepare(&host, slots))
                    .transpose()
            },
            move |this, result, window, cx| match result {
                Ok(Some(paste)) => this.paste_done(Ok(paste), generation, selection, window, cx),
                Ok(None) => match cx.read_from_clipboard().and_then(Content::from_gpui) {
                    Some(content) => {
                        this.run(
                            window,
                            cx,
                            move |host| content.prepare(&host, slots),
                            move |this, result, window, cx| {
                                this.paste_done(result, generation, selection, window, cx);
                            },
                        )
                        .detach();
                    }
                    None => {
                        this.busy = None;
                        this.persist(window, cx);
                        cx.notify();
                    }
                },
                Err(error) => this.paste_done(Err(error), generation, selection, window, cx),
            },
        )
        .detach();
        cx.notify();
    }

    fn paste_done(
        &mut self,
        result: Result<Paste>,
        generation: u64,
        selection: Option<std::ops::Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.busy = None;
        match result {
            Ok(Paste::Text(_)) if generation != self.generation => {
                self.show_error(
                    "Paste canceled: draft changed while reading clipboard. Try again.".into(),
                    cx,
                );
            }
            Ok(paste) => self.finish_paste(paste, selection, window, cx),
            Err(error) => self.failed(error, cx),
        }
        self.persist(window, cx);
        cx.notify();
    }

    fn finish_paste(
        &mut self,
        paste: Paste,
        selection: Option<std::ops::Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match paste {
            Paste::Text(text) => {
                self.editor.update(cx, |input, cx| {
                    input.replace_text_in_range(selection, &text, window, cx)
                });
            }
            Paste::Media(media, error) => {
                if !media.is_empty() {
                    self.draft.media.extend(media);
                    self.changed(window, cx);
                }
                if !self.conflict {
                    if let Some(error) = error {
                        self.show_error(error, cx);
                    } else if !self.save_failed {
                        self.message = None;
                    }
                }
            }
        }
        // A pending autosave may have fired while the picker/import owned the mutation slot.
        self.persist(window, cx);
        cx.notify();
    }

    pub fn copy_local(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(self.draft.text.clone()));
    }

    pub fn toggle_shortcuts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.slash = None;
        self.keys = !self.keys;
        self.focus_editor(window, cx);
        cx.notify();
    }

    pub fn open_image(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.slash = None;
        self.image_preview = Some(path);
        self.pane_focus.focus(window);
        cx.notify();
    }

    pub fn close_image(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.image_preview = None;
        if self.screen == Screen::Compose {
            self.focus_editor(window, cx);
        } else {
            self.pane_focus.focus(window);
        }
        cx.notify();
    }

    pub fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.image_preview.is_some() {
            self.close_image(window, cx);
        } else if !self.locked() && self.screen != Screen::Compose {
            if !self.conflict && !self.save_failed {
                self.message = None;
            }
            self.screen(Screen::Compose, window, cx);
        } else if self.screen == Screen::Compose && self.keys {
            self.toggle_shortcuts(window, cx);
        } else {
            self.command(Command::Hide, window, cx);
        }
    }

    pub(super) fn key(&mut self, stroke: &Keystroke, window: &mut Window, cx: &mut Context<Self>) {
        if self.slash.is_some() {
            self.slash_key(stroke, window, cx);
            return;
        }
        let m = stroke.modifiers;
        let plain = !m.control && !m.alt && !m.platform && !m.shift;
        let ctrl = m.control && !m.alt && !m.platform;
        let key = stroke.key.as_str();
        let arrow = matches!(key, "up" | "down" | "left" | "right");
        if self.image_preview.is_some() {
            if key == "escape" && plain {
                self.escape(window, cx);
                cx.stop_propagation();
            } else if arrow && plain {
                window.focus_next();
                cx.stop_propagation();
            }
            return;
        }
        if self.keys && self.screen == Screen::Compose {
            if self.capture_shortcut(stroke, cx) {
                cx.stop_propagation();
                return;
            }
            if key == "escape" && plain {
                if self.shortcut_edit.is_some() {
                    self.finish_shortcuts(false, window, cx);
                } else {
                    self.toggle_shortcuts(window, cx);
                }
            } else if self.shortcut_edit.is_none()
                && self.bindings.lookup(stroke) == Some(Shortcut::Help)
            {
                self.toggle_shortcuts(window, cx);
            } else if (arrow && plain) || (key == "tab" && !m.control && !m.alt && !m.platform) {
                if matches!(key, "up" | "left") || m.shift {
                    window.focus_prev();
                } else {
                    window.focus_next();
                }
                if let Some(index) = super::shortcuts::SPECS.iter().position(|s| {
                    self.controls
                        .get(&format!("shortcut-{:?}", s.action))
                        .is_some_and(|handle| handle.is_focused(window))
                }) {
                    self.shortcut_scroll.scroll_to_item(index);
                }
            } else {
                // Allow native button activation; no compose command runs here.
                return;
            }
            cx.stop_propagation();
            return;
        }
        let editor_focused = self.editor.read(cx).focus_handle(cx).is_focused(window);
        if editor_focused
            && self
                .editor
                .update(cx, |input, cx| input.marked_text_range(window, cx))
                .is_some()
        {
            return; // Leave IME candidate / commit keystrokes with the editor.
        }

        if editor_focused && self.try_open_slash(stroke, window, cx) {
            cx.stop_propagation();
            return;
        }

        let time_focused = self.screen == Screen::Schedule
            && self.time.read(cx).focus_handle(cx).is_focused(window);
        if plain && self.screen == Screen::Schedule && self.calendar_focus.is_focused(window) {
            let offset = match key {
                "left" => -1,
                "right" => 1,
                "up" => -7,
                "down" => 7,
                _ => 0,
            };
            if offset != 0 {
                self.move_day(offset, window, cx);
                cx.stop_propagation();
                return;
            }
            if key == "enter" {
                self.time.update(cx, |input, cx| input.focus(window, cx));
                cx.stop_propagation();
                return;
            }
        }
        if arrow && plain && !editor_focused && self.success.is_none() {
            // Keep the time field's caret and IME navigation intact.
            if time_focused
                && (matches!(key, "left" | "right")
                    || self
                        .time
                        .update(cx, |input, cx| input.marked_text_range(window, cx))
                        .is_some())
            {
                return;
            }
            if matches!(key, "up" | "left") {
                window.focus_prev();
            } else {
                window.focus_next();
            }
            if self.screen == Screen::Targets
                && let Some(index) = self.picker_targets().iter().position(|target| {
                    self.controls
                        .get(&format!("target-{}", target.selector()))
                        .is_some_and(|focus| focus.is_focused(window))
                })
            {
                self.target_scroll.scroll_to_item(index);
            }
            cx.stop_propagation();
            return;
        }

        if matches!(self.screen, Screen::Compose | Screen::Targets)
            && let Some(action) = self.bindings.lookup(stroke)
        {
            let compose = self.screen == Screen::Compose;
            match action {
                Shortcut::Help if compose && self.success.is_none() => {
                    self.toggle_shortcuts(window, cx)
                }
                Shortcut::Send if compose => {
                    if let Some(mode) = self.mode() {
                        self.command(Command::Submit(mode), window, cx);
                    }
                }
                Shortcut::Mode if compose && self.can_switch_mode() => self.cycle_mode(window, cx),
                Shortcut::Schedule if compose => self.open_schedule(window, cx),
                Shortcut::Attach if compose => self.attach(window, cx),
                Shortcut::Tools if compose && !self.locked() => {
                    self.screen(Screen::Tools, window, cx)
                }
                Shortcut::Next | Shortcut::NextAlt if !self.locked() => {
                    self.step_target(1, window, cx)
                }
                Shortcut::Previous | Shortcut::PreviousAlt if !self.locked() => {
                    self.step_target(-1, window, cx)
                }
                Shortcut::Tab(index) if !self.locked() => {
                    let targets = self.targets();
                    if let Some(choice) = self.platform_choices(&targets).get(index)
                        && !choice.matches(&self.draft)
                    {
                        self.select(choice.selector(), window, cx);
                    }
                }
                _ => return,
            }
            cx.stop_propagation();
            return;
        }

        match key {
            "enter"
                if m.shift
                    && !m.control
                    && !m.platform
                    && !m.alt
                    && editor_focused
                    && self.screen == Screen::Compose
                    && !self.locked()
                    && !self.conflict =>
            {
                self.editor.update(cx, |input, cx| {
                    input.replace_text_in_range(None, "\n", window, cx)
                });
            }
            "escape" if plain => self.escape(window, cx),
            "enter"
                if plain && self.screen == Screen::Reset && self.pane_focus.is_focused(window) =>
            {
                self.reset(window, cx)
            }
            "enter"
                if plain
                    && self.screen == Screen::Schedule
                    && self.time.read(cx).focus_handle(cx).is_focused(window) =>
            {
                if self
                    .time
                    .update(cx, |input, cx| input.marked_text_range(window, cx))
                    .is_some()
                {
                    return;
                }
                self.apply_schedule(window, cx);
            }
            "v" if ctrl && !m.shift && editor_focused && self.screen == Screen::Compose => {
                self.paste(window, cx)
            }
            "c" if ctrl && !m.shift && editor_focused && self.screen == Screen::Compose => {
                let has_selection = self
                    .editor
                    .update(cx, |input, cx| input.selected_text_range(true, window, cx))
                    .is_some_and(|selection| !selection.range.is_empty());
                if has_selection || self.conflict {
                    return; // Let the input do ordinary selected-text copy.
                }
                if !self.locked() {
                    self.message = None;
                    self.screen(Screen::Reset, window, cx);
                }
            }
            _ => return,
        }
        cx.stop_propagation();
    }
}
