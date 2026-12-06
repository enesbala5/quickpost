//! Uninterrupted writing surface, thumbnails, and the footer.
use gpui::{
    Context, Div, HighlightStyle, InteractiveElement, MouseButton, ObjectFit, ParentElement,
    Stateful, StatefulInteractiveElement, Styled, StyledImage, StyledText, Window, div, img,
    prelude::FluentBuilder, px, rgb, rgba,
};
use gpui_component::input::Input;
use quickpost_core::Media;

use super::{ACTIVE, EDGE, INK, MUTED, PLACEHOLDER, RULE, WARNING, column, keycap, quiet, row};
use crate::{
    composer::{Command, Composer, Mode, TargetChoice, shortcuts::Shortcut},
    schedule,
};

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
        let enabled = !self.locked() && !self.conflict;
        // The input owns caret movement, scrolling, selection, and platform IME.
        // Leave it writable while the clipboard worker holds a captured selection.
        let disabled = self.locked() && self.busy != Some("Reading clipboard…");
        let targets = self.targets();
        let target = targets.iter().find(|target| target.matches(&self.draft));
        let mode = self.mode();
        // A leftover space is still an empty composer: keep the prompt and the
        // shortcut hint, instead of a blank field that only says "1 chars".
        let blank = self.draft.text.trim().is_empty();
        let show_placeholder = error.is_none() && blank;
        let tip = (show_placeholder && !self.slash_open).then(|| {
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
        let editor = div()
            .relative()
            .w_full()
            .overflow_hidden()
            .when(show_placeholder, |el| {
                el.child(destination_placeholder(mode.as_ref(), target))
            })
            .child(
                Input::new(&self.editor)
                    .appearance(false)
                    .tab_index(0)
                    .disabled(disabled)
                    .p_0()
                    .text_size(px(15.5))
                    .line_height(px(23.)),
            );
        if self.slash_open {
            let editor = editor.child(div().absolute().inset_0().on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| this.close_slash(window, cx)),
            ));
            return column()
                .gap_2()
                .children(error)
                .child(editor)
                .child(self.slash_palette(cx));
        }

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

        let body = column()
            .gap_1()
            .child(
                column()
                    .min_h(px(6. * 23.))
                    .gap_1()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| this.focus_editor(window, cx)),
                    )
                    .children(error)
                    .child(editor)
                    .children(tip),
            )
            .children(thumbs)
            .children(schedule);

        column().gap_1().child(body).child(chrome)
    }

    fn slash_palette(&self, cx: &Context<Self>) -> Div {
        const VISIBLE_ROWS: usize = 5;
        const ROW_HEIGHT: f32 = 28.;
        const ROW_GAP: f32 = 2.;

        let matches = self.slash_matches(cx);
        let count = matches.len();
        let start = self
            .slash_selected
            .saturating_sub(VISIBLE_ROWS / 2)
            .min(count.saturating_sub(VISIBLE_ROWS));
        column()
            .pt_1()
            .gap_1()
            .child(
                column()
                    .gap(px(ROW_GAP))
                    .when(count == 0, |el| el.child(quiet("No matching commands")))
                    .children(
                        matches
                            .iter()
                            .enumerate()
                            .skip(start)
                            .take(VISIBLE_ROWS)
                            .map(|(index, command)| {
                                let selected = index == self.slash_selected;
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
                                    .child(
                                        div().w(px(105.)).flex_shrink_0().child(format!("/{name}")),
                                    )
                                    .child(quiet(description).truncate().min_w_0().flex_1())
                                    .children(command.key_label(&self.bindings).map(keycap))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.choose_slash(index, window, cx)
                                    }))
                            }),
                    ),
            )
            .child(
                row()
                    .justify_between()
                    .gap_2()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(
                        row()
                            .flex_1()
                            .min_w_0()
                            .gap_2()
                            .child(format!(
                                "{}/{}",
                                (self.slash_selected + 1).min(count),
                                count
                            ))
                            .child("/")
                            .child(
                                Input::new(&self.slash_input)
                                    .appearance(false)
                                    .flex_1()
                                    .min_w_0()
                                    .p_0()
                                    .text_xs()
                                    .h(px(20.)),
                            ),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .child("↑ ↓ move · Enter choose · Esc close"),
                    ),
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
        let enabled = !self.locked() && !self.conflict;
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
