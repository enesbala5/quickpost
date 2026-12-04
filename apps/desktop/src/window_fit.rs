//! Keep a growing popup on-screen. Wayland clients cannot position themselves.
use std::{cell::Cell, rc::Rc};

use gpui::{App, Pixels, Size, Window, px, size};

#[derive(Clone, Default)]
pub struct WindowFit(Rc<Cell<Option<Size<Pixels>>>>);

impl WindowFit {
    pub fn invalidate(&self) {
        self.0.set(None);
    }

    pub fn request(&self, desired: Size<Pixels>, window: &Window, cx: &mut App) {
        // Ignore repeated measurements, but send a changed target even if the
        // viewport still reports the old size while a resize is in flight.
        let previous = self.0.replace(Some(desired));
        if previous == Some(desired) || (previous.is_none() && window.viewport_size() == desired) {
            return;
        }
        // Native resize can trigger layout; never do it during prepaint.
        let fit = self.clone();
        window.defer(cx, move |window, _| {
            if fit.0.get() == Some(desired) && !resize_hyprland(desired) {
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

fn resize_hyprland(desired: Size<Pixels>) -> bool {
    if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_none() {
        return false;
    }
    // Use the compositor's own geometry (logical placement, scale, and reserved edges).
    // Preserve the bottom-center anchor of our floating window, not its top-left corner.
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
                local y = math.floor(math.max(top, math.min(m.y + mh - r.bottom - height,
                    w.at.y + w.size.y - height)))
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
