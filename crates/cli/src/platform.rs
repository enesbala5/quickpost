//! Hyprland integration uses literal process arguments, never a shell or exec dispatcher.
use anyhow::{bail, Context, Result};
use fs2::FileExt;
use serde_json::Value;
use std::{
    fs::OpenOptions,
    path::PathBuf,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

fn client_address(clients: &Value) -> Result<Option<&str>> {
    let clients = clients
        .as_array()
        .context("hyprctl clients did not return an array")?;
    for client in clients {
        if client["class"].as_str() != Some("quickpost") {
            continue;
        }
        let address = client["address"]
            .as_str()
            .context("Quickpost client has no address")?;
        let digits = address
            .strip_prefix("0x")
            .context("invalid Hyprland client address")?;
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
            bail!("invalid Hyprland client address");
        }
        return Ok(Some(address));
    }
    Ok(None)
}

fn clients() -> Result<Value> {
    let output = Command::new("hyprctl")
        .args(["-j", "clients"])
        .output()
        .context("run hyprctl -j clients")?;
    if !output.status.success() {
        bail!(
            "hyprctl clients failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    serde_json::from_slice(&output.stdout).context("parse hyprctl clients JSON")
}

fn focus_command(address: &str) -> Command {
    let mut command = Command::new("hyprctl");
    // Address came from client_address's strict hexadecimal validation. This is
    // a Hyprland dispatcher expression, not shell code or user-authored text.
    command.args([
        "dispatch",
        &format!("hl.dsp.focus({{ window = \"address:{address}\" }})"),
    ]);
    command
}

fn focus(address: &str) -> Result<()> {
    let mut output = focus_command(address)
        .output()
        .context("focus Quickpost window")?;
    // Older Hyprland releases predate Lua dispatchers. Focus is safe to retry;
    // submission is not, and never passes through this helper.
    if !output.status.success() || String::from_utf8_lossy(&output.stdout).trim() != "ok" {
        output = Command::new("hyprctl")
            .args(["dispatch", "focuswindow", &format!("address:{address}")])
            .output()
            .context("focus Quickpost using legacy dispatcher")?;
    }
    // Some hyprctl versions print an IPC error with a successful process status.
    if !output.status.success() || String::from_utf8_lossy(&output.stdout).trim() != "ok" {
        bail!(
            "hyprctl focus failed: {} {}",
            String::from_utf8_lossy(&output.stdout).trim(),
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(())
}

pub fn open_composer() -> Result<&'static str> {
    if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_none() {
        bail!("compose requires Hyprland for launch/focus; use draft/post commands headlessly");
    }
    // Serialize CLI launches until a new window is visible. The lock is transport
    // coordination only, never a second draft store. It is released on any exit.
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")
        .context("XDG_RUNTIME_DIR is required for composer launch coordination")?;
    let lock_path = PathBuf::from(runtime).join("quickpost-cli-launch.lock");
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(lock_path)
        .context("open composer launch lock")?;
    lock.lock_exclusive().context("lock composer launch")?;
    if let Some(address) = client_address(&clients()?)? {
        focus(address)?;
        return Ok("focused");
    }
    let mut child = Command::new("quickpost-ui")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("launch quickpost-ui from PATH")?;
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(address) = client_address(&clients()?)? {
            focus(address)?;
            return Ok("launched");
        }
        if let Some(status) = child.try_wait().context("check quickpost-ui startup")? {
            bail!("quickpost-ui exited before creating its window ({status}); run quickpost-ui directly for diagnostics");
        }
        if Instant::now() >= deadline {
            bail!("quickpost-ui launched but its window did not appear within 5 seconds; it may still be starting, check before retrying");
        }
        thread::sleep(Duration::from_millis(100));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn matches_exact_app_id_not_titles_or_other_apps() {
        let clients = json!([
            {"class": "terminal", "title": "Quickpost", "address": "0x1"},
            {"class": "quickpost-other", "address": "0x2"},
            {"class": "quickpost", "address": "0xABC123"}
        ]);
        assert_eq!(client_address(&clients).unwrap(), Some("0xABC123"));
        assert_eq!(client_address(&json!([])).unwrap(), None);
    }

    #[test]
    fn rejects_malformed_and_injected_addresses() {
        for address in [
            "",
            "0x",
            "0x123; exec evil",
            "0x1,dispatch,exec,evil",
            "123",
        ] {
            assert!(client_address(&json!([{"class":"quickpost", "address":address}])).is_err());
        }
        assert!(client_address(&json!({"error":"no compositor"})).is_err());
    }

    #[test]
    fn focus_is_a_literal_argument_not_a_shell_expression() {
        let command = focus_command("0x123");
        assert_eq!(command.get_program(), "hyprctl");
        assert_eq!(
            command.get_args().collect::<Vec<_>>(),
            ["dispatch", "hl.dsp.focus({ window = \"address:0x123\" })"]
        );
    }
}
