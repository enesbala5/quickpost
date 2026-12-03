//! Uninterrupted writing surface, thumbnails, and the footer.
use gpui::{
    Context, Div, InteractiveElement, ObjectFit, ParentElement, Stateful,
    StatefulInteractiveElement, Styled, StyledImage, Window, div, img, prelude::FluentBuilder, px,
    rgb, rgba,
};
use gpui_component::input::Input;
use quickpost_core::Media;

use super::{
    ACTIVE, EDGE, INK, MUTED, PLACEHOLDER, RULE, WARNING, column, keycap, quiet, row, title,
};
use crate::{
    composer::{Command, Composer, Screen},
    schedule,
};

impl Composer {
    pub(super) fn compose(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let enabled = !self.locked() && !self.conflict;
        // The input owns caret movement, scrolling, selection, and platform IME.
        // Leave it writable while the clipboard worker holds a captured selection.
        let disabled = self.locked() && self.busy != Some("Reading clipboard…");
        let editor = div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .child(
                Input::new(&self.editor)
                    .appearance(false)
                    .tab_index(0)
                    .disabled(disabled)
                    .h_full()
                    .p_0()
                    .text_size(px(15.5))
                    .line_height(px(23.)),
            )
            .when(self.draft.text.is_empty(), |el| {
                el.child(
                    quiet("Ctrl+V to paste · Ctrl+O to attach an image")
                        .absolute()
                        .top(px(27.))
                        .left_0()
                        .text_color(rgb(PLACEHOLDER)),
                )
            });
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

        let targets = self.targets();
        let available = targets.iter().any(|target| target.matches(&self.draft));
        let channels = self.channels(targets, window, cx);
        let mode_label = row()
            .gap_1()
            .child(self.mode.label())
            .child(div().text_color(rgb(MUTED)).child("▾"))
            .child(keycap("⇧Tab"));
        let submit_kind = self.mode.submit();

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
                    .child(
                        self.control(
                            "mode",
                            mode_label,
                            false,
                            enabled,
                            cx,
                            |this, window, cx| this.cycle_mode(window, cx),
                        )
                        .text_size(px(11.)),
                    ),
            )
            .children(
                self.counts()
                    .map(|counts| counts.flex_1().min_w_0().justify_end()),
            )
            .child(
                row()
                    .gap_1()
                    .flex_shrink_0()
                    .child(
                        self.control(
                            "keys-key",
                            row().gap_1().child("Shortcuts").child(keycap("F1")),
                            self.keys,
                            true,
                            cx,
                            Self::toggle_shortcuts,
                        )
                        .text_size(px(11.)),
                    )
                    .child(
                        self.control(
                            "send-key",
                            "Send",
                            false,
                            enabled,
                            cx,
                            move |this, window, cx| {
                                this.command(Command::Submit(submit_kind), window, cx)
                            },
                        )
                        .ml_1()
                        .px_3()
                        .text_size(px(13.))
                        .bg(rgba(ACTIVE))
                        .text_color(rgb(INK)),
                    ),
            );

        let body = if self.keys {
            self.shortcuts(enabled, cx)
        } else {
            column()
                .flex_1()
                .min_h_0()
                .gap_1()
                .child(editor)
                .children(thumbs)
                .children(schedule)
                .when(!available, |el| {
                    el.child(quiet(format!(
                        "No publisher for {} · choose a configured destination",
                        self.draft.target.platform_id
                    )))
                })
        };

        column()
            .flex_1()
            .min_h_0()
            .gap_1()
            .child(body)
            .child(chrome)
    }

    fn shortcuts(&mut self, enabled: bool, cx: &Context<Self>) -> Div {
        fn entry(label: &'static str, keys: &'static str) -> Div {
            row()
                .w_full()
                .justify_between()
                .gap_2()
                .child(label)
                .child(keycap(keys))
        }

        let attach = self.control(
            "attach",
            entry("Attach image…", "Ctrl O"),
            false,
            enabled,
            cx,
            Self::attach,
        );
        let tools = self.control(
            "tools",
            entry("Tools…", "Ctrl K"),
            false,
            enabled,
            cx,
            |this, window, cx| {
                this.screen(Screen::Tools, window, cx);
            },
        );

        column().flex_1().min_h_0().child(
            column()
                .id("shortcut-list")
                .overflow_y_scroll()
                .gap_2()
                .child(title("Keyboard shortcuts"))
                .child(
                    row()
                        .items_start()
                        .gap_6()
                        .text_size(px(12.))
                        .child(
                            column()
                                .flex_1()
                                .gap_1p5()
                                .child(entry("New line", "Enter").px_1p5())
                                .child(entry("Paste", "Ctrl V").px_1p5())
                                .child(entry("Copy / reset", "Ctrl C").px_1p5())
                                .child(entry("Set time", "Ctrl ⇧↵").px_1p5())
                                .child(attach.text_color(rgb(INK))),
                        )
                        .child(
                            column()
                                .flex_1()
                                .gap_1p5()
                                .child(entry("Send", "Ctrl ↵").px_1p5())
                                .child(entry("Switch channel", "Alt ← / →").px_1p5())
                                .child(entry("Move focus", "Tab").px_1p5())
                                .child(entry("Close shortcuts", "Esc").px_1p5())
                                .child(tools.text_color(rgb(INK))),
                        ),
                ),
        )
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
