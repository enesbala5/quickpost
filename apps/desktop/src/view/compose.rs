//! Uninterrupted writing surface, thumbnails, and the footer.
use gpui::{
    Context, Div, Entity, Focusable, HighlightStyle, InteractiveElement, MouseButton, ObjectFit,
    ParentElement, Pixels, Stateful, StatefulInteractiveElement, Styled, StyledImage, StyledText,
    Window, div, img, prelude::FluentBuilder, px, rgb, rgba,
};
use gpui_component::input::{Input, InputState};
use quickpost_core::Media;

use super::{ACTIVE, EDGE, INK, MUTED, PLACEHOLDER, RULE, WARNING, column, keycap, quiet, row};
use crate::{
    composer::{Command, Composer, Mode, TargetChoice, shortcuts::Shortcut},
    schedule,
};

const EDITOR_LINE: f32 = 23.;
const EDITOR_MIN: f32 = 6. * EDITOR_LINE;
const ROW_HEIGHT: f32 = 28.;
const ROW_GAP: f32 = 2.;
const MENU_GAP: f32 = 4.;

fn palette_height(rows: usize) -> Pixels {
    px(rows as f32 * ROW_HEIGHT + (rows - 1) as f32 * ROW_GAP)
}

/// Menu under the caret line, inside the composer. Never covers the token itself.
fn slash_menu_place(height: Pixels, caret_line: u32) -> (usize, Pixels) {
    let below = px((caret_line as f32 + 1.) * EDITOR_LINE + MENU_GAP);
    let rows = (1..=3)
        .rev()
        .find(|&rows| height >= below + palette_height(rows))
        .unwrap_or(1);
    let menu = palette_height(rows);
    let top = if below + menu <= height {
        below
    } else {
        (height - menu).max(px(EDITOR_LINE))
    };
    (rows, top)
}

fn draft_input(state: &Entity<InputState>) -> Input {
    Input::new(state)
        .appearance(false)
        .tab_index(0)
        .p_0()
        .text_size(px(15.5))
        .line_height(px(EDITOR_LINE))
}

fn destination_placeholder(mode: Option<&Mode>, target: Option<&TargetChoice>) -> Div {
    let text = if let (Some(mode), Some(target)) = (mode, target) {
        let label = &target.destination.label;
        let mut prompt = format!("{} {label}", mode.label);
        let handle = target.account_label().map(|label| {
            prompt.push(' ');
            let start = prompt.len();
            prompt.push_str(label);
            (
                start..prompt.len(),
                HighlightStyle {
                    color: Some(rgba((MUTED << 8) | 0x80).into()),
                    ..Default::default()
                },
            )
        });
        if !label.starts_with(&target.provider_label()) {
            prompt.push_str(" with ");
            prompt.push_str(&target.provider_label());
        }
        StyledText::new(prompt).with_highlights(handle)
    } else {
        StyledText::new("Choose a destination…")
    };
    placeholder_line().child(text)
}

fn placeholder_line() -> Div {
    div()
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .truncate()
        .text_size(px(15.5))
        .line_height(px(23.))
        .text_color(rgb(MUTED))
}

impl Composer {
    pub(super) fn compose(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        error: Option<Div>,
    ) -> Div {
        let enabled = self.slash.is_none() && !self.locked() && !self.conflict;
        // The input owns caret movement, scrolling, selection, and platform IME.
        // Leave it writable while the clipboard worker holds a captured selection.
        let disabled = self.locked() && self.busy != Some("Reading clipboard…");
        let targets = self.targets();
        let target = targets.iter().find(|target| target.matches(&self.draft));
        let mode = self.mode();
        // A leftover space is still an empty composer: keep the prompt and the
        // shortcut hint, instead of a blank field that only says "1 chars".
        let blank = self.draft.text.trim().is_empty();
        let show_placeholder = error.is_none() && blank && self.slash.is_none();
        let tip = show_placeholder.then(|| {
            row()
                .mt_2()
                .gap_2()
                .child(
                    self.control(
                        "keys-key",
                        row()
                            .gap_1()
                            .child("Shortcuts")
                            .child(keycap(self.bindings.label(Shortcut::Help))),
                        false,
                        true,
                        cx,
                        Self::toggle_shortcuts,
                    ),
                )
                .child(quiet("Type / for commands").text_color(rgb(PLACEHOLDER)))
        });
        let editor = if let Some(session) = &mut self.slash {
            let highlighted = session.selected;
            let input = session.input.clone();
            let initial_scroll = std::mem::take(&mut session.needs_initial_scroll);
            // Same slot and same text metrics as the composer. The token stays in
            // this field (`/atta`); the menu floats under the caret and does not
            // become a second input or grow the window.
            let measured = self.editor_height.get();
            let height = if measured > px(0.) {
                measured
            } else {
                px(EDITOR_MIN)
            };
            let caret_line = input.read(cx).cursor_position().line;
            let (visible_rows, menu_top) = slash_menu_place(height, caret_line);
            column()
                .relative()
                .h(height)
                .w_full()
                .flex_shrink_0()
                .overflow_hidden()
                .when(initial_scroll, |el| {
                    let input = input.downgrade();
                    el.on_children_prepainted(move |_, window, cx| {
                        let input = input.clone();
                        window.defer(cx, move |window, cx| {
                            // Scroll the caret into view once the field has layout.
                            if let Some(input) = input.upgrade()
                                && input.read(cx).focus_handle(cx).is_focused(window)
                            {
                                input.update(cx, |input, cx| {
                                    input.set_cursor_position(input.cursor_position(), window, cx);
                                });
                            }
                        });
                    })
                })
                .child(draft_input(&input).h(height))
                .child(
                    div()
                        .occlude()
                        .absolute()
                        .left_0()
                        .right_0()
                        .top(menu_top)
                        .child(self.slash_palette(highlighted, visible_rows, cx)),
                )
        } else {
            column()
                .relative()
                .w_full()
                .flex_grow()
                .min_h(px(EDITOR_LINE + MENU_GAP + ROW_HEIGHT))
                .overflow_hidden()
                .when(show_placeholder, |el| {
                    el.child(destination_placeholder(mode.as_ref(), target))
                })
                .child(draft_input(&self.editor).disabled(disabled))
                .children(tip)
        };

        let media = self.draft.media.clone();
        let thumbs = (!media.is_empty()).then(|| self.thumbnails(&media, true, cx));
        let scheduled = self
            .draft
            .schedule
            .as_ref()
            .map(|time| schedule::label(&time.at));
        let schedule = scheduled.as_ref().map(|label| {
            let can_schedule = self.can_schedule();
            self.control(
                "schedule-summary",
                if can_schedule {
                    format!("Scheduled for {label}")
                } else {
                    format!("Clear schedule · {label}")
                },
                true,
                enabled,
                cx,
                move |this, window, cx| {
                    if can_schedule {
                        this.open_schedule(window, cx)
                    } else {
                        this.clear_schedule(window, cx)
                    }
                },
            )
        });

        let account_picker = target.and_then(|current| {
            let multiple = targets
                .iter()
                .filter(|choice| choice.destination.platform_id == current.destination.platform_id)
                .take(2)
                .count()
                > 1;
            if !multiple && current.account_label().is_none() {
                return None;
            }
            let label = current
                .account_label()
                .map(str::to_owned)
                .unwrap_or_else(|| {
                    if current.destination.account_id == "default" {
                        current.provider_label()
                    } else {
                        current.destination.account_id.clone()
                    }
                });
            Some(
                self.control(
                    "account-picker",
                    row()
                        .min_w_0()
                        .gap_1()
                        .child(div().truncate().child(label))
                        .child(div().flex_shrink_0().child("▾")),
                    false,
                    enabled,
                    cx,
                    Self::open_accounts,
                )
                .flex_shrink_0()
                .max_w(px(130.)),
            )
        });
        let channels = self.channels(&targets, window, cx);
        let can_switch_mode = self.can_switch_mode();
        let mode_switch = mode.as_ref().filter(|_| can_switch_mode).map(|mode| {
            self.control(
                "mode",
                row()
                    .gap_1()
                    .text_size(px(11.))
                    .child(mode.label.clone())
                    .child(div().text_color(rgb(MUTED)).child("▾"))
                    .child(keycap(self.bindings.label(Shortcut::Mode))),
                false,
                enabled,
                cx,
                Self::cycle_mode,
            )
        });

        let chrome = row()
            .border_t_1()
            .border_color(rgba(RULE))
            .pt_1p5()
            .justify_between()
            .gap_3()
            .child(
                row()
                    .id("chrome-left")
                    .gap_1()
                    .min_w_0()
                    .overflow_x_scroll()
                    .children(channels)
                    .children(mode_switch)
                    .when(!can_switch_mode, |el| {
                        el.children(target.map(|t| quiet(t.provider_label())))
                    })
                    .children(account_picker),
            )
            .children(
                self.counts()
                    .map(|counts| counts.flex_1().min_w_0().justify_end()),
            )
            .child(row().gap_1().flex_shrink_0().children(mode.map(|mode| {
                let label = match target {
                    Some(t) if t.publisher == "karakeep" => "Save to Karakeep".to_owned(),
                    _ => "Send".to_owned(),
                };
                self.control(
                    "send-key",
                    row()
                        .gap_1p5()
                        .text_size(px(13.))
                        .text_color(rgb(INK))
                        .child(label)
                        .child(keycap(self.bindings.label(Shortcut::Send)).text_color(rgb(INK))),
                    false,
                    enabled,
                    cx,
                    move |this, window, cx| this.command(Command::Submit(mode.clone()), window, cx),
                )
                .ml_1()
                .px_3()
                .bg(rgba(ACTIVE))
            })));

        let editor_height = self.editor_height.clone();
        let measure_editor = self.slash.is_none();
        let body = column()
            .gap_1()
            .child(
                column()
                    .min_h(px(EDITOR_MIN))
                    .gap_1()
                    .on_children_prepainted(move |bounds, _, _| {
                        if measure_editor && let Some(editor) = bounds.last() {
                            editor_height.set(editor.size.height);
                        }
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| this.focus_editor(window, cx)),
                    )
                    .children(error)
                    .child(editor),
            )
            .children(thumbs)
            .children(schedule);

        column().gap_1().child(body).child(chrome)
    }

    fn slash_palette(&self, highlighted: usize, visible_rows: usize, cx: &Context<Self>) -> Div {
        let matches = self.slash_matches(cx);
        let count = matches.len();
        let start = highlighted
            .saturating_sub(visible_rows / 2)
            .min(count.saturating_sub(visible_rows));
        column()
            .h(palette_height(visible_rows))
            .flex_shrink_0()
            .gap(px(ROW_GAP))
            .when(count == 0, |el| {
                el.child(quiet("No matching commands").px_2())
            })
            .children(
                matches
                    .iter()
                    .enumerate()
                    .skip(start)
                    .take(visible_rows)
                    .map(|(index, command)| {
                        let selected = index == highlighted;
                        let name = command.name;
                        let description = command.description;
                        row()
                            .id(("slash-command", index))
                            .cursor_pointer()
                            .hover(|el| el.bg(rgba(ACTIVE)))
                            .w_full()
                            .h(px(ROW_HEIGHT))
                            .flex_shrink_0()
                            .gap_3()
                            .px_2()
                            .rounded_sm()
                            .when(selected, |el| el.bg(rgba(ACTIVE)).text_color(rgb(INK)))
                            .child(div().w(px(10.)).flex_shrink_0().child(if selected {
                                "›"
                            } else {
                                ""
                            }))
                            .child(div().w(px(105.)).flex_shrink_0().child(format!("/{name}")))
                            .child(quiet(description).truncate().min_w_0().flex_1())
                            .children(command.key_label(&self.bindings).map(keycap))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.choose_slash(index, window, cx)
                            }))
                    }),
            )
    }

    fn counts(&self) -> Option<Stateful<Div>> {
        let limit = self.target().and_then(|choice| choice.destination.limit);
        let count = self.draft.text.chars().count();
        let blank = self.draft.text.trim().is_empty();
        let count_label = limit
            .map(|limit| format!("{count} / {limit}"))
            .or_else(|| (!blank && count > 0).then(|| format!("{count} chars")));
        if count_label.is_none() && self.status_items.is_empty() {
            return None;
        }
        Some(
            row()
                .id("footer-items")
                .overflow_x_scroll()
                .gap_3()
                .text_xs()
                .when_some(count_label, |el, label| {
                    el.child(
                        div()
                            .text_color(rgb(if limit.is_some_and(|limit| count > limit) {
                                WARNING
                            } else {
                                MUTED
                            }))
                            .child(label),
                    )
                })
                .children(self.status_items.iter().map(|item| {
                    div()
                        .whitespace_nowrap()
                        .text_color(rgb(if matches!(item.tone.as_str(), "warning" | "error") {
                            WARNING
                        } else {
                            MUTED
                        }))
                        .child(item.text.clone())
                })),
        )
    }

    pub(super) fn thumbnails(
        &mut self,
        media: &[Media],
        removable: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let enabled = self.slash.is_none() && !self.locked() && !self.conflict;
        row()
            .id("thumbnails")
            .w_full()
            .min_w_0()
            .overflow_x_scroll()
            .gap_2()
            .children(media.iter().enumerate().map(|(index, image)| {
                let path = image.path.clone();
                let mut tile = column()
                    .flex_shrink_0()
                    .w(px(64.))
                    .items_center()
                    .gap_0p5()
                    .child(
                        self.control(
                            format!("preview-image-{index}"),
                            img(image.path.clone())
                                .size_full()
                                .object_fit(ObjectFit::Contain),
                            false,
                            !self.locked(),
                            cx,
                            move |this, window, cx| this.open_image(path.clone(), window, cx),
                        )
                        .p_0()
                        .w_full()
                        .h(px(44.))
                        .border_1()
                        .border_color(rgb(EDGE))
                        .overflow_hidden(),
                    );
                if removable {
                    let path = image.path.clone();
                    tile = tile.child(self.control(
                        format!("remove-{index}"),
                        format!("Remove {}", index + 1),
                        false,
                        enabled,
                        cx,
                        move |this, window, cx| {
                            this.remove_media(&path, window, cx);
                        },
                    ));
                }
                tile
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slash_menu_sits_under_the_token_line() {
        let (rows, top) = slash_menu_place(px(EDITOR_MIN), 0);
        assert_eq!(rows, 3);
        assert_eq!(top, px(EDITOR_LINE + MENU_GAP));
    }
}
