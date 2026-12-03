use std::path::PathBuf;

use anyhow::Result;
use gpui::{ClipboardEntry, ClipboardItem};
use quickpost_core::{App, Media, paste_path};

pub enum Content {
    Image(Vec<u8>),
    Text(String),
    UriList(String),
}

pub enum Paste {
    Media(Vec<Media>, Option<String>),
    Text(String),
}

impl Content {
    pub fn from_gpui(item: ClipboardItem) -> Option<Self> {
        let text = item.text();
        for entry in item.into_entries() {
            if let ClipboardEntry::Image(image) = entry {
                return Some(Self::Image(image.bytes));
            }
        }
        text.map(Self::Text)
    }

    pub fn prepare(self, host: &App, slots: usize) -> Result<Paste> {
        Ok(match self {
            Self::Image(bytes) => {
                anyhow::ensure!(slots > 0, "Maximum 32 attachments");
                Paste::Media(vec![host.import_bytes(&bytes)?], None)
            }
            Self::Text(text) => match paste_path(&text) {
                Some(path) => import_paths(host, vec![path], slots),
                None => Paste::Text(text),
            },
            Self::UriList(text) => match uri_paths(&text) {
                Some(paths) => import_paths(host, paths, slots),
                None => Paste::Text(text),
            },
        })
    }
}

fn uri_paths(text: &str) -> Option<Vec<PathBuf>> {
    let paths = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            line.starts_with("file:")
                .then(|| paste_path(line))
                .flatten()
        })
        .collect::<Option<Vec<_>>>()?;
    (!paths.is_empty()).then_some(paths)
}

pub fn import_paths(host: &App, paths: Vec<PathBuf>, slots: usize) -> Paste {
    let mut media = Vec::new();
    let mut error = (paths.len() > slots).then(|| "Maximum 32 attachments".to_owned());
    for path in paths.into_iter().take(slots) {
        match host.import_image(&path) {
            Ok(image) => media.push(image),
            Err(err) => {
                error.get_or_insert_with(|| format!("{err:#}"));
            }
        }
    }
    Paste::Media(media, error)
}

// GPUI 0.2.2's Wayland reader prefers plain text over image data and never requests
// text/uri-list. On data-control compositors, read those offers on the worker first.
#[cfg(target_os = "linux")]
pub fn read_wayland() -> Result<Option<Content>> {
    use std::io::Read;
    use wl_clipboard_rs::paste::{ClipboardType, MimeType, Seat, get_contents, get_mime_types};

    if std::env::var_os("WAYLAND_DISPLAY").is_none() && std::env::var_os("WAYLAND_SOCKET").is_none()
    {
        return Ok(None);
    }
    let clipboard = ClipboardType::Regular;
    let seat = Seat::Unspecified;
    let Ok(types) = get_mime_types(clipboard, seat) else {
        return Ok(None); // GPUI still works without the data-control protocol.
    };
    let image = ["image/png", "image/jpeg", "image/webp", "image/gif"]
        .into_iter()
        .find(|mime| types.contains(*mime));
    let mimes = match image {
        Some(mime) => MimeType::Specific(mime),
        None => MimeType::TextWithPriority("text/uri-list"),
    };
    let Ok((pipe, mime)) = get_contents(clipboard, seat, mimes) else {
        return Ok(None);
    };
    const MAX: u64 = 32 * 1024 * 1024;
    let mut bytes = Vec::new();
    pipe.take(MAX + 1).read_to_end(&mut bytes)?;
    anyhow::ensure!(
        bytes.len() as u64 <= MAX,
        "Clipboard contents exceed 32 MiB"
    );
    Ok(Some(if mime.starts_with("image/") {
        Content::Image(bytes)
    } else if mime == "text/uri-list" {
        Content::UriList(String::from_utf8(bytes)?)
    } else {
        Content::Text(String::from_utf8(bytes)?.replace("\r\n", "\n"))
    }))
}

#[cfg(not(target_os = "linux"))]
pub fn read_wayland() -> Result<Option<Content>> {
    Ok(None)
}
