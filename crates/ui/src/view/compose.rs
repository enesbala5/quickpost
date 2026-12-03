//! Uninterrupted writing surface, thumbnails, and the footer.
use gpui::{
    Context, Div, InteractiveElement, ObjectFit, ParentElement, Stateful,
    StatefulInteractiveElement, Styled, StyledImage, div, img, prelude::FluentBuilder, px, rgb,
};
use gpui_component::{input::Input, tooltip::Tooltip};
use quickpost_core::Media;

use super::{EDGE, MUTED, WARNING, column, quiet, row};
use crate::{
    composer::{Command, Composer, Mode, Screen},
    schedule,
};

impl Composer {
    pub(super) fn compose(&mut self, cx: &mut Context<Self>) -> Div {
        let enabled = !self.locked() && !self.conflict;
        let placeholder = self.draft.text.is_empty().then(|| {
            div()
                .text_sm()
                .text_color(rgb(MUTED))
                .child("Write something…")
        });

        // The input owns caret movement, scrolling, selection, and platform IME.
        // Leave it writable while the clipboard worker holds a captured selection.
        let disabled = self.locked() && self.busy != Some("Reading clipboard…");
        let editor = div().flex_1().min_h_0().w_full().overflow_hidden().child(
            Input::new(&self.editor)
                .appearance(false)
                .tab_index(0)
                .disabled(disabled)
                .h_full()
                .p_0()
                .text_size(px(15.))
                .line_height(px(22.)),
        );
        let media = self.draft.media.clone();
        let thumbs = (!media.is_empty()).then(|| self.thumbnails(&media, true, cx));
        let scheduled = self
            .draft
            .schedule
            .as_ref()
            .map(|time| schedule::label(&time.at));
        let schedule = scheduled.as_ref().map(|label| {
            self.control(
                "schedule-summary",
                format!("Scheduled for {label}"),
                true,
                enabled,
                cx,
                Self::open_schedule,
            )
        });

        let channel = self
            .target()
            .map(|choice| choice.badge())
            .unwrap_or_else(|| self.draft.target.platform_id.to_uppercase());
        let available = self.targets().iter().any(|target| target.matches(&self.draft));
        let action = match self.mode {
            Mode::Draft => "Draft",
            Mode::Post if scheduled.is_some() => "Schedule",
            Mode::Post => "Post",
        };
        let mode_label = format!("{} ▾", self.mode.label());
        let submit_kind = self.mode.submit();

        let chrome = row()
            .border_t_1()
            .border_color(rgb(EDGE))
            .pt_1p5()
            .justify_between()
            .gap_2()
            .child(
                row()
                    .id("chrome-left")
                    .gap_1()
                    .min_w_0()
                    .overflow_x_scroll()
                    .child(self.control(
                        "mode",
                        mode_label,
                        true,
                        enabled,
                        cx,
                        |this, window, cx| this.cycle_mode(window, cx),
                    ))
                    .child(quiet("·"))
                    .child(
                        self.control(
                            "channel",
                            channel,
                            true,
                            enabled,
                            cx,
                            |this, window, cx| this.screen(Screen::Targets, window, cx),
                        )
                        .tooltip(|window, cx| {
                            Tooltip::new("Ctrl+Tab · switch channel").build(window, cx)
                        }),
                    ),
            )
            .child(
                row()
                    .gap_0p5()
                    .flex_shrink_0()
                    .child(self.control(
                        "send-key",
                        format!("Ctrl ↵ {action}"),
                        false,
                        enabled,
                        cx,
                        move |this, window, cx| {
                            this.command(Command::Submit(submit_kind), window, cx)
                        },
                    ))
                    .child(quiet("·"))
                    .child(self.control(
                        "hide-key",
                        "Esc",
                        false,
                        !self.locked() && !self.conflict,
                        cx,
                        |this, window, cx| this.command(Command::Hide, window, cx),
                    )),
            );

        let hints = row()
            .gap_2()
            .flex_wrap()
            .child(quiet("⇧Tab Mode"))
            .child(quiet("Ctrl+Tab Channel"))
            .child(quiet("Ctrl+⇧↵ Time"))
            .child(self.control(
                "keys-key",
                if self.keys { "F1 Hide" } else { "F1 Keys" },
                self.keys,
                true,
                cx,
                |this, _, cx| {
                    this.keys = !this.keys;
                    cx.notify();
                },
            ));

        let keys = self.keys.then(|| {
            column()
                .gap_0p5()
                .child(quiet(
                    "Enter  New line · Alt+←/→  Channel · Ctrl+O  Image · Ctrl+K  Tools",
                ))
                .child(quiet(
                    "Ctrl+V  Paste · Ctrl+C  Copy / reset · Tab  Move focus",
                ))
                .child(
                    row()
                        .gap_1()
                        .child(self.control(
                            "attach",
                            "Ctrl+O Image…",
                            false,
                            enabled,
                            cx,
                            Self::attach,
                        ))
                        .child(self.control(
                            "tools",
                            "Ctrl+K Tools…",
                            false,
                            enabled,
                            cx,
                            |this, window, cx| this.screen(Screen::Tools, window, cx),
                        )),
                )
        });

        column()
            .flex_1()
            .min_h_0()
            .gap_1()
            .children(placeholder)
            .child(editor)
            .children(thumbs)
            .children(schedule)
            .children(self.counts())
            .when(!available, |el| {
                el.child(quiet(format!(
                    "No publisher for {} · choose a configured destination",
                    self.draft.target.platform_id
                )))
            })
            .child(chrome)
            .child(hints)
            .children(keys)
    }

    fn counts(&self) -> Option<Stateful<Div>> {
        let limit = self.target().and_then(|choice| choice.destination.limit);
        let count = self.draft.text.chars().count();
        let count_label = limit
            .map(|limit| format!("{count} / {limit}"))
            .or_else(|| (count > 0).then(|| format!("{count} chars")));
        if count_label.is_none() && self.status_items.is_empty() && self.status_error.is_none() {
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
                }))
                .when_some(self.status_error.clone(), |el, error| {
                    el.child(div().text_color(rgb(WARNING)).truncate().child(error))
                }),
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
                let mut tile = column()
                    .flex_shrink_0()
                    .w(px(64.))
                    .items_center()
                    .gap_0p5()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .w_full()
                            .h(px(44.))
                            .border_1()
                            .border_color(rgb(EDGE))
                            .overflow_hidden()
                            .child(
                                img(image.path.clone())
                                    .size_full()
                                    .object_fit(ObjectFit::Contain),
                            ),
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
