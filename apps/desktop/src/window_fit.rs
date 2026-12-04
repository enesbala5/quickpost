//! Keep a growing popup on-screen. Wayland clients cannot position themselves.
use std::{cell::Cell, rc::Rc, time::Instant};

use gpui::{App, Pixels, Size, Window, px, size};

#[derive(Clone, Copy)]
struct HeightMotion {
    from: Pixels,
    to: Pixels,
    started: Instant,
}

#[derive(Default)]
struct FitState {
    requested: Cell<Option<Size<Pixels>>>,
    palette: Cell<bool>,
    motion: Cell<Option<HeightMotion>>,
}

#[derive(Clone, Default)]
pub struct WindowFit(Rc<FitState>);

impl WindowFit {
    pub fn invalidate(&self) {
        self.0.requested.set(None);
        self.0.motion.set(None);
    }

    pub fn request(&self, desired: Size<Pixels>, window: &Window, cx: &mut App) {
        self.0.palette.set(false);
        self.0.motion.set(None);
        self.resize(desired, false, window, cx);
    }

    pub fn content(
        &self,
        desired: Size<Pixels>,
        palette: bool,
        animate: bool,
        window: &Window,
        cx: &mut App,
    ) {
        let was_palette = self.0.palette.replace(palette);
        let active = self.0.motion.get();
        let keep_top = palette || was_palette || active.is_some();
        if !animate || !keep_top {
            self.0.motion.set(None);
            self.resize(desired, keep_top, window, cx);
            return;
        }

        let motion = active
            .filter(|motion| motion.to == desired.height)
            .unwrap_or_else(|| HeightMotion {
                from: self
                    .0
                    .requested
                    .get()
                    .unwrap_or_else(|| window.viewport_size())
                    .height,
                to: desired.height,
                started: Instant::now(),
            });
        let progress = (motion.started.elapsed().as_secs_f32() / 0.15).min(1.);
        if motion.from == motion.to || progress == 1. {
            self.0.motion.set(None);
            self.resize(desired, keep_top, window, cx);
        } else {
            self.0.motion.set(Some(motion));
            let eased = 1. - (1. - progress).powi(3);
            let height = (motion.from + (motion.to - motion.from) * eased).round();
            self.resize(size(desired.width, height), keep_top, window, cx);
            window.request_animation_frame();
        }
    }

    fn resize(&self, desired: Size<Pixels>, keep_top: bool, window: &Window, cx: &mut App) {
        // Ignore repeated measurements, but send a changed target even if the
        // viewport still reports the old size while a resize is in flight.
        let previous = self.0.requested.replace(Some(desired));
        if previous == Some(desired) || (previous.is_none() && window.viewport_size() == desired) {
            return;
        }
        // Native resize can trigger layout; never do it during prepaint.
        let fit = self.clone();
        window.defer(cx, move |window, _| {
            if fit.0.requested.get() == Some(desired) && !resize_hyprland(desired, keep_top) {
                window.resize(desired);
            }
        });
    }
}

pub fn available_size(window: &Window, cx: &App) -> Size<Pixels> {
    let Some(display) = window.display(cx).or_else(|| cx.primary_display()) else {
        return size(px(1024.), px(768.));
    };
    let bounds = display.bounds();
    #[cfg(target_os = "linux")]
    if std::env::var_os("WAYLAND_DISPLAY").is_none() && std::env::var_os("DISPLAY").is_some() {
        // X11's native resize keeps the top left fixed, including without a WM.
        let origin = window.bounds().origin;
        return size(
            (bounds.right() - origin.x.max(bounds.origin.x)).max(px(1.)),
            (bounds.bottom() - origin.y.max(bounds.origin.y)).max(px(1.)),
        );
    }
    bounds.size
}

fn resize_hyprland(desired: Size<Pixels>, keep_top: bool) -> bool {
    if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_none() {
        return false;
    }
    // Use the compositor's own geometry (logical placement, scale, and reserved edges).
    // Keep draft text in place while the palette grows beneath it; other views keep the bottom anchor.
    let code = format!(
        r#"
        for _, w in ipairs(hl.get_windows({{class = "quickpost"}})) do
            if w.pid == {pid} and w.mapped and w.floating and w.monitor then
                local m = w.monitor
                local r = m.reserved
                local mw, mh = m.width / m.scale, m.height / m.scale
                if m.transform % 2 == 1 then mw, mh = mh, mw end
                local width = math.min({width}, math.floor(mw - r.left - r.right))
                local height = math.min({height}, math.floor(mh - r.top - r.bottom))
                local left, top = m.x + r.left, m.y + r.top
                local x = math.floor(math.max(left, math.min(m.x + mw - r.right - width,
                    w.at.x + (w.size.x - width) / 2)))
                local anchor_y = {keep_top} and w.at.y or w.at.y + w.size.y - height
                local y = math.floor(math.max(top, math.min(m.y + mh - r.bottom - height, anchor_y)))
                if w.size.x == width and w.size.y == height then return true end
                local resized = hl.dispatch(hl.dsp.window.resize({{window = w, x = width, y = height}}))
                if not resized.ok then return false end
                hl.dispatch(hl.dsp.window.move({{window = w, x = x, y = y}}))
                return true
            end
        end
        return false
        "#,
        pid = std::process::id(),
        width = u32::from(desired.width),
        height = u32::from(desired.height),
    );
    std::process::Command::new("hyprctl")
        .args(["repl", &code])
        .output()
        .is_ok_and(|output| output.status.success() && output.stdout.trim_ascii() == b"true")
}
