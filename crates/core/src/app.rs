use crate::{
    media,
    modules::Registry,
    store::{Store, check_revision},
    *,
};
use anyhow::{Context, Result, bail, ensure};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use std::path::Path;

#[derive(Debug)]
pub struct PendingSubmission;
impl std::fmt::Display for PendingSubmission {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("previous submission is pending or unknown; inspect the provider before editing or resetting this draft")
    }
}
impl std::error::Error for PendingSubmission {}

/// The sole owner of application mutations. Independent clients coordinate using
/// the same revisioned journal and locks (no resident GUI or network daemon).
#[derive(Clone)]
pub struct App {
    store: Store,
    registry: Registry,
}
impl App {
    pub fn open() -> Result<Self> {
        Self::with_store(Store::discover()?)
    }
    /// For embedded clients/tests that explicitly isolate state from the desktop.
    pub fn at(root: &Path) -> Result<Self> {
        Self::with_store(Store::new(root.join("state"), root.join("config"))?)
    }
    fn with_store(store: Store) -> Result<Self> {
        let registry = store.with_state(|_| Registry::open(&store.config), false)?;
        Ok(Self { store, registry })
    }
    pub fn config_dir(&self) -> &Path {
        &self.store.config
    }
    pub fn snapshot(&self) -> Result<Draft> {
        self.store.with_state(|s| Ok(s.draft.clone()), false)
    }
    pub fn last_receipt(&self) -> Result<Option<Receipt>> {
        self.store.with_state(|s| Ok(s.last_receipt.clone()), false)
    }
    pub fn modules(&self) -> Result<Vec<Manifest>> {
        self.store.with_state(|_| self.registry.list(), false)
    }
    pub fn link(&self, dir: &Path) -> Result<Manifest> {
        let _op = self.store.writer()?;
        self.store.with_state(|_| self.registry.link(dir), false)
    }
    pub fn unlink(&self, id: &str) -> Result<()> {
        let _op = self.store.writer()?;
        self.store.with_state(|_| self.registry.unlink(id), false)
    }
    pub fn select(&self, draft: &mut Draft, selector: &str) -> Result<()> {
        let mut found = None;
        for m in self
            .modules()?
            .into_iter()
            .filter(|m| m.kind == "publisher")
        {
            for t in m.targets {
                if selector == t.platform_id
                    || selector == format!("{}:{}", m.id, t.platform_id)
                    || selector == format!("{}:{}:{}", m.id, t.platform_id, t.account_id)
                {
                    ensure!(
                        found.is_none(),
                        "ambiguous destination; use publisher:platform:account"
                    );
                    found = Some((
                        m.id.clone(),
                        Target {
                            platform_id: t.platform_id,
                            account_id: t.account_id,
                        },
                    ));
                }
            }
        }
        let (publisher, target) =
            found.context("destination not found; list configured publisher targets")?;
        draft.publisher = publisher;
        draft.target = target;
        Ok(())
    }
    pub fn import_image(&self, path: &Path) -> Result<Media> {
        media::import_file(&self.store.media, path)
    }
    pub fn import_bytes(&self, bytes: &[u8]) -> Result<Media> {
        media::import_bytes(&self.store.media, bytes)
    }
    pub fn save(&self, mut draft: Draft) -> Result<Draft> {
        let _op = self.store.writer()?;
        let (old, new) = self.store.with_state(
            |s| {
                check_revision(&s.draft, draft.revision)?;
                self.validate(&draft)?;
                if s.draft == draft {
                    return Ok((s.draft.clone(), draft));
                }
                draft.revision += 1;
                s.unresolved_revision = None;
                Ok((std::mem::replace(&mut s.draft, draft.clone()), draft))
            },
            true,
        )?;
        media::release_removed(&self.store.media, &old, &new);
        Ok(new)
    }
    fn validate(&self, d: &Draft) -> Result<()> {
        ensure!(
            d.text.len() <= 1024 * 1024,
            "draft exceeds 1 MiB text limit"
        );
        if let Some(time) = &d.schedule {
            DateTime::parse_from_rfc3339(&time.at)
                .context("schedule needs an RFC 3339 timestamp with timezone")?;
        }
        media::validate_owned(&self.store.media, &d.media)
    }
    pub fn reset(&self, revision: u64) -> Result<Draft> {
        let _op = self.store.writer()?;
        let (old, new) = self.store.with_state(
            |s| {
                check_revision(&s.draft, revision)?;
                let fresh = blank_after(&s.draft);
                s.unresolved_revision = None;
                Ok((std::mem::replace(&mut s.draft, fresh.clone()), fresh))
            },
            true,
        )?;
        media::release_removed(&self.store.media, &old, &new);
        Ok(new)
    }
    /// Run directly only from headless callers; graphical clients use a worker.
    pub fn submit(&self, revision: u64, method: &str) -> Result<Receipt> {
        let _op = self.store.writer()?;
        let d = self.store.with_state(
            |s| {
                check_revision(&s.draft, revision)?;
                let d = &s.draft;
                self.validate(d)?;
                ensure!(
                    !d.text.trim().is_empty() || !d.media.is_empty(),
                    "nothing to submit"
                );
                let module = self
                    .registry
                    .list()?
                    .into_iter()
                    .find(|m| m.id == d.publisher && m.kind == "publisher")
                    .context("connector not linked")?;
                let action = module
                    .methods
                    .iter()
                    .find(|m| m.id == method)
                    .context("connector does not declare this method")?;
                ensure!(
                    d.schedule.is_none() || action.schedule,
                    "action does not support scheduling; clear the schedule first"
                );
                if s.unresolved_revision == Some(revision) {
                    return Err(PendingSubmission.into());
                }
                if method != "draft"
                    && let Some(t) = &d.schedule
                {
                    ensure!(
                        DateTime::parse_from_rfc3339(&t.at)? > Utc::now(),
                        "scheduled time must be in the future"
                    );
                }
                s.unresolved_revision = Some(revision);
                Ok(d.clone())
            },
            true,
        )?;
        let result = self.registry.invoke(&d.publisher,method,&PostInput::from(&d)).and_then(|value| {
            let receipt: Receipt = serde_json::from_value(value).context(Uncertain)?;
            let valid = match method {
                "draft" => receipt.status=="draft",
                "post" => match receipt.status.as_str() {
                    "accepted" => true,
                    "published" => d.schedule.is_none(),
                    "scheduled" => d.schedule.is_some() && receipt.reference.as_deref().is_some_and(|s|!s.trim().is_empty()) && receipt.at.as_ref().is_some_and(|s|DateTime::parse_from_rfc3339(s).is_ok()),
                    _ => false,
                },
                _ => matches!(receipt.status.as_str(), "completed" | "accepted"),
            };
            if !valid { return Err(anyhow::Error::new(Uncertain).context("publisher returned an unexpected status; verify the outcome before retrying")); }
            Ok(receipt)
        });
        let receipt = match result {
            Ok(r) => r,
            Err(e) => {
                if !e.is::<Uncertain>() {
                    self.store.with_state(
                        |s| {
                            s.unresolved_revision = None;
                            Ok(())
                        },
                        true,
                    )?;
                }
                return Err(e);
            }
        };
        let after = self
            .store
            .with_state(
                |s| {
                    check_revision(&s.draft, revision)?;
                    s.last_receipt = Some(receipt.clone());
                    if matches!(receipt.status.as_str(), "scheduled" | "published") {
                        s.draft = blank_after(&s.draft);
                    }
                    if receipt.status != "accepted" {
                        s.unresolved_revision = None;
                    }
                    Ok(s.draft.clone())
                },
                true,
            )
            .context(
                "provider returned a receipt but local state was not saved; verify before retrying",
            )?;
        media::release_removed(&self.store.media, &d, &after);
        Ok(receipt)
    }
    pub fn transform(&self, id: &str, draft: &Draft) -> Result<Draft> {
        #[derive(Deserialize)]
        struct Replacement {
            text: String,
            media: Option<Vec<Media>>,
        }
        let r: Replacement = serde_json::from_value(self.registry.invoke(
            id,
            "transform",
            &PostInput::from(draft),
        )?)?;
        let mut new = draft.clone();
        new.text = r.text;
        if let Some(items) = r.media {
            ensure!(items.len() <= 32, "transform returned too many attachments");
            new.media = items
                .into_iter()
                .map(|m| {
                    if m.path.parent() == Some(&self.store.media) {
                        Ok(m)
                    } else {
                        self.import_image(&m.path)
                    }
                })
                .collect::<Result<_>>()?;
        }
        self.validate(&new)?;
        Ok(new)
    }
    pub fn status(&self, id: &str, draft: &Draft) -> Result<Vec<FooterItem>> {
        let items: Vec<FooterItem> = serde_json::from_value(self.registry.invoke(
            id,
            "status",
            &PostInput::from(draft),
        )?)?;
        if items.len() > 32 {
            bail!("status module returned too many footer items")
        }
        Ok(items)
    }
}
fn blank_after(d: &Draft) -> Draft {
    Draft {
        revision: d.revision + 1,
        publisher: d.publisher.clone(),
        target: d.target.clone(),
        ..Draft::default()
    }
}
