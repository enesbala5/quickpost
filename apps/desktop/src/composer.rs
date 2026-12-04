mod actions;
mod editor;
mod palette;
mod persistence;
mod scheduling;
mod slash;

use std::{
    collections::HashMap,
    path::PathBuf,
    time::{Duration, Instant},
};

use anyhow::Result;
use gpui::{AppContext, Context, Entity, FocusHandle, Subscription, Task, Window};
use gpui_component::{
    calendar::{CalendarEvent, CalendarState},
    input::InputState,
};
use quickpost_core::{App as Host, Destination, Draft, FooterItem, Manifest};

#[derive(Clone)]
pub struct TargetChoice {
    pub publisher: String,
    pub destination: Destination,
}

impl TargetChoice {
    pub fn selector(&self) -> String {
        let dest = &self.destination;
        format!(
            "{}:{}:{}",
            self.publisher, dest.platform_id, dest.account_id
        )
    }

    pub fn matches(&self, draft: &Draft) -> bool {
        self.publisher == draft.publisher
            && self.destination.platform_id == draft.target.platform_id
            && self.destination.account_id == draft.target.account_id
    }

    pub fn icon_label(&self) -> String {
        let icon = self.destination.icon.trim();
        // Icon metadata is rendered as text, never fetched as a URI.
        if icon.is_empty() || icon.contains(['/', '\\', ':']) || icon.chars().count() > 4 {
            "◈".to_owned()
        } else {
            icon.to_owned()
        }
    }
}

#[derive(Default, PartialEq, Eq)]
pub enum Screen {
    #[default]
    Compose,
    Targets,
    Schedule,
    Reset,
    Tools,
    Preview,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Mode {
    Draft,
    #[default]
    Post,
}

impl Mode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Draft => "Draft",
            Self::Post => "Post",
        }
    }

    pub fn cycle(self) -> Self {
        match self {
            Self::Draft => Self::Post,
            Self::Post => Self::Draft,
        }
    }

    pub fn submit(self) -> Submit {
        match self {
            Self::Draft => Submit::Draft,
            Self::Post => Submit::Post,
        }
    }
}

pub struct Success {
    pub label: String,
    pub scheduled: bool,
    pub start: Instant,
}

#[derive(Clone, Copy)]
pub enum Submit {
    Post,
    Draft,
}

pub enum Command {
    Submit(Submit),
    Transform(String),
    Reset,
    Hide,
}

pub enum Notice {
    Info(String),
    Error { text: String, start: Instant },
}

pub struct Composer {
    host: Host,
    pub draft: Draft,
    pub editor: Entity<InputState>,
    pub slash_input: Entity<InputState>,
    pub slash_open: bool,
    pub slash_selected: usize,
    pub time: Entity<InputState>,
    pub calendar: Entity<CalendarState>,
    pub screen: Screen,
    pub mode: Mode,
    pub keys: bool,
    pub modules: Vec<Manifest>,
    pub message: Option<Notice>,
    pub busy: Option<&'static str>,
    pub conflict: bool,
    pub preview: Option<Draft>,
    pub image_preview: Option<PathBuf>,
    pub window_fit: crate::window_fit::WindowFit,
    pub success: Option<Success>,
    pub reduced: bool,
    pub status_id: Option<String>,
    pub status_items: Vec<FooterItem>,
    pub status_error: Option<String>,
    pub controls: HashMap<String, FocusHandle>,
    pub channel_motion: Option<crate::view::ChannelMotion>,
    pub pane_focus: FocusHandle,
    pub save_failed: bool,
    dirty: bool,
    saving: bool,
    polling: bool,
    generation: u64,
    next: Option<Command>,
    save_timer: Option<Task<()>>,
    error_timer: Option<Task<()>>,
    status_task: Option<Task<()>>,
    editor_change: Subscription,
    _subscriptions: Vec<Subscription>,
}

impl Composer {
    pub fn new(
        host: Host,
        draft: Draft,
        modules: Result<Vec<Manifest>>,
        reduced: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (editor, editor_change) = Self::new_editor(&draft.text, window, cx);
        let (slash_input, slash_change) = Self::new_slash_input(window, cx);
        let time = cx.new(|cx| InputState::new(window, cx).placeholder("HH:MM"));
        let calendar = cx.new(|cx| CalendarState::new(window, cx));
        let calendar_change =
            cx.subscribe_in(&calendar, window, |_, _, _: &CalendarEvent, _, cx| {
                cx.notify()
            });
        let pane_focus = cx.focus_handle();
        let weak = cx.weak_entity();
        let key_intercept = cx.intercept_keystrokes(move |event, window, cx| {
            let _ = weak.update(cx, |this, cx| this.key(&event.keystroke, window, cx));
        });
        let active = cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                // A cold launch can measure before Hyprland maps the window.
                this.window_fit.invalidate();
                this.poll(window, cx);
                cx.notify();
            } else {
                this.command(Command::Hide, window, cx);
            }
        });
        let weak = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            weak.update(cx, |this, cx| this.command(Command::Hide, window, cx))
                .is_err()
        });
        cx.spawn_in(window, async move |weak, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(650))
                    .await;
                if cx
                    .update(|window, cx| {
                        weak.update(cx, |this, cx| {
                            if window.is_window_active() {
                                this.poll(window, cx);
                            }
                        })
                    })
                    .ok()
                    .and_then(Result::ok)
                    .is_none()
                {
                    break;
                }
            }
        })
        .detach();
        cx.defer_in(window, |this, window, cx| this.focus_editor(window, cx));

        let (modules, message) = match modules {
            Ok(modules) => (modules, None),
            Err(error) => (
                Vec::new(),
                Some(Notice::Info(format!("Loading modules: {error:#}"))),
            ),
        };
        Self {
            host,
            draft,
            editor,
            slash_input,
            slash_open: false,
            slash_selected: 0,
            time,
            calendar,
            screen: Screen::Compose,
            mode: Mode::Post,
            keys: false,
            modules,
            message,
            busy: None,
            conflict: false,
            preview: None,
            image_preview: None,
            window_fit: Default::default(),
            success: None,
            reduced,
            status_id: None,
            status_items: Vec::new(),
            status_error: None,
            controls: HashMap::new(),
            channel_motion: None,
            pane_focus,
            save_failed: false,
            dirty: false,
            saving: false,
            polling: false,
            generation: 0,
            next: None,
            save_timer: None,
            error_timer: None,
            status_task: None,
            editor_change,
            _subscriptions: vec![calendar_change, slash_change, key_intercept, active],
        }
    }

    pub fn targets(&self) -> Vec<TargetChoice> {
        self.modules
            .iter()
            .filter(|m| m.kind == "publisher")
            .flat_map(|m| {
                m.targets.iter().cloned().map(|destination| TargetChoice {
                    publisher: m.id.clone(),
                    destination,
                })
            })
            .collect()
    }

    pub fn target(&self) -> Option<TargetChoice> {
        self.targets()
            .into_iter()
            .find(|target| target.matches(&self.draft))
    }

    pub fn focus_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.slash_open {
            self.slash_input
                .update(cx, |input, cx| input.focus(window, cx));
        } else if self.keys {
            self.pane_focus.focus(window);
        } else {
            self.editor.update(cx, |input, cx| input.focus(window, cx));
        }
    }

    pub fn screen(&mut self, screen: Screen, window: &mut Window, cx: &mut Context<Self>) {
        self.slash_open = false;
        self.screen = screen;
        self.image_preview = None;
        if self.screen != Screen::Preview {
            self.preview = None;
        }
        if self.screen == Screen::Compose {
            self.focus_editor(window, cx);
        } else {
            self.pane_focus.focus(window);
        }
        cx.notify();
    }

    pub fn locked(&self) -> bool {
        self.busy.is_some() || self.next.is_some() || self.success.is_some()
    }

    pub fn cycle_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.locked() || self.conflict || self.screen != Screen::Compose {
            return;
        }
        self.mode = self.mode.cycle();
        self.focus_editor(window, cx);
        cx.notify();
    }
}
