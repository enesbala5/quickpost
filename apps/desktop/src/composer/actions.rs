//! Publisher and module actions. All commands run through the shared host.
use std::time::Instant;

use anyhow::Result;
use gpui::{App, Context, Window};
use quickpost_core::{Draft, Receipt};

use super::{Command, Composer, Mode, Notice, Screen, Success};
use crate::{receipt, schedule};

impl Composer {
    pub fn select(&mut self, selector: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.locked() || self.conflict {
            return;
        }
        // Resolve against the same registry as the CLI, not a separate target rule.
        let mut draft = Draft::default();
        self.busy = Some("Switching destination…");
        self.run(
            window,
            cx,
            move |host| {
                host.select(&mut draft, &selector)?;
                Ok((draft.publisher, draft.target))
            },
            |this, result: Result<_>, window, cx| {
                this.busy = None;
                if this.conflict {
                    cx.notify();
                    return;
                }
                match result {
                    Ok((publisher, target)) => {
                        if target != this.draft.target || publisher != this.draft.publisher {
                            if let Some(previous) = this.target() {
                                this.platform_accounts.insert(
                                    previous.destination.platform_id.clone(),
                                    previous.selector(),
                                );
                            }
                            this.draft.publisher = publisher;
                            this.draft.target = target;
                            this.changed(window, cx);
                        }
                        this.message = None;
                        this.screen(Screen::Compose, window, cx);
                    }
                    Err(error) => this.failed(error, cx),
                }
                this.persist(window, cx);
                cx.notify();
            },
        )
        .detach();
        cx.notify();
    }

    pub(super) fn step_target(&mut self, step: isize, window: &mut Window, cx: &mut Context<Self>) {
        let targets = self.targets();
        let choices = self.platform_choices(&targets);
        let len = choices.len() as isize;
        if len == 0 {
            self.screen(Screen::Targets, window, cx);
            return;
        }
        let current = choices
            .iter()
            .position(|choice| choice.matches(&self.draft));
        if len == 1 && current.is_some() {
            return;
        }
        let idx = current.map_or(if step > 0 { 0 } else { len - 1 }, |i| {
            (i as isize + step).rem_euclid(len)
        });
        self.select(choices[idx as usize].selector(), window, cx);
    }

    pub fn command(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        if self.success.is_some() && matches!(command, Command::Hide) {
            close(window, cx);
            return;
        }
        if self.locked() || self.conflict {
            return;
        }
        if self.slash.is_some() {
            if !matches!(command, Command::Hide) {
                return;
            }
            self.close_slash(window, cx);
        }
        self.next = Some(command);
        self.persist(window, cx);
        cx.notify();
    }

    pub(super) fn execute(
        &mut self,
        command: Command,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match command {
            Command::Hide => close(window, cx),
            Command::Reset => self.reset_now(window, cx),
            Command::Submit(kind) => self.submit(kind, window, cx),
            Command::Transform(id) => {
                self.busy = Some("Preparing transform preview…");
                self.message = None;
                let draft = self.draft.clone();
                self.run(
                    window,
                    cx,
                    move |host| host.transform(&id, &draft),
                    |this, result, window, cx| {
                        this.busy = None;
                        match result {
                            Ok(draft) => {
                                this.preview = Some(draft);
                                this.screen(Screen::Preview, window, cx);
                            }
                            Err(error) => this.failed(error, cx),
                        }
                    },
                )
                .detach();
            }
        }
    }

    fn submit(&mut self, kind: Mode, window: &mut Window, cx: &mut Context<Self>) {
        if self.mode().as_ref() != Some(&kind) {
            self.show_error(
                "The active publisher does not support this mode.".into(),
                cx,
            );
            return;
        }
        let target = self
            .target()
            .map(|choice| choice.destination.label)
            .unwrap_or_else(|| self.draft.target.platform_id.to_uppercase());
        let revision = self.draft.revision;
        let post = kind.id == "post";
        let label = kind.label.clone();
        self.message = None;
        self.screen(Screen::Compose, window, cx);
        self.busy = Some(if kind.id == "draft" {
            "Saving draft to publisher…"
        } else if self.draft.schedule.is_some() {
            "Scheduling…"
        } else {
            "Sending…"
        });
        // Only the shared host invokes module processes. Keep the GPUI executor responsive.
        self.run(
            window,
            cx,
            move |host| {
                let receipt = host.submit(revision, &kind.id)?;
                let fresh = matches!(receipt.status.as_str(), "published" | "scheduled")
                    .then(|| host.snapshot());
                Ok((receipt, fresh))
            },
            move |this, result: Result<(Receipt, Option<Result<Draft>>)>, window, cx| {
                this.busy = None;
                match result {
                    Ok((receipt, fresh)) => match receipt.status.as_str() {
                        "published" | "scheduled" if post => {
                            if let Some(Ok(fresh)) = fresh {
                                this.adopt(fresh, window, cx);
                            }
                            let scheduled = receipt.status == "scheduled";
                            let label = if scheduled {
                                format!(
                                    "Scheduled · {}",
                                    receipt
                                        .at
                                        .as_deref()
                                        .map(schedule::label)
                                        .unwrap_or_default()
                                )
                            } else {
                                format!("Posted to {target}")
                            };
                            this.show_success(label, scheduled, window, cx);
                        }
                        "completed" => {
                            this.show_success(format!("{label} · {target}"), false, window, cx)
                        }
                        "draft" => {
                            this.message = Some(Notice::Info(
                                "Draft saved to publisher. Nothing posted.".into(),
                            ))
                        }
                        "accepted" => {
                            this.message = Some(Notice::Info(
                                "Accepted, not confirmed. Check the publisher before retrying."
                                    .into(),
                            ))
                        }
                        status => {
                            this.message = Some(Notice::Info(format!(
                                "Unexpected status: {status}. Check the publisher before retrying."
                            )))
                        }
                    },
                    Err(error) => this.failed(error, cx),
                }
                cx.notify();
            },
        )
        .detach();
    }

    fn show_success(
        &mut self,
        label: String,
        scheduled: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.success = Some(Success {
            label,
            scheduled,
            start: Instant::now(),
        });
        let duration = if self.reduced {
            receipt::REDUCED_DURATION
        } else {
            receipt::DURATION
        };
        cx.spawn_in(window, async move |_, cx| {
            cx.background_executor().timer(duration).await;
            let _ = cx.update(close);
        })
        .detach();
        cx.notify();
    }

    pub fn apply_transform(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(draft) = self.preview.take() else {
            return;
        };
        if self.locked() || self.conflict || self.draft.revision != draft.revision {
            return;
        }
        self.draft = draft;
        self.replace_editor(window, cx);
        self.changed(window, cx);
        self.screen(Screen::Compose, window, cx);
    }

    pub fn reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.command(Command::Reset, window, cx);
    }

    pub fn use_status(&mut self, id: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.status_id = id;
        self.refresh_status(window, cx);
        self.screen(Screen::Compose, window, cx);
    }

    pub(super) fn refresh_status(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.status_task = None;
        self.status_items.clear();
        self.status_error = None;
        let Some(id) = self.status_id.clone() else {
            return;
        };
        if self.dirty || self.success.is_some() {
            return;
        }
        let generation = self.generation;
        let draft = self.draft.clone();
        self.status_task = Some(self.run(
            window,
            cx,
            move |host| host.status(&id, &draft),
            move |this, result, _, cx| {
                if this.generation == generation {
                    match result {
                        Ok(items) => this.status_items = items,
                        Err(error) => this.status_error = Some(format!("Status: {error:#}")),
                    }
                    cx.notify();
                }
            },
        ));
    }
}

fn close(window: &mut Window, cx: &mut App) {
    if let Some(cli) = std::env::var_os("QUICKPOST_MANAGED_CLI") {
        match std::process::Command::new(cli).arg("hide").output() {
            Ok(output) if output.status.success() => return,
            Ok(output) => eprintln!("{}", String::from_utf8_lossy(&output.stderr)),
            Err(error) => eprintln!("quickpost-ui: could not park composer: {error}"),
        }
    }
    window.remove_window();
    cx.quit();
}
