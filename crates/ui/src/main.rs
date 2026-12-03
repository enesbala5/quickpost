mod clipboard;
mod composer;
mod receipt;
mod schedule;
mod view;

use anyhow::{Context as _, Result};
use gpui::{
    AppContext, Application, Bounds, WindowBackgroundAppearance, WindowBounds, WindowDecorations,
    WindowOptions, px, rgb, rgba, size,
};
use gpui_component::{Root, Theme, ThemeMode};
use quickpost_core::App;

fn main() -> std::process::ExitCode {
    if let Err(error) = launch() {
        eprintln!("quickpost-ui: {error:#}");
        return std::process::ExitCode::FAILURE;
    }
    std::process::ExitCode::SUCCESS
}

fn launch() -> Result<()> {
    let host = App::open()?;
    let draft = host.snapshot().context("opening local draft")?;
    let modules = host.modules();
    let reduced = std::env::var("QUICKPOST_REDUCED_MOTION").is_ok_and(|value| value == "1");
    Application::new()
        .with_assets(gpui_component_assets::Assets)
        .run(move |cx| {
            gpui_component::init(cx);
            Theme::change(ThemeMode::Dark, None, cx);
            let theme = Theme::global_mut(cx);
            theme.font_family = view::UI_FONT.into();
            theme.mono_font_family = view::MONO_FONT.into();
            theme.font_size = px(14.);
            theme.background = rgba(view::SURFACE).into();
            theme.foreground = rgb(view::INK).into();
            theme.muted_foreground = rgb(view::MUTED).into();
            theme.caret = rgb(view::INK).into();
            theme.selection = rgb(0x474942).into();
            theme.border = rgb(view::EDGE).into();
            theme.input = rgb(view::EDGE).into();
            theme.ring = rgb(view::MUTED).into();
            theme.accent = rgb(0x262824).into();
            theme.accent_foreground = rgb(view::INK).into();
            theme.primary = rgb(0x454740).into();
            theme.primary_foreground = rgb(view::INK).into();
            theme.popover = rgb(0x262824).into();
            theme.popover_foreground = rgb(view::INK).into();

            let bounds = Bounds::centered(None, size(px(540.), px(200.)), cx);
            let result = cx.open_window(
                WindowOptions {
                    app_id: Some("quickpost".into()),
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_decorations: Some(WindowDecorations::Client),
                    window_background: WindowBackgroundAppearance::Transparent,
                    titlebar: None,
                    is_resizable: false,
                    is_minimizable: false,
                    ..Default::default()
                },
                move |window, cx| {
                    window.set_window_title("Quickpost");
                    let composer = cx.new(|cx| {
                        composer::Composer::new(host, draft, modules, reduced, window, cx)
                    });
                    cx.new(|cx| Root::new(composer, window, cx))
                },
            );
            match result {
                Ok(_) => cx.activate(true),
                Err(error) => {
                    eprintln!("quickpost-ui: opening composer: {error:#}");
                    cx.quit();
                }
            }
        });
    Ok(())
}
