//! Persist local changes without losing edits made during an in-flight write.
use std::time::{Duration, Instant};

use gpui::{ClipboardItem, Context, EntityInputHandler, Task, Window};
use quickpost_core::{App as Host, Conflict, Draft};

use super::{Command, Composer, Notice, Screen};

const ERROR_DURATION: Duration = Duration::from_millis(3800);

impl Composer {
    pub(super) fn run<T: Send + 'static>(
        &self,
        window: &Window,
        cx: &Context<Self>,
        work: impl FnOnce(Host) -> T + Send + 'static,
        finish: impl FnOnce(&mut Self, T, &mut Window, &mut Context<Self>) + 'static,
    ) -> Task<()> {
        let host = self.host.clone();
        let work = cx.background_executor().spawn(async move { work(host) });
        cx.spawn_in(window, async move |weak, cx| {
            let result = work.await;
            let _ = cx
                .update(|window, cx| weak.update(cx, |this, cx| finish(this, result, window, cx)));
        })
    }

    pub(super) fn poll(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.polling || self.locked() || self.saving {
            return;
        }
        self.polling = true;
        let generation = self.generation;
        self.run(
            window,
            cx,
            |host| (host.snapshot(), host.modules()),
            move |this, (draft, modules), window, cx| {
                this.polling = false;
                match modules {
                    Ok(modules) => {
                        if this.module_error.take().is_some() {
                            cx.notify();
                        }
                        if this.modules != modules {
                            this.modules = modules;
                            if this.status_id.as_ref().is_some_and(|id| {
                                !this
                                    .modules
                                    .iter()
                                    .any(|m| &m.id == id && m.kind == "status")
                            }) {
                                this.status_id = None;
                            }
                            this.refresh_status(window, cx);
                            cx.notify();
                        }
                    }
                    Err(error) => {
                        let text = format!("Loading modules: {error:#}");
                        if this.module_error.as_deref() != Some(text.as_str()) {
                            this.module_error = Some(text);
                            cx.notify();
                        }
                    }
                }
                let Ok(draft) = draft else {
                    return;
                };
                if draft.revision <= this.draft.revision
                    || this.generation != generation
                    || this.locked()
                    || this.saving
                {
                    return;
                }
                if this.dirty {
                    this.failed(Conflict.into(), cx);
                } else if this
                    .editor
                    .update(cx, |input, cx| input.marked_text_range(window, cx))
                    .is_none()
                {
                    this.adopt(draft, window, cx);
                    this.message = None;
                }
            },
        )
        .detach();
    }

    pub(super) fn adopt(&mut self, draft: Draft, window: &mut Window, cx: &mut Context<Self>) {
        self.draft = draft;
        self.generation = self.generation.wrapping_add(1);
        self.dirty = false;
        self.save_failed = false;
        self.conflict = false;
        self.save_timer = None;
        self.replace_editor(window, cx);
        if self.slash.is_some() || self.screen != Screen::Compose {
            self.screen(Screen::Compose, window, cx);
        }
        self.refresh_status(window, cx);
        cx.notify();
    }

    pub fn changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.generation = self.generation.wrapping_add(1);
        self.dirty = true;
        self.status_task = None;
        self.status_items.clear();
        self.status_error = None;
        if !self.conflict {
            self.save_timer = Some(cx.spawn_in(window, async move |weak, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(170))
                    .await;
                let _ =
                    cx.update(|window, cx| weak.update(cx, |this, cx| this.persist(window, cx)));
            }));
        }
        cx.notify();
    }

    pub fn persist(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.saving || self.conflict || self.busy.is_some() || self.success.is_some() {
            return;
        }
        if !self.dirty || matches!(self.next, Some(Command::Reset)) {
            if let Some(command) = self.next.take() {
                self.execute(command, window, cx);
            }
            return;
        }
        self.saving = true;
        let generation = self.generation;
        let draft = self.draft.clone();
        self.run(
            window,
            cx,
            move |host| host.save(draft),
            move |this, result, window, cx| {
                this.saving = false;
                match result {
                    Ok(saved) => {
                        // Edits made during the write stay in memory, on top of the new revision.
                        this.draft.revision = saved.revision;
                        this.dirty = this.generation != generation;
                        if this.save_failed {
                            this.message = None;
                            this.save_failed = false;
                        }
                        if this.dirty || this.next.is_some() {
                            this.persist(window, cx);
                        } else {
                            this.refresh_status(window, cx);
                        }
                    }
                    Err(error) => {
                        this.save_failed = true;
                        this.failed(error, cx);
                    }
                }
                cx.notify();
            },
        )
        .detach();
    }

    pub(super) fn failed(&mut self, error: anyhow::Error, cx: &mut Context<Self>) {
        self.next = None;
        self.conflict |= error.is::<Conflict>();
        let text = if self.conflict {
            "Draft changed in another client. Copy local text or reload the saved draft.".into()
        } else {
            format!("{error:#}")
        };
        self.show_error(text, cx);
    }

    pub(super) fn show_error(&mut self, text: String, cx: &mut Context<Self>) {
        let start = Instant::now();
        self.message = Some(Notice::Error { text, start });
        // Keep recovery actions visible until the conflict is resolved or the save succeeds.
        self.error_timer = if self.conflict || self.save_failed {
            None
        } else {
            Some(cx.spawn(async move |weak, cx| {
                cx.background_executor().timer(ERROR_DURATION).await;
                let _ = weak.update(cx, |this, cx| {
                    if matches!(this.message, Some(Notice::Error { start: shown, .. }) if shown == start) {
                        this.message = None;
                        cx.notify();
                    }
                });
            }))
        };
        cx.notify();
    }

    pub fn copy_error(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy.is_some() || self.conflict || self.save_failed {
            return;
        }
        if let Some(Notice::Error { text, .. }) = &self.message {
            cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
            self.message = None;
            self.error_timer = None;
            if self.screen == Screen::Compose {
                self.focus_editor(window, cx);
            } else {
                self.pane_focus.focus(window);
            }
            cx.notify();
        }
    }

    pub fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.locked() || self.saving {
            return;
        }
        self.busy = Some("Reloading saved draft…");
        self.run(
            window,
            cx,
            |host| host.snapshot(),
            |this, result, window, cx| {
                this.busy = None;
                match result {
                    Ok(draft) => {
                        this.message = None;
                        this.adopt(draft, window, cx);
                    }
                    Err(error) => this.failed(error, cx),
                }
            },
        )
        .detach();
        cx.notify();
    }

    pub(super) fn reset_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.save_timer = None;
        let revision = self.draft.revision;
        self.busy = Some("Resetting local draft…");
        self.run(
            window,
            cx,
            move |host| host.reset(revision),
            |this, result, window, cx| {
                this.busy = None;
                match result {
                    Ok(draft) => {
                        this.message = None;
                        this.adopt(draft, window, cx);
                    }
                    Err(error) => this.failed(error, cx),
                }
            },
        )
        .detach();
        cx.notify();
    }
}
