use super::shortcuts::{Bindings, Shortcut};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SlashAction {
    Targets,
    Schedule,
    Attach,
    Tools,
    Mode,
    Shortcuts,
    Reset,
}

pub(crate) struct SlashCommand {
    pub name: &'static str,
    pub description: &'static str,
    pub action: SlashAction,
}

impl SlashCommand {
    pub(crate) fn key_label(&self, bindings: &Bindings) -> Option<String> {
        Some(bindings.label(match self.action {
            SlashAction::Attach => Shortcut::Attach,
            SlashAction::Schedule => Shortcut::Schedule,
            SlashAction::Tools => Shortcut::Tools,
            SlashAction::Mode => Shortcut::Mode,
            SlashAction::Shortcuts => Shortcut::Help,
            // The palette opens only at an empty selection, where Ctrl+C opens Reset.
            SlashAction::Reset => return Some("Ctrl+C".into()),
            SlashAction::Targets => return None,
        }))
    }
}

static COMMANDS: [SlashCommand; 7] = [
    SlashCommand {
        name: "attach",
        description: "Attach images to the draft",
        action: SlashAction::Attach,
    },
    SlashCommand {
        name: "targets",
        description: "Choose a destination",
        action: SlashAction::Targets,
    },
    SlashCommand {
        name: "schedule",
        description: "Set the date and time",
        action: SlashAction::Schedule,
    },
    SlashCommand {
        name: "tools",
        description: "Open composer tools",
        action: SlashAction::Tools,
    },
    SlashCommand {
        name: "mode",
        description: "Cycle connector actions",
        action: SlashAction::Mode,
    },
    SlashCommand {
        name: "shortcuts",
        description: "Show keyboard shortcuts",
        action: SlashAction::Shortcuts,
    },
    SlashCommand {
        name: "reset",
        description: "Review the reset confirmation",
        action: SlashAction::Reset,
    },
];

pub(crate) fn matches(query: &str) -> Vec<&'static SlashCommand> {
    COMMANDS
        .iter()
        .filter(|command| {
            command
                .name
                .get(..query.len())
                .is_some_and(|prefix| prefix.eq_ignore_ascii_case(query))
        })
        .collect()
}

pub(crate) fn move_selection(current: usize, delta: isize, len: usize) -> usize {
    if len == 0 {
        0
    } else {
        (current as isize + delta).rem_euclid(len as isize) as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_query_returns_all_commands_in_palette_order() {
        let names: Vec<_> = matches("").iter().map(|command| command.name).collect();
        assert_eq!(
            names,
            [
                "attach",
                "targets",
                "schedule",
                "tools",
                "mode",
                "shortcuts",
                "reset"
            ]
        );
    }

    #[test]
    fn command_rows_show_only_their_own_active_binding() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("shortcuts.json"), r#"{"attach":"alt-i"}"#).unwrap();
        let bindings = Bindings::load(dir.path()).unwrap();
        assert_eq!(
            matches("attach")[0].key_label(&bindings).as_deref(),
            Some("Alt+I")
        );
        assert!(matches("targets")[0].key_label(&bindings).is_none());
    }

    #[test]
    fn matches_case_insensitive_prefixes_only() {
        let actions: Vec<_> = matches("S").iter().map(|command| command.action).collect();
        assert_eq!(actions, [SlashAction::Schedule, SlashAction::Shortcuts]);
        assert_eq!(matches("ToOlS")[0].action, SlashAction::Tools);
        assert!(matches("ched").is_empty());
        assert!(matches("targets-extra").is_empty());
    }

    #[test]
    fn selection_wraps_in_both_directions() {
        assert_eq!(move_selection(6, 1, 7), 0);
        assert_eq!(move_selection(0, -1, 7), 6);
        assert_eq!(move_selection(2, 16, 7), 4);
        assert_eq!(move_selection(2, -16, 7), 0);
        assert_eq!(move_selection(9, 0, 7), 2);
    }

    #[test]
    fn empty_selection_stays_at_zero() {
        assert_eq!(move_selection(0, -1, 0), 0);
    }
}
