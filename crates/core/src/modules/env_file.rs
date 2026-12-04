//! Adapter-scoped runtime secrets. Never source a shell or include values in errors.
use anyhow::{Context, Result, ensure};
use std::{
    collections::BTreeMap,
    fs::OpenOptions,
    io::Read,
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::Path,
};

const LIMIT: u64 = 64 * 1024;

pub(super) fn read(path: &Path) -> Result<BTreeMap<String, String>> {
    ensure!(
        path.is_absolute(),
        "module environment file path must be absolute"
    );
    // Follow agenix's rotation symlink; check the opened file, not the link.
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path)
        .context("module environment file is unavailable")?;
    let meta = file.metadata()?;
    ensure!(
        meta.is_file() && meta.permissions().mode() & 0o077 == 0,
        "module environment file must be a private regular file (0400 or 0600)"
    );
    let mut text = String::new();
    file.take(LIMIT + 1)
        .read_to_string(&mut text)
        .context("cannot read module environment file as UTF-8")?;
    ensure!(
        text.len() as u64 <= LIMIT,
        "module environment file too large"
    );
    let mut vars = BTreeMap::new();
    for line in text
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.starts_with('#'))
    {
        let (name, value) = line
            .split_once('=')
            .context("expected NAME=value in module environment file")?;
        ensure!(
            name.starts_with(|c: char| c == '_' || c.is_ascii_alphabetic())
                && name.bytes().all(|b| b == b'_' || b.is_ascii_alphanumeric()),
            "invalid module environment variable name"
        );
        ensure!(
            !value.contains('\0'),
            "invalid module environment variable value"
        );
        ensure!(
            vars.insert(name.to_owned(), value.to_owned()).is_none(),
            "duplicate module environment variable"
        );
    }
    Ok(vars)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink};

    #[test]
    fn reads_private_symlink_literally_and_rejects_unsafe_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("private");
        let link = dir.path().join("current");
        fs::write(&path, "# raw, not shell\nTOKEN=a=b$HOME\n").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        symlink(&path, &link).unwrap();
        assert_eq!(read(&link).unwrap()["TOKEN"], "a=b$HOME");
        fs::write(&path, "TOKEN=test\nTOKEN=again").unwrap();
        assert!(read(&link).is_err());
        fs::write(&path, "TOKEN=test\n").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(read(&link).is_err());
    }
}
