use crate::{args::*, platform, SKILL};
use anyhow::{bail, Context, Result};
use quickpost_core::{App, Draft, Schedule};
use serde_json::{json, Value};

impl Changes {
    fn any(&self) -> bool {
        self.text.is_some()
            || !self.image.is_empty()
            || self.target.is_some()
            || self.schedule.is_some()
            || self.clear_schedule
            || self.clear_images
    }

    fn apply(&self, app: &App, mut draft: Draft) -> Result<Draft> {
        if let Some(target) = &self.target {
            app.select(&mut draft, target)?;
        }
        if let Some(text) = &self.text {
            draft.text.clone_from(text);
        }
        if self.clear_images {
            draft.media.clear();
        }
        for path in &self.image {
            draft.media.push(app.import_image(path)?);
        }
        if self.clear_schedule {
            draft.schedule = None;
        } else if let Some(at) = &self.schedule {
            draft.schedule = Some(Schedule { at: at.clone() });
        }
        Ok(draft)
    }
}

fn nonempty(draft: &Draft) -> bool {
    !draft.text.is_empty() || !draft.media.is_empty() || draft.schedule.is_some()
}

pub(crate) fn execute(cli: Cli) -> Result<Value> {
    if cli.skill {
        return Ok(Value::String(SKILL.to_owned()));
    }
    let command = cli.command.unwrap_or(Command::Compose {
        changes: Changes::default(),
        replace: false,
    });
    let visibility = match command {
        Command::Toggle => Some(platform::Visibility::Toggle),
        Command::Hide => Some(platform::Visibility::Hide),
        _ => None,
    };
    if let Some(visibility) = visibility {
        return Ok(json!({"action": platform::composer(visibility)?}));
    }
    let app = App::open().context("open Quickpost state")?;
    match command {
        Command::Toggle | Command::Hide => unreachable!("handled before opening state"),
        Command::Compose { changes, replace } => {
            let mut draft = app.snapshot()?;
            if changes.any() || replace {
                if nonempty(&draft) && !replace {
                    bail!("compose prefill refused: draft is nonempty; use --replace to explicitly discard it, or draft set to edit it");
                }
                // One revision-checked save: never reset then save across two commits.
                if replace {
                    draft.text.clear();
                    draft.media.clear();
                    draft.schedule = None;
                }
                draft = app.save(changes.apply(&app, draft)?)?;
            }
            let action = platform::composer(platform::Visibility::Show).context(
                "draft retained; could not open/focus quickpost-ui (retry compose without prefill)",
            )?;
            Ok(json!({"action": action, "draft": json!(draft)}))
        }
        Command::Draft { command } => match command {
            DraftCommand::Show => Ok(json!(app.snapshot()?)),
            DraftCommand::Set(changes) => {
                let draft = app.snapshot()?;
                if !changes.any() {
                    bail!("draft set requires at least one field; see draft set --help");
                }
                Ok(json!(app.save(changes.apply(&app, draft)?)?))
            }
            DraftCommand::Reset => Ok(json!(app.reset(app.snapshot()?.revision)?)),
            DraftCommand::Save => Ok(json!(app.submit(app.snapshot()?.revision, "draft")?)),
        },
        Command::Post { changes } => {
            let mut draft = app.snapshot()?;
            if changes.any() {
                draft = app.save(changes.apply(&app, draft)?)?;
            }
            // Deliberately no retries: an error may have an unknown remote outcome.
            Ok(json!(app.submit(draft.revision, "post")?))
        }
        Command::Target { command } => match command {
            TargetCommand::List => {
                let draft = app.snapshot()?;
                Ok(
                    json!({"publisher": draft.publisher, "target": draft.target, "modules": app.modules()?}),
                )
            }
            TargetCommand::Select { selector } => {
                let mut draft = app.snapshot()?;
                app.select(&mut draft, &selector)?;
                Ok(json!(app.save(draft)?))
            }
        },
        Command::Module { command } => match command {
            ModuleCommand::List => Ok(json!(app.modules()?)),
            ModuleCommand::Link { directory } => {
                let manifest = app.link(&directory)?;
                Ok(json!({"linked": manifest.id}))
            }
            ModuleCommand::Unlink { id } => {
                app.unlink(&id)?;
                Ok(json!({"unlinked": id}))
            }
        },
        Command::Transform { id, apply } => {
            let original = app.snapshot()?;
            let mut preview = app.transform(&id, &original)?;
            // Core save must compare the revision that was previewed, not a later snapshot.
            preview.revision = original.revision;
            let draft = if apply { app.save(preview)? } else { preview };
            Ok(json!({"applied": apply, "draft": json!(draft)}))
        }
        Command::Status { id } => {
            let items = app.status(&id, &app.snapshot()?)?;
            Ok(json!(items))
        }
        Command::Receipt => Ok(json!(app.last_receipt()?)),
    }
}
