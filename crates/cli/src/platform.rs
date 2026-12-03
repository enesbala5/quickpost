//! Hyprland integration uses literal process arguments, never a shell.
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

const PARKED: &str = "special:quickpost-hidden";

#[derive(Clone, Copy)]
pub enum Visibility {
    Show,
    Toggle,
    Hide,
}

struct Client<'a> {
    address: &'a str,
    parked: bool,
    pinned: bool,
}

fn find_client(clients: &Value) -> Result<Option<Client<'_>>> {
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
        return Ok(Some(Client {
            address,
            parked: client["workspace"]["name"].as_str() == Some(PARKED),
            pinned: client["pinned"].as_bool().unwrap_or(false),
        }));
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

fn dispatch(lua: &str, legacy: &[&str]) -> Result<()> {
    let run = |args: &[&str]| {
        Command::new("hyprctl")
            .arg("dispatch")
            .args(args)
            .output()
            .context("run Hyprland dispatcher")
    };
    // Some hyprctl versions print an IPC error with a successful exit status.
    let ok = |output: &std::process::Output| {
        output.status.success() && output.stdout.trim_ascii() == b"ok"
    };
    let output = run(&[lua])?;
    if ok(&output) {
        return Ok(());
    }
    // Only use legacy dispatchers if the Lua expression was not recognized,
    // not if an operation ran and reported an error.
    let stdout = String::from_utf8_lossy(&output.stdout);
    if stdout.contains("Invalid dispatcher") || stdout.contains("does not exist") {
        let output = run(legacy)?;
        if ok(&output) {
            return Ok(());
        }
    }
    bail!(
        "hyprctl dispatch failed: {} {}",
        stdout.trim(),
        String::from_utf8_lossy(&output.stderr).trim()
    );
}

impl Client<'_> {
    fn set_pinned(&self, pinned: bool) -> Result<()> {
        if pinned != self.pinned {
            let action = if pinned { "enable" } else { "disable" };
            dispatch(
                &format!(
                    r#"hl.dsp.window.pin({{ window = "address:{}", action = "{action}" }})"#,
                    self.address
                ),
                &["pin", &format!("address:{}", self.address)],
            )?;
        }
        Ok(())
    }

    fn show(&self) -> Result<()> {
        if self.parked {
            // Restore to the focused monitor's regular workspace, not a special overlay.
            dispatch(
                &format!(
                    r#"hl.dsp.window.move({{ window = "address:{}", monitor = "current", follow = false }})"#,
                    self.address
                ),
                &[
                    "movetoworkspacesilent",
                    &format!("+0,address:{}", self.address),
                ],
            )?;
        }
        self.set_pinned(true)?;
        dispatch(
            &format!(r#"hl.dsp.focus({{ window = "address:{}" }})"#, self.address),
            &["focuswindow", &format!("address:{}", self.address)],
        )
    }

    fn hide(&self) -> Result<()> {
        if self.parked {
            return Ok(());
        }
        // A pinned window cannot move to a special workspace.
        self.set_pinned(false)?;
        if let Err(error) = dispatch(
            &format!(
                r#"hl.dsp.window.move({{ window = "address:{}", workspace = "{PARKED}", follow = false }})"#,
                self.address
            ),
            &[
                "movetoworkspacesilent",
                &format!("{PARKED},address:{}", self.address),
            ],
        ) {
            if self.pinned {
                let _ = Client {
                    pinned: false,
                    ..*self
                }
                .set_pinned(true);
            }
            return Err(error);
        }
        Ok(())
    }
}

pub fn composer(visibility: Visibility) -> Result<&'static str> {
    if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_none() {
        bail!("composer visibility requires Hyprland; use draft/post commands headlessly");
    }
    // Serialize both the initial launch and subsequent visibility transitions.
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")
        .context("XDG_RUNTIME_DIR is required for composer launch coordination")?;
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(PathBuf::from(runtime).join("quickpost-cli-launch.lock"))
        .context("open composer launch lock")?;
    lock.lock_exclusive().context("lock composer launch")?;
    if let Some(client) = find_client(&clients()?)? {
        if matches!(visibility, Visibility::Hide)
            || (matches!(visibility, Visibility::Toggle) && !client.parked)
        {
            client.hide()?;
            return Ok("hidden");
        }
        client.show()?;
        return Ok(if client.parked { "shown" } else { "focused" });
    }
    if matches!(visibility, Visibility::Hide) {
        return Ok("hidden");
    }
    let launcher =
        std::env::var_os("QUICKPOST_UI_LAUNCHER").unwrap_or_else(|| "quickpost-ui".into());
    let mut child = Command::new(launcher)
        .env("QUICKPOST_MANAGED_CLI", std::env::current_exe()?)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("launch quickpost-ui")?;
    let deadline = Instant::now() + Duration::from_secs(12);
    let startup = loop {
        match clients() {
            Ok(value) => match find_client(&value) {
                Ok(Some(client)) => {
                    client.show()?;
                    return Ok("launched");
                }
                Ok(None) => (),
                Err(error) => break error,
            },
            Err(error) => break error,
        }
        match child.try_wait() {
            Ok(Some(status)) => bail!("quickpost-ui exited before creating its window ({status}); run it directly for diagnostics"),
            Ok(None) => (),
            Err(error) => break error.into(),
        }
        if Instant::now() >= deadline {
            break anyhow::anyhow!("quickpost-ui did not create a window within 12 seconds");
        }
        thread::sleep(Duration::from_millis(25));
    };
    // Do not leave a late-starting child to race the next shortcut press.
    let _ = child.kill();
    let _ = child.wait();
    Err(startup)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn matches_exact_app_id_and_recognizes_parked_window() {
        let clients = json!([
            {"class": "terminal", "title": "Quickpost", "address": "0x1"},
            {"class": "quickpost-other", "address": "0x2"},
            {"class": "quickpost", "address": "0xABC123", "workspace": {"name": PARKED}}
        ]);
        let client = find_client(&clients).unwrap().unwrap();
        assert_eq!(client.address, "0xABC123");
        assert!(client.parked);
        assert!(find_client(&json!([])).unwrap().is_none());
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
            assert!(find_client(&json!([{"class":"quickpost", "address":address}])).is_err());
        }
        assert!(find_client(&json!({"error":"no compositor"})).is_err());
    }
}
