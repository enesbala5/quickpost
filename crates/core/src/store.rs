use crate::{Draft, Receipt};
use anyhow::{Context, Result, bail};
use fs2::FileExt;
use serde::{Deserialize, Serialize};
use std::{
    env, fmt,
    fs::{self, File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

#[derive(Debug)]
pub struct Conflict;
impl fmt::Display for Conflict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("draft changed in another client; reload before editing or submitting")
    }
}
impl std::error::Error for Conflict {}

#[derive(Debug, Default, Serialize, Deserialize)]
pub(crate) struct Journal {
    pub draft: Draft,
    pub last_receipt: Option<Receipt>,
    // Written before invoking arbitrary publisher code, not after. Survives a host crash.
    pub unresolved_revision: Option<u64>,
}

#[derive(Clone)]
pub(crate) struct Store {
    pub dir: PathBuf,
    pub config: PathBuf,
    pub media: PathBuf,
}
// A concurrent fork can briefly inherit the open file description before exec.
// Explicitly unlock it on scope exit rather than waiting for its last fd to close.
pub(crate) struct Lock(File);
impl Drop for Lock {
    fn drop(&mut self) {
        let _ = FileExt::unlock(&self.0);
    }
}
impl Store {
    pub fn discover() -> Result<Self> {
        if let Some(root) = env::var_os("QUICKPOST_HOME").filter(|v| !v.is_empty()) {
            let root = PathBuf::from(root);
            return Self::new(root.join("state"), root.join("config"));
        }
        let home = env::var_os("HOME").context("set HOME or QUICKPOST_HOME")?;
        let xdg = |key, fallback| {
            env::var_os(key)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .unwrap_or_else(|| PathBuf::from(&home).join(fallback))
                .join("quickpost")
        };
        Self::new(
            xdg("XDG_STATE_HOME", ".local/state"),
            xdg("XDG_CONFIG_HOME", ".config"),
        )
    }
    pub fn new(dir: PathBuf, config: PathBuf) -> Result<Self> {
        private_dir(&dir)?;
        private_dir(&config)?;
        let media = dir.join("media");
        private_dir(&media)?;
        Ok(Self {
            dir: dir.canonicalize()?,
            config: config.canonicalize()?,
            media: media.canonicalize()?,
        })
    }
    pub fn with_state<T>(
        &self,
        f: impl FnOnce(&mut Journal) -> Result<T>,
        write: bool,
    ) -> Result<T> {
        let guard = self.lock_file("state.lock")?;
        FileExt::lock_exclusive(&guard)?;
        let _lock = Lock(guard);
        let path = self.dir.join("state.json");
        let mut state: Journal = match File::open(&path) {
            Ok(file) => serde_json::from_reader(file)
                .context("invalid draft state; refusing to overwrite it")?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Journal::default(),
            Err(e) => return Err(e.into()),
        };
        let value = f(&mut state)?;
        if write {
            let mut tmp = NamedTempFile::new_in(&self.dir)?;
            serde_json::to_writer(&mut tmp, &state)?;
            tmp.flush()?;
            tmp.as_file().sync_all()?;
            tmp.persist(&path)?;
            File::open(&self.dir)?.sync_all()?;
        }
        Ok(value)
    }
    fn lock_file(&self, name: &str) -> Result<File> {
        Ok(OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.dir.join(name))?)
    }
    pub fn writer(&self) -> Result<Lock> {
        let guard = self.lock_file("submission.lock")?;
        if let Err(e) = FileExt::try_lock_exclusive(&guard) {
            if e.kind() == std::io::ErrorKind::WouldBlock {
                bail!("draft busy: another operation is in progress")
            }
            return Err(e.into());
        }
        Ok(Lock(guard))
    }
}
fn private_dir(path: &Path) -> Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path)?;
    Ok(())
}
#[cfg(test)]
#[test]
fn dropping_writer_explicitly_unlocks_shared_file_description() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::new(tmp.path().join("state"), tmp.path().join("config")).unwrap();
    let writer = store.writer().unwrap();
    let _inherited_description = writer.0.try_clone().unwrap();
    assert!(store.writer().is_err());
    drop(writer);
    assert!(store.writer().is_ok());
}

pub(crate) fn check_revision(draft: &Draft, revision: u64) -> Result<()> {
    if draft.revision != revision {
        return Err(Conflict.into());
    }
    Ok(())
}
