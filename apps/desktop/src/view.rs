//! Composer frame, reusable controls, and feedback.
mod channels;
mod compose;
mod shortcuts;

use std::time::Duration;

pub(crate) use channels::{Assets, ChannelMotion};
mod panels;

use gpui::{
    Context, Div, FontWeight, InteractiveElement, IntoElement, ObjectFit, ParentElement, Pixels,
    Render, SharedString, Size, Stateful, StatefulInteractiveElement, Styled, StyledImage, Window,
    div, img, linear_color_stop, linear_gradient, prelude::FluentBuilder, px, rgb, rgba, size,
};

use crate::{
    composer::{Composer, Notice, Screen},
    receipt, window_fit,
};

/// RGBA; match Vicinae's 85% surface opacity and let Hyprland blur behind it.
pub const SURFACE: u32 = 0x111211d9;
pub const INK: u32 = 0xd2d1ca;
pub const MUTED: u32 = 0x96958f;
pub const PLACEHOLDER: u32 = 0x747770;
pub const EDGE: u32 = 0x30312e;
pub const UI_FONT: &str = "Geist";
pub const MONO_FONT: &str = "Geist Mono";
/// RGBA chalk tints for hover/selection and inner rules on the translucent surface.
const ACTIVE: u32 = 0xd2d1ca14;
const FOCUS: u32 = 0xd2d1ca38;
const RULE: u32 = 0xd2d1ca1a;
const CAP: u32 = 0xd2d1ca0f;
const WARNING: u32 = 0xd2b187;
const ERROR: u32 = 0xf2a29d;
const ERROR_TINT: u32 = 0xef44440d;
const SHAKE_DURATION: Duration = Duration::from_millis(280);

pub(super) fn compact_size() -> Size<Pixels> {
    size(px(520.), px(200.))
}

impl Render for Composer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Root already paints the translucent theme background.
        let frame = div().size_full().text_color(rgb(INK));
        let compact = compact_size();
        let display = window_fit::available_size(window, cx);
        let width = compact.width.min((display.width * 0.95).floor());
        if let Some(result) = &self.success {
            self.window_fit
                .request(size(width, compact.height), window, cx);
            if !self.reduced {
                window.request_animation_frame();
            }
            return frame
                .id("receipt")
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

        if self.image_preview.is_some() || (self.keys && self.screen == Screen::Compose) {
            self.window_fit.request(
                size(
                    (display.width * 0.85).floor().min(px(1280.)).max(width),
                    (display.height * 0.8).floor().min(px(900.)),
                ),
                window,
                cx,
            );
            if let Some(path) = self.image_preview.clone() {
                return frame
                    .id("image-preview")
                    .track_focus(&self.pane_focus)
                    .relative()
                    .child(
                        img(path)
                            .absolute()
                            .inset_0()
                            .size_full()
                            .object_fit(ObjectFit::Contain),
                    )
                    .child(
                        div()
                            .absolute()
                            .top_2()
                            .right_2()
                            .rounded(px(5.))
                            .bg(rgb(EDGE))
                            .child(
                                self.control(
                                    "image-close",
                                    row()
                                        .gap_1()
                                        .text_color(rgb(INK))
                                        .child(div().text_base().child("×"))
                                        .child(keycap("Esc")),
                                    false,
                                    true,
                                    cx,
                                    Self::close_image,
                                )
                                .px_2(),
                            ),
                    );
            }
            return frame
                .id("keyboard-shortcuts")
                .track_focus(&self.pane_focus)
                .child(self.shortcuts(cx));
        }

        let composing = self.screen == Screen::Compose;
        let palette = composing && self.slash_open;
        let animate = composing && !self.reduced;
        let mut error = self.error_feedback(window, cx);
        let has_error = error.is_some();
        let (id, content) = match self.screen {
            Screen::Compose => ("compose", self.compose(window, cx, error.take())),
            Screen::Targets => ("targets", self.target_picker(cx)),
            Screen::Schedule => ("schedule", self.schedule_picker(cx)),
            Screen::Reset => ("reset", self.reset_prompt(cx)),
            Screen::Tools => ("tools-panel", self.tools(cx)),
            Screen::Preview => ("transform-preview", self.transform_preview(cx)),
        };
        let max_height = display.height.floor();
        let content = column()
            .w_full()
            .flex_shrink_0()
            .px_4()
            .pt_3()
            .pb_2()
            .gap_2()
            .when(has_error, |el| {
                el.bg(linear_gradient(
                    180.,
                    linear_color_stop(rgba(ERROR_TINT), 0.),
                    linear_color_stop(rgba(ERROR_TINT & 0xffffff00), 0.5),
                ))
            })
            .children(error)
            .child(content)
            .children(self.notice());

        let fit = self.window_fit.clone();
        frame
            .on_children_prepainted(move |bounds, window, cx| {
                // Fit the natural content (including notices), not the current viewport.
                let height = bounds[0]
                    .size
                    .height
                    .ceil()
                    .max(if palette { px(1.) } else { compact.height })
                    .min(max_height);
                fit.content(size(width, height), palette, animate, window, cx);
            })
            .id(id)
            .track_focus(&self.pane_focus)
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(content)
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
            .whitespace_nowrap()
            .when(selected, |el| el.bg(rgba(ACTIVE)))
            .when(!enabled, |el| el.opacity(0.55))
            .when(enabled, |el| {
                el.track_focus(&handle)
                    .cursor_pointer()
                    // Hover and focus only paint the background. A text property
                    // here would replace the label's size and weight.
                    .hover(|el| el.bg(rgba(ACTIVE)))
                    .focus(|el| el.bg(rgba(FOCUS)))
                    .on_click(cx.listener(move |this, _, window, cx| clicked(this, window, cx)))
            })
            .child(
                div()
                    .w_full()
                    .text_size(px(12.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(if selected { INK } else { MUTED }))
                    .child(label),
            )
    }

    fn notice(&self) -> Option<Div> {
        let text = self
            .busy
            .map(str::to_owned)
            .or_else(|| match &self.message {
                Some(Notice::Info(text)) => Some(text.clone()),
                _ => None,
            })?;
        Some(quiet(text).border_t_1().border_color(rgba(RULE)).pt_2())
    }

    fn destination_error(&self) -> Option<String> {
        if self.screen != Screen::Compose {
            return None;
        }
        self.status_error.clone().or_else(|| {
            self.target().is_none().then(|| {
                format!(
                    "No publisher for {} · choose a configured destination",
                    self.draft.target.platform_id
                )
            })
        })
    }

    fn error_feedback(&mut self, window: &mut Window, cx: &Context<Self>) -> Option<Div> {
        let (message, elapsed) = match &self.message {
            Some(Notice::Error { text, start }) => (text.clone(), Some(start.elapsed())),
            _ => (
                self.module_error
                    .clone()
                    .or_else(|| self.destination_error())?,
                None,
            ),
        };
        let can_copy =
            elapsed.is_some() && self.busy.is_none() && !self.conflict && !self.save_failed;
        let offset = elapsed
            .filter(|elapsed| !self.reduced && *elapsed < SHAKE_DURATION)
            .map_or(0., |elapsed| {
                window.request_animation_frame();
                let progress = elapsed.as_secs_f32() / SHAKE_DURATION.as_secs_f32();
                3. * (1. - progress) * (progress * 2. * std::f32::consts::TAU).sin()
            });
        Some(
            column()
                .flex_shrink_0()
                .gap_1()
                .text_color(rgb(ERROR))
                .child(
                    row()
                        .gap_2()
                        .child(
                            div()
                                .relative()
                                .left(px(offset))
                                .flex_1()
                                .min_w_0()
                                .text_sm()
                                .line_clamp(3)
                                .child(message),
                        )
                        .when(can_copy, |el| {
                            el.child(
                                self.control(
                                    "copy-error",
                                    div().text_color(rgb(ERROR)).child("Copy"),
                                    false,
                                    true,
                                    cx,
                                    Self::copy_error,
                                )
                                .flex_shrink_0(),
                            )
                        }),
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
fn keycap(keys: impl Into<String>) -> Div {
    div()
        .flex_shrink_0()
        .px(px(4.))
        .h(px(16.))
        .flex()
        .items_center()
        .rounded(px(3.))
        .bg(rgba(CAP))
        .font_family(MONO_FONT)
        .text_size(px(10.5))
        .font_weight(FontWeight::NORMAL)
        .text_color(rgb(MUTED))
        .whitespace_nowrap()
        .child(keys.into())
}
