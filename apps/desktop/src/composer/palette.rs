//! The command query belongs to its own input, never to the autosaved draft.
use gpui::{AppContext, Context, Entity, EntityInputHandler, Keystroke, Subscription, Window};
use gpui_component::input::{InputEvent, InputState};

use super::{
    Composer, Screen,
    slash::{self, SlashAction, SlashCommand},
};

fn typed_slash(stroke: &Keystroke) -> bool {
    let m = stroke.modifiers;
    !m.control && !m.platform && !m.alt && stroke.key_char.as_deref().unwrap_or(&stroke.key) == "/"
}

impl Composer {
    pub(super) fn new_slash_input(
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Entity<InputState>, Subscription) {
        let input = cx.new(|cx| InputState::new(window, cx));
        let change = cx.subscribe(&input, |this, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                this.slash_selected = 0;
                cx.notify();
            }
        });
        (input, change)
    }

    pub fn slash_matches(&self, cx: &Context<Self>) -> Vec<&'static SlashCommand> {
        let can_switch_mode = self.can_switch_mode();
        slash::matches(self.slash_input.read(cx).value().as_str())
            .into_iter()
            .filter(|command| command.action != SlashAction::Schedule || self.can_schedule())
            .filter(|command| command.action != SlashAction::Mode || can_switch_mode)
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
        let at_boundary = self.editor.update(cx, |input, cx| {
            input
                .selected_text_range(true, window, cx)
                .is_some_and(|s| s.range.is_empty())
                && input.value()[..input.cursor()]
                    .chars()
                    .next_back()
                    .is_none_or(char::is_whitespace)
        });
        if at_boundary {
            self.slash_open = true;
            self.slash_selected = 0;
            self.slash_input.update(cx, |input, cx| {
                input.set_value("", window, cx);
                input.focus(window, cx);
            });
            cx.notify();
        }
        at_boundary
    }

    pub fn close_slash(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.slash_open = false;
        self.focus_editor(window, cx);
        cx.notify();
    }

    /// Called instead of the compose shortcut handler while the picker owns input.
    pub(super) fn slash_key(
        &mut self,
        stroke: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .slash_input
            .update(cx, |input, cx| input.marked_text_range(window, cx))
            .is_some()
        {
            return;
        }
        let plain = !stroke.modifiers.modified();
        let empty = self.slash_input.read(cx).value().is_empty();
        match stroke.key.as_str() {
            "escape" if plain => self.close_slash(window, cx),
            "backspace" if plain && empty => self.close_slash(window, cx),
            "up" | "down" if plain => {
                let delta = if stroke.key == "up" { -1 } else { 1 };
                self.slash_selected =
                    slash::move_selection(self.slash_selected, delta, self.slash_matches(cx).len());
                cx.notify();
            }
            "enter" if plain => self.choose_slash(self.slash_selected, window, cx),
            "enter" | "tab" => {} // Never submit the post or tab into hidden compose controls.
            _ if empty && typed_slash(stroke) => {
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
        if !self.slash_open || self.screen != Screen::Compose || self.locked() || self.conflict {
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
