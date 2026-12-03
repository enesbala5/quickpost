use crate::{Draft, Media};
use anyhow::{Context, Result, bail, ensure};
use image::{ImageFormat, ImageReader};
use std::{
    fs::{self, File},
    io::{Cursor, Read, Write},
    path::{Path, PathBuf},
};
use tempfile::Builder;

const MAX_IMAGE_BYTES: usize = 32 * 1024 * 1024;

/// Only treat the entire clipboard item as a local image reference. Never fetch a URL.
pub fn paste_path(text: &str) -> Option<PathBuf> {
    let s = text.trim();
    if s.is_empty() || s.contains(['\n', '\r', '\0']) {
        return None;
    }
    let s = s
        .strip_prefix('"')
        .and_then(|v| v.strip_suffix('"'))
        .or_else(|| s.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')))
        .unwrap_or(s);
    let path = if s.starts_with("file:") {
        url::Url::parse(s).ok()?.to_file_path().ok()?
    } else if let Some(suffix) = s.strip_prefix("~/") {
        PathBuf::from(std::env::var_os("HOME")?).join(suffix)
    } else {
        PathBuf::from(s)
    };
    if !path.is_file() {
        return None;
    }
    let mut header = [0u8; 32];
    let n = File::open(&path).ok()?.read(&mut header).ok()?;
    image_info(image::guess_format(&header[..n]).ok()?).ok()?;
    path.canonicalize().ok()
}
fn image_info(format: ImageFormat) -> Result<(&'static str, &'static str)> {
    Ok(match format {
        ImageFormat::Png => ("image/png", ".png"),
        ImageFormat::Jpeg => ("image/jpeg", ".jpg"),
        ImageFormat::WebP => ("image/webp", ".webp"),
        ImageFormat::Gif => ("image/gif", ".gif"),
        _ => bail!("unsupported image; use PNG, JPEG, WebP or GIF"),
    })
}
pub(crate) fn import_file(dir: &Path, source: &Path) -> Result<Media> {
    let file =
        File::open(source).with_context(|| format!("could not open {}", source.display()))?;
    let meta = file.metadata()?;
    ensure!(meta.is_file(), "expected an image file");
    ensure!(meta.len() <= MAX_IMAGE_BYTES as u64, "image exceeds 32 MiB");
    let mut data = vec![];
    file.take(MAX_IMAGE_BYTES as u64 + 1)
        .read_to_end(&mut data)?;
    import_bytes(dir, &data)
}
pub(crate) fn import_bytes(dir: &Path, bytes: &[u8]) -> Result<Media> {
    ensure!(bytes.len() <= MAX_IMAGE_BYTES, "image exceeds 32 MiB");
    let fmt = image::guess_format(bytes).context("unrecognized image data")?;
    let (mime, suffix) = image_info(fmt)?;
    let (w, h) = ImageReader::with_format(Cursor::new(bytes), fmt)
        .into_dimensions()
        .context("invalid image header")?;
    ensure!(
        w > 0 && h > 0 && u64::from(w) * u64::from(h) <= 50_000_000,
        "image dimensions exceed limit"
    );
    let mut file = Builder::new()
        .prefix("asset-")
        .suffix(suffix)
        .tempfile_in(dir)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    let (_, path) = file.keep()?;
    Ok(Media {
        path,
        mime: mime.into(),
    })
}
pub(crate) fn validate_owned(dir: &Path, items: &[Media]) -> Result<()> {
    ensure!(items.len() <= 32, "too many attachments (max 32)");
    for m in items {
        ensure!(
            m.path.parent() == Some(dir)
                && m.path.canonicalize().ok().as_ref() == Some(&m.path)
                && m.path.is_file(),
            "attachment missing or outside draft storage; import it first"
        );
        let mime = image_info(ImageFormat::from_path(&m.path)?)?.0;
        ensure!(
            m.mime == mime,
            "attachment MIME type does not match its format"
        );
    }
    Ok(())
}
// Called only after a successful state commit with the operation lock held.
pub(crate) fn release_removed(dir: &Path, old: &Draft, new: &Draft) {
    for item in &old.media {
        if item.path.parent() == Some(dir) && !new.media.iter().any(|m| m.path == item.path) {
            let _ = fs::remove_file(&item.path);
        }
    }
}
