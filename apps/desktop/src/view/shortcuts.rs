//! Shortcut reference and modal binding recorder.
use super::{ACTIVE, INK, MUTED, column, keycap, row};
use crate::composer::{
    Composer, Screen,
    shortcuts::{Bindings, SPECS, Shortcut},
};
use gpui::{
    Context, Div, InteractiveElement, ParentElement, StatefulInteractiveElement, Styled, div, px,
    rgb, rgba,
};

impl Composer {
    pub(super) fn shortcuts(&mut self, cx: &Context<Self>) -> Div {
        let editing = self.shortcut_edit.is_some();
        let (bindings, recording) = self
            .shortcut_edit
            .as_ref()
            .map_or((&self.bindings, None), |e| (&e.pending, e.recording));
        let bindings = bindings.clone();
        let mut list = column()
            .id("shortcut-list")
            .track_scroll(&self.shortcut_scroll)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .gap_1();
        for spec in SPECS {
            let action = spec.action;
            let caption = if recording == Some(action) {
                "Press keys…".to_owned()
            } else {
                bindings.label(action)
            };
            let label = row()
                .w_full()
                .text_size(px(17.))
                .justify_between()
                .child(spec.label)
                .child(keycap(caption).text_size(px(15.)).h(px(24.)).px_2());
            let interactive = editing
                || matches!(action, Shortcut::Tools | Shortcut::Attach)
                    && !self.locked()
                    && !self.conflict;
            if interactive {
                list = list.child(
                    self.control(
                        format!("shortcut-{action:?}"),
                        label,
                        recording == Some(action),
                        true,
                        cx,
                        move |this, window, cx| {
                            if let Some(edit) = &mut this.shortcut_edit {
                                edit.recording = Some(action);
                                edit.message.clear();
                                this.pane_focus.focus(window);
                                cx.notify();
                            } else {
                                this.toggle_shortcuts(window, cx);
                                if action == Shortcut::Tools {
                                    this.screen(Screen::Tools, window, cx);
                                } else {
                                    this.attach(window, cx);
                                }
                            }
                        },
                    )
                    .px_2()
                    .py_1()
                    .flex_shrink_0(),
                );
            } else {
                list = list.child(label.px_2().py_1().flex_shrink_0());
            }
        }
        let mut actions = row().gap_2().flex_shrink_0();
        if editing {
            actions = actions
                .child(
                    self.control(
                        "shortcut-save",
                        div().text_size(px(16.)).child("Save"),
                        true,
                        recording.is_none(),
                        cx,
                        |this, window, cx| this.finish_shortcuts(true, window, cx),
                    ),
                )
                .child(
                    self.control(
                        "shortcut-cancel",
                        div().text_size(px(16.)).child("Cancel"),
                        false,
                        true,
                        cx,
                        |this, window, cx| this.finish_shortcuts(false, window, cx),
                    ),
                )
                .child(
                    self.control(
                        "shortcut-defaults",
                        div().text_size(px(16.)).child("Restore defaults"),
                        false,
                        true,
                        cx,
                        |this, _, cx| {
                            if let Some(edit) = &mut this.shortcut_edit {
                                edit.pending = Bindings::default();
                                edit.recording = None;
                                edit.message = "Defaults restored. Save to keep them.".into();
                            }
                            cx.notify();
                        },
                    ),
                );
        } else {
            actions = actions
                .child(
                    self.control(
                        "shortcuts-edit",
                        div().text_size(px(16.)).child("Edit shortcuts"),
                        true,
                        true,
                        cx,
                        Self::edit_shortcuts,
                    ),
                )
                .child(
                    self.control(
                        "shortcuts-close",
                        div().text_size(px(16.)).child("Close"),
                        false,
                        true,
                        cx,
                        Self::toggle_shortcuts,
                    ),
                );
        }
        let hint = match &self.shortcut_edit {
            Some(e) if !e.message.is_empty() => e.message.as_str(),
            Some(e) if e.recording.is_some() => "Press a new shortcut, or Esc to stop recording.",
            Some(_) => "Select an action to record its shortcut. Save to keep changes.",
            None => "Type / for commands",
        }
        .to_owned();
        column()
            .size_full()
            .p_4()
            .pt_6()
            .gap_2()
            .child(
                div()
                    .text_size(px(22.))
                    .text_color(rgb(INK))
                    .child(if editing {
                        "Edit shortcuts"
                    } else {
                        "Keyboard shortcuts"
                    }),
            )
            .child(actions)
            .child(div().text_size(px(15.)).text_color(rgb(MUTED)).child(hint))
            .child(list.bg(rgba(ACTIVE)).p_2())
    }
}
