//! Keep a growing popup on-screen. Wayland clients cannot position themselves.
use std::{cell::Cell, rc::Rc, time::Duration};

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
        window.defer(cx, move |window, cx| {
            if fit.0.get() != Some(desired) {
                return;
            }
            let Some(effective) = resize_hyprland(desired) else {
                window.resize(desired);
                return;
            };
            // A successful dispatch describes the floating frame, not an acknowledgement
            // from the Wayland client. If configure didn't reach the viewport, finish
            // the resize natively instead of caching a compact viewport as expanded.
            window
                .spawn(cx, async move |cx| {
                    cx.background_executor()
                        .timer(Duration::from_millis(160))
                        .await;
                    let _ = cx.update(|window, _| {
                        if fit.0.get() == Some(desired) && window.viewport_size() != effective {
                            window.resize(effective);
                        }
                    });
                })
                .detach();
        });
    }
}

pub fn available_size(window: &Window, cx: &App) -> Size<Pixels> {
    let Some(display) = window.display(cx).or_else(|| cx.primary_display()) else {
        return size(px(1024.), px(768.));
    };
    let bounds = display.bounds();
    #[cfg(target_os = "linux")]
    if std::env::var_os("WAYLAND_DISPLAY").is_none()
        && std::env::var_os("DISPLAY").is_some()
        && std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_none()
    {
        // Native X11 resize keeps the top left fixed. Under Hyprland we also
        // reposition the frame: space above a bottom-anchored popup is available.
        let origin = window.bounds().origin;
        return size(
            (bounds.right() - origin.x.max(bounds.origin.x)).max(px(1.)),
            (bounds.bottom() - origin.y.max(bounds.origin.y)).max(px(1.)),
        );
    }
    bounds.size
}

fn resize_hyprland(desired: Size<Pixels>) -> Option<Size<Pixels>> {
    std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE")?;
    // Use the compositor's own geometry and keep the bottom edge anchored.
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
                local anchor_y = w.at.y + w.size.y - height
                local y = math.floor(math.max(top, math.min(m.y + mh - r.bottom - height, anchor_y)))
                if w.size.x ~= width or w.size.y ~= height then
                    local resized = hl.dispatch(hl.dsp.window.resize({{window = w, x = width, y = height}}))
                    if not resized.ok then return false end
                    hl.dispatch(hl.dsp.window.move({{window = w, x = x, y = y}}))
                end
                return string.format("%d %d", width, height)
            end
        end
        return false
        "#,
        pid = std::process::id(),
        width = u32::from(desired.width),
        height = u32::from(desired.height),
    );
    let output = std::process::Command::new("hyprctl")
        .args(["repl", &code])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let (width, height) = std::str::from_utf8(&output.stdout)
        .ok()?
        .trim()
        .split_once(' ')?;
    Some(size(
        px(width.parse::<u32>().ok()? as f32),
        px(height.parse::<u32>().ok()? as f32),
    ))
}
