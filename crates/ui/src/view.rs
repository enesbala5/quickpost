//! Composer frame, reusable controls, and feedback.
mod compose;
mod panels;

use gpui::{
    Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, Render, SharedString,
    Stateful, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px, rgb,
    rgba, transparent_black,
};

use crate::{
    composer::{Composer, Screen},
    receipt,
};

/// RGBA; Hyprland blurs whatever shows through (~45% opaque).
pub const SURFACE: u32 = 0x11121173;
pub const INK: u32 = 0xd2d1ca;
pub const MUTED: u32 = 0x96958f;
pub const EDGE: u32 = 0x30312e;
pub const UI_FONT: &str = "Geist";
pub const MONO_FONT: &str = "Geist Mono";
/// RGBA chalk tints for hover/selection and inner rules on the translucent surface.
const ACTIVE: u32 = 0xd2d1ca14;
const RULE: u32 = 0xd2d1ca1a;
const CAP: u32 = 0xd2d1ca0f;
const WARNING: u32 = 0xd2b187;

impl Render for Composer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Root already paints the translucent theme background.
        let frame = div()
            .size_full()
            .text_color(rgb(INK))
            .border_1()
            .border_color(rgb(EDGE))
            .id("composer-frame");
        if let Some(result) = &self.success {
            if !self.reduced {
                window.request_animation_frame();
            }
            return frame
                .flex()
                .items_center()
                .justify_center()
                .child(receipt::receipt(
                    result.label.clone(),
                    result.scheduled,
                    result.start.elapsed(),
                    self.reduced,
                ));
        }

        let content = match self.screen {
            Screen::Compose => self.compose(cx),
            Screen::Targets => self.target_picker(cx),
            Screen::Schedule => self.schedule_picker(cx),
            Screen::Reset => self.reset_prompt(cx),
            Screen::Tools => self.tools(cx),
            Screen::Preview => self.transform_preview(cx),
        };

        frame
            .track_focus(&self.pane_focus)
            .flex()
            .flex_col()
            .px_4()
            .pt_3()
            .pb_2()
            .gap_2()
            .overflow_hidden()
            .child(content)
            .when_some(self.banner(cx), |frame, banner| frame.child(banner))
    }
}

impl Composer {
    fn control(
        &mut self,
        id: impl Into<String>,
        label: impl IntoElement,
        selected: bool,
        enabled: bool,
        cx: &Context<Self>,
        clicked: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let id = id.into();
        // GPUI uses the explicit handle's tab settings when focus is tracked.
        let handle = self
            .controls
            .entry(id.clone())
            .or_insert_with(|| cx.focus_handle().tab_index(0).tab_stop(true))
            .clone();
        div()
            .id(SharedString::from(id))
            .flex()
            .items_center()
            .gap_1p5()
            .px_1p5()
            .py_0p5()
            .rounded(px(5.))
            .border_1()
            .border_color(if selected {
                rgb(EDGE).into()
            } else {
                transparent_black()
            })
            .text_size(px(13.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(rgb(if selected { INK } else { MUTED }))
            .whitespace_nowrap()
            .when(selected, |el| el.bg(rgba(ACTIVE)))
            .when(!enabled, |el| el.opacity(0.55))
            .when(enabled, |el| {
                el.track_focus(&handle)
                    .cursor_pointer()
                    .hover(|el| el.bg(rgba(ACTIVE)).text_color(rgb(INK)))
                    .focus(|el| el.border_color(rgb(MUTED)).text_color(rgb(INK)))
                    .on_click(cx.listener(move |this, _, window, cx| clicked(this, window, cx)))
            })
            .child(label)
    }

    fn banner(&mut self, cx: &Context<Self>) -> Option<Div> {
        let message = self
            .busy
            .map(str::to_owned)
            .or_else(|| self.message.clone())?;
        Some(
            column()
                .gap_1()
                .border_t_1()
                .border_color(rgba(RULE))
                .pt_2()
                .child(
                    div()
                        .text_sm()
                        .line_clamp(3)
                        .text_color(rgb(if self.conflict || self.save_failed {
                            WARNING
                        } else {
                            MUTED
                        }))
                        .child(message),
                )
                .when(self.conflict, |el| {
                    el.child(
                        row()
                            .gap_1()
                            .child(self.control(
                                "copy-local",
                                "Copy local text",
                                false,
                                !self.locked(),
                                cx,
                                Self::copy_local,
                            ))
                            .child(self.control(
                                "reload",
                                "Discard local changes and reload",
                                false,
                                !self.locked(),
                                cx,
                                Self::reload,
                            )),
                    )
                })
                .when(self.save_failed && !self.conflict, |el| {
                    el.child(self.control(
                        "retry-save",
                        "Retry local save",
                        false,
                        !self.locked(),
                        cx,
                        Self::persist,
                    ))
                }),
        )
    }
}

fn row() -> Div {
    div().flex().items_center()
}

fn column() -> Div {
    div().flex().flex_col()
}

fn title(text: &'static str) -> Div {
    div()
        .text_size(px(15.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(INK))
        .child(text)
}

fn quiet(text: impl Into<String>) -> Div {
    div()
        .text_size(px(12.))
        .line_height(px(17.))
        .text_color(rgb(MUTED))
        .child(text.into())
}

/// Raycast-style shortcut cap: tiny mono glyphs on a faint chalk tile.
fn keycap(keys: &'static str) -> Div {
    div()
        .flex_shrink_0()
        .px(px(4.))
        .h(px(16.))
        .flex()
        .items_center()
        .rounded(px(3.))
        .border_1()
        .border_color(rgba(RULE))
        .bg(rgba(CAP))
        .font_family(MONO_FONT)
        .text_size(px(10.5))
        .font_weight(FontWeight::NORMAL)
        .text_color(rgb(MUTED))
        .whitespace_nowrap()
        .child(keys)
}
