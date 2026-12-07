//! Platform tabs with a sliding selection pill.
use std::{borrow::Cow, time::Instant};

use gpui::{
    AssetSource, Context, Div, ParentElement, SharedString, StatefulInteractiveElement, Styled,
    Window, div, prelude::FluentBuilder, px, rgb, rgba, svg,
};
use gpui_component::tooltip::Tooltip;

use super::{CAP, INK, MUTED, RULE, row};
use crate::composer::{Composer, TargetChoice, shortcuts::Shortcut};

const WIDTH: f32 = 32.;
const HEIGHT: f32 = 24.;
const ICON_SIZE: f32 = 12.;
const X: &str = "quickpost/x.svg";
const KARAKEEP: &str = "quickpost/karakeep.svg";

pub(crate) struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        let bytes: &[u8] = match path {
            X => include_bytes!("../../assets/x.svg"),
            KARAKEEP => include_bytes!("../../assets/karakeep.svg"),
            _ => return gpui_component_assets::Assets.load(path),
        };
        Ok(Some(Cow::Borrowed(bytes)))
    }

    fn list(&self, path: &str) -> gpui::Result<Vec<SharedString>> {
        let mut paths = gpui_component_assets::Assets.list(path)?;
        paths.extend(
            [X, KARAKEEP]
                .into_iter()
                .filter(|name| name.starts_with(path))
                .map(Into::into),
        );
        Ok(paths)
    }
}

pub(crate) struct ChannelMotion {
    from: f32,
    to: f32,
    start: Instant,
}

impl ChannelMotion {
    fn sample(&self, now: Instant) -> (f32, bool) {
        let progress = (now.duration_since(self.start).as_secs_f32() / 0.16).min(1.);
        let eased = 1. - (1. - progress).powi(3);
        (
            self.from + (self.to - self.from) * eased,
            self.from != self.to && progress < 1.,
        )
    }
}

impl Composer {
    pub(super) fn channels(
        &mut self,
        targets: &[TargetChoice],
        window: &mut Window,
        cx: &Context<Self>,
    ) -> Option<Div> {
        let tabs = self.platform_choices(targets);
        let active = tabs.iter().position(|target| target.matches(&self.draft));
        let offset = active.map(|index| {
            let now = Instant::now();
            let to = index as f32 * WIDTH;
            let motion = self.channel_motion.get_or_insert(ChannelMotion {
                from: to,
                to,
                start: now,
            });
            if self.reduced {
                return to;
            }
            if motion.to != to {
                *motion = ChannelMotion {
                    from: motion.sample(now).0,
                    to,
                    start: now,
                };
            }
            let (offset, moving) = motion.sample(now);
            if moving {
                window.request_animation_frame();
            }
            offset
        });
        if active.is_none() {
            self.channel_motion = None;
        }
        if targets.is_empty() {
            return None;
        }
        let enabled = self.slash.is_none() && !self.locked() && !self.conflict;
        Some(
            row()
                .relative()
                .flex_shrink_0()
                .p(px(2.))
                .bg(rgba(CAP))
                .rounded_full()
                .children(offset.map(|offset| {
                    div()
                        .absolute()
                        .top(px(2.))
                        .left(px(offset + 2.))
                        .w(px(WIDTH))
                        .h(px(HEIGHT))
                        .rounded_full()
                        .bg(rgba(RULE))
                }))
                .children(tabs.into_iter().enumerate().map(|(index, choice)| {
                    let selected = Some(index) == active;
                    let selector = choice.selector();
                    let tooltip = SharedString::from(format!(
                        "{} · {} / {}{}",
                        choice.destination.label,
                        choice.provider_label(),
                        choice
                            .account_label()
                            .unwrap_or(&choice.destination.account_id),
                        if index < 9 {
                            format!(" · {}", self.bindings.label(Shortcut::Tab(index)))
                        } else {
                            String::new()
                        }
                    ));
                    let asset = match choice.destination.platform_id.as_str() {
                        "x" => Some(X),
                        "karakeep" => Some(KARAKEEP),
                        _ => None,
                    };
                    let icon = div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(ICON_SIZE))
                        .text_color(rgb(if selected { INK } else { MUTED }))
                        .when_some(asset, |el, path| {
                            el.child(
                                svg()
                                    .path(path)
                                    .size(px(ICON_SIZE))
                                    .text_color(rgb(if selected { INK } else { MUTED })),
                            )
                        })
                        .when(asset.is_none(), |el| el.child(choice.icon_label()));
                    self.control(
                        format!("channel-{}", choice.destination.platform_id),
                        icon,
                        false,
                        enabled,
                        cx,
                        move |this, window, cx| {
                            if !selected {
                                this.select(selector.clone(), window, cx);
                            }
                        },
                    )
                    .flex_shrink_0()
                    .justify_center()
                    .w(px(WIDTH))
                    .h(px(HEIGHT))
                    .p_0()
                    .rounded_full()
                    .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
                })),
        )
    }
}
