//! The command token is typed inline. A temporary copy of the composer holds it so
//! autosave and draft undo never see `/attach` while the menu is open.
use gpui::{AppContext, Context, Entity, EntityInputHandler, Keystroke, Subscription, Window};
use gpui_component::input::{InputEvent, InputState};

use super::{
    Composer, Screen,
    slash::{self, SlashAction, SlashCommand},
};

pub(crate) struct SlashSession {
    pub input: Entity<InputState>,
    pub selected: usize,
    pub needs_initial_scroll: bool,
    anchor: usize,
    _change: Subscription,
}

fn typed_slash(stroke: &Keystroke) -> bool {
    let m = stroke.modifiers;
    !m.control && !m.platform && !m.alt && stroke.key_char.as_deref().unwrap_or(&stroke.key) == "/"
}

impl Composer {
    pub fn slash_matches(&self, cx: &Context<Self>) -> Vec<&'static SlashCommand> {
        let Some(session) = &self.slash else {
            return Vec::new();
        };
        let value = session.input.read(cx).value();
        let Some(query) = slash::query(&self.draft.text, session.anchor, &value) else {
            return Vec::new();
        };
        slash::matches(query)
            .into_iter()
            .filter(|command| command.action != SlashAction::Schedule || self.can_schedule())
            .filter(|command| command.action != SlashAction::Mode || self.can_switch_mode())
            .collect()
    }

    pub(super) fn try_open_slash(
        &mut self,
        stroke: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !typed_slash(stroke)
            || self.screen != Screen::Compose
            || self.keys
            || self.locked()
            || self.conflict
        {
            return false;
        }
        let Some((anchor, mut position)) = self.editor.update(cx, |input, cx| {
            let anchor = input.cursor();
            (input
                .selected_text_range(true, window, cx)
                .is_some_and(|s| s.range.is_empty())
                && self.draft.text.get(..anchor).is_some_and(|prefix| {
                    prefix.chars().next_back().is_none_or(char::is_whitespace)
                })
                && input.value().as_str() == self.draft.text)
                .then(|| (anchor, input.cursor_position()))
        }) else {
            return false;
        };

        let mut value = self.draft.text.clone();
        value.insert(anchor, '/');
        position.character += 1;
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .multi_line(true)
                .default_value(value)
        });
        input.update(cx, |input, cx| {
            input.set_cursor_position(position, window, cx)
        });
        let change = cx.subscribe_in(&input, window, |this, input, event, window, cx| {
            if let InputEvent::Change = event
                && let Some(session) = &mut this.slash
                && &session.input == input
            {
                let value = input.read(cx).value();
                if slash::query(&this.draft.text, session.anchor, &value).is_some() {
                    session.selected = 0;
                    cx.notify();
                } else {
                    // An edit outside the token (or deleting the slash) dismisses it.
                    this.close_slash(window, cx);
                }
            }
        });
        self.slash = Some(SlashSession {
            input,
            selected: 0,
            needs_initial_scroll: true,
            anchor,
            _change: change,
        });
        cx.notify();
        true
    }

    pub fn close_slash(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.slash.take().is_some() {
            self.focus_editor(window, cx);
            cx.notify();
        }
    }

    pub(super) fn slash_key(
        &mut self,
        stroke: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(session) = &self.slash else { return };
        if session
            .input
            .update(cx, |input, cx| input.marked_text_range(window, cx))
            .is_some()
        {
            return;
        }
        let plain = !stroke.modifiers.modified();
        let selected = session.selected;
        let value = session.input.read(cx).value();
        let empty_at_slash = slash::query(&self.draft.text, session.anchor, &value) == Some("")
            && session.input.read(cx).cursor() == session.anchor + 1;
        match stroke.key.as_str() {
            "escape" if plain => self.close_slash(window, cx),
            "up" | "down" if plain => {
                let delta = if stroke.key == "up" { -1 } else { 1 };
                let next = slash::move_selection(selected, delta, self.slash_matches(cx).len());
                if let Some(session) = &mut self.slash {
                    session.selected = next;
                }
                cx.notify();
            }
            "enter" if plain => self.choose_slash(selected, window, cx),
            "enter" | "tab" => {} // Never submit a draft or move focus while filtering.
            _ if empty_at_slash && typed_slash(stroke) => {
                self.close_slash(window, cx);
                self.editor.update(cx, |input, cx| {
                    input.replace_text_in_range(None, "/", window, cx)
                });
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    pub fn choose_slash(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.screen != Screen::Compose || self.locked() || self.conflict {
            return;
        }
        let Some(command) = self.slash_matches(cx).get(index).copied() else {
            return;
        };
        self.close_slash(window, cx);
        match command.action {
            SlashAction::Targets => self.screen(Screen::Targets, window, cx),
            SlashAction::Schedule => self.open_schedule(window, cx),
            SlashAction::Attach => self.attach(window, cx),
            SlashAction::Tools => self.screen(Screen::Tools, window, cx),
            SlashAction::Mode => self.cycle_mode(window, cx),
            SlashAction::Shortcuts => self.toggle_shortcuts(window, cx),
            SlashAction::Reset => self.screen(Screen::Reset, window, cx),
        }
    }
}
