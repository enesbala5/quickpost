mod args;
mod commands;
mod platform;

use args::Cli;
use clap::Parser;
use serde_json::json;
use std::{ffi::OsString, process::ExitCode};

const SKILL: &str = include_str!("../SKILL.md");

fn json_requested(args: &[OsString]) -> bool {
    let mut args = args.iter().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--" {
            break;
        }
        if arg == "--json" {
            return true;
        }
        if ["--text", "--image", "--target", "--schedule"]
            .iter()
            .any(|flag| arg == *flag)
        {
            args.next();
        }
    }
    false
}

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().collect();
    let json = json_requested(&args);
    let cli = match Cli::try_parse_from(&args) {
        Ok(cli) => cli,
        Err(error) => {
            let success = matches!(
                error.kind(),
                clap::error::ErrorKind::DisplayHelp | clap::error::ErrorKind::DisplayVersion
            );
            if json {
                let value = if success {
                    json!({"ok": true, "result": error.to_string()})
                } else {
                    json!({"ok": false, "error": {"code": "usage", "message": error.to_string()}})
                };
                if success {
                    println!("{value}");
                } else {
                    eprintln!("{value}");
                }
            } else {
                let _ = error.print();
            }
            return ExitCode::from(if success { 0 } else { 2 });
        }
    };
    let skill = cli.skill;
    let json = cli.json;
    match commands::execute(cli) {
        Ok(result) => {
            if json {
                println!("{}", json!({"ok": true, "result": result}));
            } else if skill {
                print!("{}", result.as_str().unwrap_or_default());
            } else {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&result).expect("JSON Value is serializable")
                );
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            if json {
                let code = if error.is::<quickpost_core::Conflict>() {
                    "conflict"
                } else if error.is::<quickpost_core::Uncertain>()
                    || error.is::<quickpost_core::PendingSubmission>()
                {
                    "outcome_unknown"
                } else {
                    "operation_failed"
                };
                eprintln!(
                    "{}",
                    json!({"ok": false, "error": {"code": code, "message": format!("{error:#}")}})
                );
            } else {
                eprintln!("quickpost: {error:#}");
            }
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn clap_schema_is_consistent() {
        Cli::command().debug_assert();
    }

    #[test]
    fn parse_documented_commands() {
        for args in [
            vec![
                "quickpost",
                "compose",
                "--text",
                "a; $(touch /tmp/no)",
                "--replace",
            ],
            vec!["quickpost", "buffer", "show", "--json"],
            vec!["quickpost", "buffer", "set", "--text", "", "--clear-images"],
            vec!["quickpost", "run", "zernio", "draft"],
            vec![
                "quickpost",
                "run",
                "zernio",
                "post",
                "--target",
                "x",
                "--schedule",
                "2030-04-12T09:00:00+02:00",
            ],
            vec!["quickpost", "target", "select", "zernio:x:default"],
            vec!["quickpost", "module", "link", "./module with spaces"],
            vec!["quickpost", "module", "unlink", "zernio"],
            vec!["quickpost", "transform", "example", "--apply"],
            vec!["quickpost", "status", "counter"],
            vec!["quickpost", "receipt"],
        ] {
            Cli::try_parse_from(args).unwrap();
        }
    }

    #[test]
    fn conflicting_schedule_flags_are_usage_errors() {
        assert!(Cli::try_parse_from([
            "quickpost",
            "run",
            "zernio",
            "post",
            "--schedule",
            "later",
            "--clear-schedule"
        ])
        .is_err());
    }

    #[test]
    fn json_detection_does_not_treat_literal_trailing_arguments_as_flags() {
        let args = ["quickpost", "module", "unlink", "--", "--json"].map(OsString::from);
        assert!(!json_requested(&args));
    }
}
