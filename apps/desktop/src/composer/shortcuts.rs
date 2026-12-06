//! App commands only. Text editing, IME, Escape and focus navigation remain native.
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    io::ErrorKind,
    path::Path,
};

use anyhow::{Context as _, Result, ensure};
use gpui::{Context, Keystroke, Window};

use super::Composer;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shortcut {
    Help,
    Send,
    Mode,
    Schedule,
    Attach,
    Tools,
    Next,
    Previous,
    NextAlt,
    PreviousAlt,
    Tab(usize),
}

pub struct Spec {
    pub action: Shortcut,
    id: &'static str,
    pub label: &'static str,
    default: &'static str,
}

impl Spec {
    const fn new(
        action: Shortcut,
        id: &'static str,
        label: &'static str,
        default: &'static str,
    ) -> Self {
        Self {
            action,
            id,
            label,
            default,
        }
    }
}

pub const SPECS: &[Spec] = &[
    Spec::new(Shortcut::Help, "shortcuts", "Keyboard shortcuts", "f1"),
    Spec::new(Shortcut::Send, "send", "Send", "ctrl-enter"),
    Spec::new(Shortcut::Mode, "mode", "Switch method", "shift-tab"),
    Spec::new(
        Shortcut::Schedule,
        "schedule",
        "Set time",
        "ctrl-shift-enter",
    ),
    Spec::new(Shortcut::Attach, "attach", "Attach image", "ctrl-o"),
    Spec::new(Shortcut::Tools, "tools", "Tools", "ctrl-k"),
    Spec::new(Shortcut::Next, "next", "Next tab", "ctrl-tab"),
    Spec::new(
        Shortcut::Previous,
        "previous",
        "Previous tab",
        "ctrl-shift-tab",
    ),
    Spec::new(
        Shortcut::NextAlt,
        "next-alt",
        "Next tab (alternate)",
        "alt-right",
    ),
    Spec::new(
        Shortcut::PreviousAlt,
        "previous-alt",
        "Previous tab (alternate)",
        "alt-left",
    ),
    Spec::new(Shortcut::Tab(0), "tab-1", "Select tab 1", "ctrl-1"),
    Spec::new(Shortcut::Tab(1), "tab-2", "Select tab 2", "ctrl-2"),
    Spec::new(Shortcut::Tab(2), "tab-3", "Select tab 3", "ctrl-3"),
    Spec::new(Shortcut::Tab(3), "tab-4", "Select tab 4", "ctrl-4"),
    Spec::new(Shortcut::Tab(4), "tab-5", "Select tab 5", "ctrl-5"),
    Spec::new(Shortcut::Tab(5), "tab-6", "Select tab 6", "ctrl-6"),
    Spec::new(Shortcut::Tab(6), "tab-7", "Select tab 7", "ctrl-7"),
    Spec::new(Shortcut::Tab(7), "tab-8", "Select tab 8", "ctrl-8"),
    Spec::new(Shortcut::Tab(8), "tab-9", "Select tab 9", "ctrl-9"),
];

fn valid_chord(stroke: &Keystroke) -> bool {
    let key = stroke.key.as_str();
    let m = stroke.modifiers;
    if m.platform || m.function || (m.control && m.alt) {
        return false;
    }
    if matches!(
        key,
        "f1" | "f2" | "f3" | "f4" | "f5" | "f6" | "f7" | "f8" | "f9" | "f10" | "f11" | "f12"
    ) {
        return true;
    }
    if key == "tab" {
        return m.control || m.alt || m.shift;
    }
    if matches!(key, "left" | "right") {
        return m.alt && !m.shift;
    }
    if !m.control && !m.alt {
        return false;
    }
    if key == "enter" {
        return true;
    }
    key.len() == 1
        && key.as_bytes()[0].is_ascii_alphanumeric()
        && !(m.control && matches!(key, "a" | "c" | "v" | "x" | "y" | "z"))
}

#[derive(Clone, Default)]
pub struct Bindings(BTreeMap<String, String>);

impl Bindings {
    fn chord(&self, spec: &Spec) -> &str {
        self.0.get(spec.id).map_or(spec.default, String::as_str)
    }
    pub fn label(&self, action: Shortcut) -> String {
        let spec = SPECS
            .iter()
            .find(|s| s.action == action)
            .expect("known shortcut");
        self.chord(spec)
            .split('-')
            .map(|key| match key {
                "ctrl" => "Ctrl".into(),
                "shift" => "Shift".into(),
                "alt" => "Alt".into(),
                "enter" => "↵".into(),
                "tab" => "Tab".into(),
                "left" => "←".into(),
                "right" => "→".into(),
                _ => key.to_uppercase(),
            })
            .collect::<Vec<_>>()
            .join("+")
    }
    pub fn lookup(&self, stroke: &Keystroke) -> Option<Shortcut> {
        let chord = stroke.unparse();
        SPECS
            .iter()
            .find(|s| self.chord(s) == chord)
            .map(|s| s.action)
    }
    fn assign(&mut self, action: Shortcut, stroke: &Keystroke) -> Result<()> {
        ensure!(
            valid_chord(stroke),
            "Use Ctrl or Alt with a letter or number, or a function key. Editing keys are reserved."
        );
        let chord = stroke.unparse();
        if let Some(other) = SPECS
            .iter()
            .find(|s| s.action != action && self.chord(s) == chord)
        {
            anyhow::bail!("Already assigned to {}.", other.label);
        }
        let spec = SPECS.iter().find(|s| s.action == action).unwrap();
        if chord == spec.default {
            self.0.remove(spec.id);
        } else {
            self.0.insert(spec.id.into(), chord);
        }
        Ok(())
    }
    pub fn load(dir: &Path) -> Result<Self> {
        let data = match fs::read(dir.join("shortcuts.json")) {
            Ok(data) => data,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e.into()),
        };
        let map = Self(serde_json::from_slice(&data)?);
        ensure!(
            map.0.keys().all(|id| SPECS.iter().any(|s| s.id == id)),
            "Unknown shortcut"
        );
        let mut seen = HashSet::new();
        for s in SPECS {
            let chord = map.chord(s);
            let stroke = Keystroke::parse(chord)?;
            ensure!(
                valid_chord(&stroke) && stroke.unparse() == chord && seen.insert(chord),
                "Invalid or duplicate binding: {chord}"
            );
        }
        Ok(map)
    }
    fn save(&self, dir: &Path) -> Result<()> {
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer_pretty(tmp.as_file_mut(), &self.0)?;
        tmp.persist(dir.join("shortcuts.json"))
            .context("saving shortcuts")?;
        Ok(())
    }
}

pub struct ShortcutEdit {
    pub pending: Bindings,
    pub recording: Option<Shortcut>,
    pub message: String,
}

impl Composer {
    pub fn edit_shortcuts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.shortcut_edit = Some(ShortcutEdit {
            pending: self.bindings.clone(),
            recording: None,
            message: String::new(),
        });
        self.pane_focus.focus(window);
        cx.notify();
    }
    pub fn finish_shortcuts(&mut self, save: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(edit) = self.shortcut_edit.as_mut()
            && save
        {
            if let Err(e) = edit.pending.save(self.host.config_dir()) {
                edit.message = format!("Could not save: {e:#}");
                cx.notify();
                return;
            }
            self.bindings = edit.pending.clone();
        }
        self.shortcut_edit = None;
        self.pane_focus.focus(window);
        cx.notify();
    }
    pub(super) fn capture_shortcut(&mut self, stroke: &Keystroke, cx: &mut Context<Self>) -> bool {
        let Some(edit) = &mut self.shortcut_edit else {
            return false;
        };
        let Some(action) = edit.recording else {
            return false;
        };
        if stroke.key == "escape" && !stroke.modifiers.modified() {
            edit.recording = None;
            edit.message.clear();
        } else {
            match edit.pending.assign(action, stroke) {
                Ok(()) => {
                    edit.recording = None;
                    edit.message.clear();
                }
                Err(e) => edit.message = e.to_string(),
            }
        }
        cx.notify();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edits_round_trip_and_restore_without_touching_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let mut map = Bindings::load(dir.path()).unwrap();
        let old = Keystroke::parse("ctrl-2").unwrap();
        let new = Keystroke::parse("alt-2").unwrap();
        assert_eq!(map.lookup(&old), Some(Shortcut::Tab(1)));
        map.assign(Shortcut::Tab(1), &new).unwrap();
        map.save(dir.path()).unwrap();
        let map = Bindings::load(dir.path()).unwrap();
        assert_eq!(map.lookup(&new), Some(Shortcut::Tab(1)));
        assert_eq!(map.lookup(&old), None);
        Bindings::default().save(dir.path()).unwrap();
        assert_eq!(
            Bindings::load(dir.path()).unwrap().lookup(&old),
            Some(Shortcut::Tab(1))
        );
    }
    #[test]
    fn reject_conflicts_and_reserved_keys() {
        let mut map = Bindings::default();
        for key in [
            "ctrl-enter",
            "escape",
            "a",
            "shift-a",
            "ctrl-c",
            "ctrl-alt-e",
            "ctrl-shift-left",
        ] {
            assert!(
                map.assign(Shortcut::Mode, &Keystroke::parse(key).unwrap())
                    .is_err()
            );
        }
        assert_eq!(map.label(Shortcut::Mode), "Shift+Tab");
    }
}
