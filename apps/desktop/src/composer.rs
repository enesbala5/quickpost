mod actions;
mod editor;
mod palette;
mod persistence;
mod scheduling;
pub mod shortcuts;
mod slash;

use std::{
    collections::HashMap,
    path::PathBuf,
    time::{Duration, Instant},
};

use anyhow::Result;
use gpui::{AppContext, Context, Entity, FocusHandle, ScrollHandle, Subscription, Task, Window};
use gpui_component::{
    calendar::{CalendarEvent, CalendarState},
    input::InputState,
};
use quickpost_core::{App as Host, Destination, Draft, FooterItem, Manifest};

#[derive(Clone)]
pub struct TargetChoice {
    pub publisher: String,
    pub name: Option<String>,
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

    pub fn provider_label(&self) -> String {
        if let Some(name) = &self.name {
            return name.clone();
        }
        let mut chars = self.publisher.chars();
        chars
            .next()
            .into_iter()
            .flat_map(char::to_uppercase)
            .chain(chars)
            .collect()
    }

    pub fn account_label(&self) -> Option<&str> {
        self.destination
            .account_label
            .as_deref()
            .map(str::trim)
            .filter(|label| !label.is_empty())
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

pub use quickpost_core::Action as Mode;

pub struct Success {
    pub label: String,
    pub scheduled: bool,
    pub start: Instant,
}

pub enum Command {
    Submit(Mode),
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
    preferred_mode: String,
    pub keys: bool,
    pub bindings: shortcuts::Bindings,
    pub shortcut_edit: Option<shortcuts::ShortcutEdit>,
    pub modules: Vec<Manifest>,
    pub module_error: Option<String>,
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
    pub shortcut_scroll: ScrollHandle,
    pub target_scroll: ScrollHandle,
    pub account_platform: Option<String>,
    platform_accounts: HashMap<String, String>,
    pub calendar_focus: FocusHandle,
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

        let (modules, module_error) = match modules {
            Ok(modules) => (modules, None),
            Err(error) => (Vec::new(), Some(format!("Loading modules: {error:#}"))),
        };
        let (bindings, shortcut_error) = match shortcuts::Bindings::load(host.config_dir()) {
            Ok(map) => (map, None),
            Err(e) => (
                Default::default(),
                Some(Notice::Info(format!(
                    "Could not load shortcuts: {e}. Using defaults."
                ))),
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
            preferred_mode: String::new(),
            keys: false,
            modules,
            module_error,
            bindings,
            shortcut_edit: None,
            message: shortcut_error,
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
            shortcut_scroll: ScrollHandle::new(),
            target_scroll: ScrollHandle::new(),
            account_platform: None,
            platform_accounts: HashMap::new(),
            calendar_focus: cx.focus_handle().tab_index(0).tab_stop(true),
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
                    name: m.name.clone(),
                    destination,
                })
            })
            .collect()
    }

    pub fn platform_choices<'a>(&self, targets: &'a [TargetChoice]) -> Vec<&'a TargetChoice> {
        let mut choices = Vec::new();
        for target in targets {
            let platform = &target.destination.platform_id;
            if choices
                .iter()
                .any(|choice: &&TargetChoice| &choice.destination.platform_id == platform)
            {
                continue;
            }
            let active = targets
                .iter()
                .filter(|choice| &choice.destination.platform_id == platform)
                .find(|choice| choice.matches(&self.draft));
            let remembered = self
                .platform_accounts
                .get(platform)
                .and_then(|selector| targets.iter().find(|choice| choice.selector() == *selector));
            choices.push(active.or(remembered).unwrap_or(target));
        }
        choices
    }

    pub fn picker_targets(&self) -> Vec<TargetChoice> {
        self.targets()
            .into_iter()
            .filter(|choice| {
                self.account_platform
                    .as_ref()
                    .is_none_or(|platform| &choice.destination.platform_id == platform)
            })
            .collect()
    }

    pub fn open_accounts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let platform = self.draft.target.platform_id.clone();
        self.screen(Screen::Targets, window, cx);
        self.account_platform = Some(platform);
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
        self.account_platform = None;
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

    fn modes(&self) -> &[Mode] {
        self.modules
            .iter()
            .find(|m| {
                m.kind == "publisher"
                    && m.id == self.draft.publisher
                    && m.targets.iter().any(|t| {
                        t.platform_id == self.draft.target.platform_id
                            && t.account_id == self.draft.target.account_id
                    })
            })
            .map_or(&[], |m| m.methods.as_slice())
    }
    pub fn mode(&self) -> Option<Mode> {
        let modes = self.modes();
        modes
            .iter()
            .find(|m| m.id == self.preferred_mode)
            .or_else(|| modes.first())
            .cloned()
    }
    pub fn can_schedule(&self) -> bool {
        self.mode().is_some_and(|m| m.schedule)
    }
    pub fn can_switch_mode(&self) -> bool {
        self.modes().len() > 1
    }

    pub fn cycle_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.locked()
            || self.conflict
            || self.screen != Screen::Compose
            || !self.can_switch_mode()
        {
            return;
        }
        let modes = self.modes();
        let i = modes
            .iter()
            .position(|m| m.id == self.preferred_mode)
            .unwrap_or(0);
        self.preferred_mode = modes[(i + 1) % modes.len()].id.clone();
        self.focus_editor(window, cx);
        cx.notify();
    }
}
