//! Temporary sheets for destinations, scheduling, reset, and modules.
use gpui::{
    Context, Div, InteractiveElement, ParentElement, Stateful, StatefulInteractiveElement, Styled,
    div, prelude::FluentBuilder, px, rgba,
};
use gpui_component::{Sizable, calendar::Calendar, input::Input};

use super::{FOCUS, column, quiet, row, title};
use crate::composer::{Command, Composer, Mode, Screen};

impl Composer {
    pub(super) fn target_picker(&mut self, cx: &Context<Self>) -> Div {
        let targets = self.picker_targets();
        let enabled = !self.locked() && !self.conflict;
        let heading = if self.account_platform.is_some() {
            "Choose account"
        } else {
            "Destination"
        };
        let mut body = column().gap_3().child(title(heading));
        if targets.is_empty() {
            body = body.child(quiet(
                "No configured targets. Link a publisher with quickpost module link.",
            ));
        } else {
            body = body.child(
                column()
                    .id("configured-targets")
                    .max_h(px(240.))
                    .overflow_y_scroll()
                    .track_scroll(&self.target_scroll.clone())
                    .gap_1()
                    .children(targets.into_iter().map(|choice| {
                        let selector = choice.selector();
                        let current = choice.matches(&self.draft);
                        let publisher = choice.provider_label();
                        let mut label = choice.destination.label.clone();
                        if let Some(account) = choice.account_label().or_else(|| {
                            (choice.destination.account_id != "default")
                                .then_some(choice.destination.account_id.as_str())
                        }) {
                            label.push(' ');
                            label.push_str(account);
                        }
                        self.control(
                            format!("target-{selector}"),
                            row()
                                .min_w_0()
                                .gap_2()
                                .child(div().truncate().child(label))
                                .child(quiet(publisher).flex_shrink_0()),
                            current,
                            enabled,
                            cx,
                            move |this, window, cx| this.select(selector.clone(), window, cx),
                        )
                        .flex_shrink_0()
                        .w_full()
                        .py_1()
                    })),
            );
        }
        body.child(self.back("targets-back", "Esc Back", cx))
            .child(quiet("↑ ↓ Browse accounts · Enter Select"))
    }

    pub(super) fn schedule_picker(&mut self, cx: &Context<Self>) -> Div {
        let day = self
            .schedule_day(cx)
            .map(|day| day.format("%a %d %b %Y").to_string())
            .unwrap_or_else(|| "Select a date".into());
        let zone = chrono::Local::now().format("UTC%:z").to_string();
        let clear = self.draft.schedule.is_some().then(|| {
            self.control(
                "schedule-clear",
                "Clear time",
                false,
                true,
                cx,
                Self::clear_schedule,
            )
        });
        column()
            .gap_3()
            .child(title("Schedule post"))
            .child(
                row()
                    .items_start()
                    .gap_6()
                    .child(
                        column()
                            .id("schedule-calendar")
                            .track_focus(&self.calendar_focus)
                            .rounded_sm()
                            .focus(|el| el.bg(rgba(FOCUS)))
                            .child(Calendar::new(&self.calendar).small())
                            .child(quiet("Arrows move date · Enter edit time")),
                    )
                    .child(
                        column()
                            .flex_1()
                            .min_w_0()
                            .gap_2()
                            .child(
                                row()
                                    .gap_1()
                                    .child(self.control(
                                        "day-prev",
                                        "−1 day",
                                        false,
                                        true,
                                        cx,
                                        |this, window, cx| this.move_day(-1, window, cx),
                                    ))
                                    .child(self.control(
                                        "day-next",
                                        "+1 day",
                                        false,
                                        true,
                                        cx,
                                        |this, window, cx| this.move_day(1, window, cx),
                                    )),
                            )
                            .child(div().text_sm().child(day))
                            .child(quiet(format!("Time · local zone ({zone} today)")))
                            .child(Input::new(&self.time).tab_index(0))
                            .child(quiet(
                                "24-hour HH:MM · optionally add a UTC offset (e.g. 09:00+02:00).",
                            )),
                    ),
            )
            .child(
                row()
                    .gap_1()
                    .child(self.control(
                        "schedule-apply",
                        "Enter Set time",
                        true,
                        true,
                        cx,
                        Self::apply_schedule,
                    ))
                    .children(clear)
                    .child(self.back("schedule-back", "Esc Cancel", cx)),
            )
            .child(quiet("Setting the time does not send the post."))
    }

    pub(super) fn reset_prompt(&mut self, cx: &Context<Self>) -> Div {
        column()
            .justify_center()
            .items_center()
            .gap_3()
            .child(title("Reset draft?"))
            .child(quiet(
                "Clear local text, attachments and schedule. Original files stay untouched.",
            ))
            .child(
                row()
                    .gap_1()
                    .child(self.control(
                        "reset-confirm",
                        "Enter Reset",
                        true,
                        !self.locked() && !self.conflict,
                        cx,
                        Self::reset,
                    ))
                    .child(self.back("reset-keep", "Esc Keep", cx)),
            )
    }

    pub(super) fn tools(&mut self, cx: &Context<Self>) -> Div {
        let enabled = !self.locked() && !self.conflict;
        let modules = self.modules.clone();
        let has_status = modules.iter().any(|m| m.kind == "status");
        let remote_draft = self.supports_mode(Mode::Draft);
        let status_off = has_status.then(|| {
            self.control(
                "status-off",
                "Status · Off",
                self.status_id.is_none(),
                enabled,
                cx,
                |this, window, cx| this.use_status(None, window, cx),
            )
        });
        column()
            .gap_3()
            .child(title("Tools"))
            .child(
                row()
                    .gap_1()
                    .child(self.control(
                        "schedule-open",
                        "Schedule…",
                        false,
                        enabled,
                        cx,
                        Self::open_schedule,
                    ))
                    .when(remote_draft, |el| {
                        el.child(self.control(
                            "remote-draft",
                            "Save draft to publisher",
                            false,
                            enabled,
                            cx,
                            |this, window, cx| {
                                this.command(Command::Submit(Mode::Draft), window, cx)
                            },
                        ))
                    }),
            )
            .when(remote_draft, |el| {
                el.child(quiet(
                    "Remote draft is explicit. It never publishes or schedules.",
                ))
            })
            .child(
                column()
                    .items_start()
                    .gap_1()
                    .children(status_off)
                    .children(
                        modules
                            .into_iter()
                            .filter(|m| matches!(m.kind.as_str(), "transform" | "status"))
                            .map(|m| {
                                let id = m.id;
                                let status = m.kind == "status";
                                let label = format!(
                                    "{} · {id}",
                                    if status { "Status" } else { "Transform" }
                                );
                                self.control(
                                    format!("tool-{id}"),
                                    label,
                                    status && self.status_id.as_deref() == Some(&id),
                                    enabled,
                                    cx,
                                    move |this, window, cx| {
                                        if status {
                                            this.use_status(Some(id.clone()), window, cx);
                                        } else {
                                            this.command(
                                                Command::Transform(id.clone()),
                                                window,
                                                cx,
                                            );
                                        }
                                    },
                                )
                            }),
                    ),
            )
            .child(self.back("tools-back", "Esc Back", cx))
    }

    pub(super) fn transform_preview(&mut self, cx: &Context<Self>) -> Div {
        let Some(preview) = self.preview.clone() else {
            return column();
        };
        let thumbnails =
            (!preview.media.is_empty()).then(|| self.thumbnails(&preview.media, false, cx));
        let text = if preview.text.is_empty() {
            "(No text)".into()
        } else {
            preview.text
        };
        column()
            .gap_3()
            .child(title("Transform preview"))
            .child(quiet(
                "This is a proposal. Apply replaces the local draft; it does not post.",
            ))
            .child(div().child(text))
            .children(thumbnails)
            .when(preview.media != self.draft.media, |el| {
                el.child(quiet(format!(
                    "Attachments: {} → {}",
                    self.draft.media.len(),
                    preview.media.len()
                )))
            })
            .child(
                row()
                    .gap_1()
                    .child(self.control(
                        "transform-apply",
                        "Apply to local draft",
                        true,
                        !self.locked() && !self.conflict,
                        cx,
                        Self::apply_transform,
                    ))
                    .child(self.back("transform-discard", "Esc Discard", cx)),
            )
    }

    fn back(&mut self, id: &str, caption: &str, cx: &Context<Self>) -> Stateful<Div> {
        self.control(
            id,
            caption.to_owned(),
            false,
            !self.locked(),
            cx,
            |this, window, cx| {
                this.message = None;
                this.screen(Screen::Compose, window, cx);
            },
        )
    }
}
