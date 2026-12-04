//! All state and modules are local fixtures. Never contact a provider or display.
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use tempfile::TempDir;

struct Harness {
    root: TempDir,
}
impl Harness {
    fn new() -> Self {
        Self {
            root: tempfile::tempdir().unwrap(),
        }
    }
    fn path(&self) -> &Path {
        self.root.path()
    }
    fn command(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_quickpost"));
        command
            .env("QUICKPOST_HOME", self.path().join("state"))
            .env("XDG_CONFIG_HOME", self.path().join("config"))
            .env("XDG_DATA_HOME", self.path().join("data"))
            .env("XDG_STATE_HOME", self.path().join("xdg-state"))
            .env("XDG_RUNTIME_DIR", self.path())
            .env_remove("HYPRLAND_INSTANCE_SIGNATURE")
            .env_remove("WAYLAND_DISPLAY")
            .env_remove("DISPLAY")
            .env_remove("ZERNIO_API_KEY")
            .env_remove("ZERNIO_ACCOUNT_ID");
        command
    }
    fn run(&self, args: &[&str]) -> Output {
        self.command().args(args).arg("--json").output().unwrap()
    }
    fn ok(&self, args: &[&str]) -> Value {
        let output = self.run(args);
        assert!(
            output.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(output.stderr.is_empty());
        let value: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(value["ok"], true);
        value["result"].clone()
    }
    fn error(&self, args: &[&str], exit: i32) -> Value {
        let output = self.run(args);
        assert_eq!(output.status.code(), Some(exit), "{args:?}");
        assert!(output.stdout.is_empty());
        let value: Value = serde_json::from_slice(&output.stderr).unwrap();
        assert_eq!(value["ok"], false);
        value["error"].clone()
    }
    fn module(&self, id: &str, kind: &str, result: Value) -> PathBuf {
        let directory = self.path().join(format!("module {id}"));
        fs::create_dir_all(&directory).unwrap();
        fs::write(directory.join("quickpost.json"), serde_json::to_vec(&json!({
            "version":1, "id":id, "type":kind, "command":["sh","fixture.sh"],
            "methods": if kind == "publisher" {json!([{"id":"post","label":"Post","schedule":true},{"id":"draft","label":"Draft","schedule":true},{"id":"spawn","label":"Spawn"}])} else {json!([])},
            "targets": if kind == "publisher" { json!([
                {"platformId":"x", "accountId":"fixture", "label":"Fixture X", "icon":"X", "limit":280},
                {"platformId":"threads", "accountId":"fixture", "label":"Fixture Threads", "icon":"T"}
            ]) } else { json!([]) }
        })).unwrap()).unwrap();
        fs::write(
            directory.join("fixture.sh"),
            "cat > request.json\ncat response.json\n",
        )
        .unwrap();
        Self::response(&directory, result);
        self.ok(&["module", "link", directory.to_str().unwrap()]);
        directory
    }
    fn response(directory: &Path, result: Value) {
        fs::write(
            directory.join("response.json"),
            serde_json::to_vec(&json!({"ok":true,"result":result})).unwrap(),
        )
        .unwrap();
    }
    fn publisher(&self, result: Value) -> PathBuf {
        self.ok(&["module", "unlink", "zernio"]);
        let directory = self.module("fixture", "publisher", result);
        self.ok(&["target", "select", "fixture:x:fixture"]);
        directory
    }
}

#[test]
fn skill_help_and_parse_errors_do_not_open_state() {
    let h = Harness::new();
    let manual = h.ok(&["--skill"]);
    for name in [
        "run zernio draft",
        "receipt",
        "--replace",
        "outcome_unknown",
        "platformId",
    ] {
        assert!(manual.as_str().unwrap().contains(name), "missing {name}");
    }
    let help = h.ok(&["--help"]);
    for name in [
        "compose",
        "buffer",
        "run",
        "target",
        "module",
        "transform",
        "status",
        "receipt",
    ] {
        assert!(help.as_str().unwrap().contains(name));
    }
    assert_eq!(h.error(&["not-a-command"], 2)["code"], "usage");
    assert_eq!(
        h.error(
            &[
                "run",
                "fixture",
                "post",
                "--schedule",
                "later",
                "--clear-schedule"
            ],
            2
        )["code"],
        "usage"
    );
    assert!(!h.path().join("state").exists());
}

#[test]
fn local_draft_round_trip_and_json_errors_are_headless() {
    let h = Harness::new();
    assert!(h.ok(&["receipt"]).is_null());
    let original = h.ok(&["buffer", "show"]);
    assert_eq!(original["target"]["platformId"], "x");
    assert_eq!(original["target"]["accountId"], "default");
    let text = "literal ; $(touch should-not-exist) `echo x`\nsecond line";
    let saved = h.ok(&["buffer", "set", "--text", text]);
    assert_eq!(saved["text"], text);
    assert!(saved["revision"].as_u64().unwrap() > original["revision"].as_u64().unwrap());
    assert_eq!(h.ok(&["buffer", "show"]), saved);
    assert_eq!(h.error(&["buffer", "set"], 1)["code"], "operation_failed");
    assert_eq!(
        h.error(&["status", "missing"], 1)["code"],
        "operation_failed"
    );
    assert_eq!(h.ok(&["buffer", "reset"])["text"], "");
    assert!(!h.path().join("should-not-exist").exists());
}

#[test]
fn compose_refuses_nonempty_and_commits_replacement_before_failed_launch() {
    let h = Harness::new();
    h.ok(&["buffer", "set", "--text", "keep me"]);
    let before = h.ok(&["buffer", "show"]);
    let error = h.error(&["compose", "--text", "replacement"], 1);
    assert!(error["message"].as_str().unwrap().contains("nonempty"));
    assert_eq!(h.ok(&["buffer", "show"]), before);
    let error = h.error(&["compose", "--replace", "--text", "replacement"], 1);
    assert!(error["message"]
        .as_str()
        .unwrap()
        .contains("draft retained"));
    assert_eq!(h.ok(&["buffer", "show"])["text"], "replacement");
    let retained = h.ok(&["buffer", "show"]);
    h.error(&["compose"], 1);
    assert_eq!(h.ok(&["buffer", "show"]), retained);
    h.ok(&[
        "buffer",
        "set",
        "--text",
        "",
        "--schedule",
        "2037-04-12T09:00:00+02:00",
    ]);
    assert!(h.error(&["compose", "--text", "no"], 1)["message"]
        .as_str()
        .unwrap()
        .contains("nonempty"));
}

#[test]
fn targets_provider_draft_and_scheduled_post_use_only_fixture_protocol() {
    let h = Harness::new();
    let directory = h.publisher(json!({"status":"draft", "reference":"fixture-draft"}));
    let modules = h.ok(&["module", "list"]);
    assert_eq!(modules[0]["type"], "publisher");
    assert_eq!(modules[0]["targets"][0]["platformId"], "x");
    h.ok(&[
        "buffer",
        "set",
        "--text",
        "fixture text",
        "--schedule",
        "2037-04-12T09:00:00+02:00",
    ]);
    let selected = h.ok(&["target", "select", "threads"]);
    assert_eq!(selected["text"], "fixture text");
    assert_eq!(selected["target"]["platformId"], "threads");
    let listed = h.ok(&["target", "list"]);
    assert_eq!(listed["target"]["accountId"], "fixture");
    assert_eq!(h.ok(&["run", "fixture", "draft"])["status"], "draft");
    let request: Value =
        serde_json::from_slice(&fs::read(directory.join("request.json")).unwrap()).unwrap();
    assert_eq!(request["method"], "draft");
    assert_eq!(request["input"]["text"], "fixture text");
    assert_eq!(request["input"]["target"]["platformId"], "threads");
    assert_eq!(
        request["input"]["schedule"]["at"],
        "2037-04-12T09:00:00+02:00"
    );
    assert_eq!(h.ok(&["buffer", "show"])["text"], "fixture text");
    Harness::response(
        &directory,
        json!({"status":"scheduled","reference":"fixture-post","at":"2037-04-12T09:00:00+02:00"}),
    );
    let receipt = h.ok(&["run", "fixture", "post"]);
    assert_eq!(receipt["status"], "scheduled");
    assert_eq!(h.ok(&["receipt"]), receipt);
    assert_eq!(h.ok(&["buffer", "show"])["text"], "");
    let request: Value =
        serde_json::from_slice(&fs::read(directory.join("request.json")).unwrap()).unwrap();
    assert_eq!(request["method"], "post");
    h.ok(&["module", "unlink", "fixture"]);
    h.ok(&["buffer", "set", "--text", "survives missing publisher"]);
    h.error(&["run", "fixture", "post"], 1);
    assert_eq!(
        h.ok(&["buffer", "show"])["text"],
        "survives missing publisher"
    );
}

#[test]
fn images_are_managed_copies_and_reset_never_deletes_originals() {
    let h = Harness::new();
    // A 1x1 PNG fixture; no image executable or network is needed.
    let png = [
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6,
        0, 0, 0, 31, 21, 196, 137, 0, 0, 0, 13, 73, 68, 65, 84, 8, 215, 99, 248, 207, 192, 240, 31,
        0, 5, 0, 1, 255, 137, 153, 61, 29, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
    ];
    let original = h.path().join("original image ; literal.png");
    fs::write(&original, png).unwrap();
    let draft = h.ok(&["buffer", "set", "--image", original.to_str().unwrap()]);
    assert_eq!(draft["media"][0]["mime"], "image/png");
    let copy = PathBuf::from(draft["media"][0]["path"].as_str().unwrap());
    assert_ne!(copy, original);
    assert_eq!(fs::read(&copy).unwrap(), png);
    assert!(
        h.error(&["compose", "--text", "no overwrite"], 1)["message"]
            .as_str()
            .unwrap()
            .contains("nonempty")
    );
    h.ok(&["buffer", "set", "--clear-images"]);
    assert!(h.ok(&["buffer", "show"])["media"]
        .as_array()
        .unwrap()
        .is_empty());
    h.ok(&["buffer", "set", "--image", original.to_str().unwrap()]);
    h.ok(&["buffer", "reset"]);
    assert_eq!(fs::read(original).unwrap(), png);
}

#[test]
fn custom_action_checks_routing_before_changing_buffer() {
    let h = Harness::new();
    let dir = h.module(
        "jobs",
        "publisher",
        json!({"status":"completed","reference":"job-1"}),
    );
    let before = h.ok(&["buffer", "show"]);
    for args in [
        vec!["run", "jobs", "spawn", "--text", "ambiguous"],
        vec!["run", "jobs", "nope", "--text", "bad"],
        vec!["run", "jobs", "spawn", "--target", "zernio:x:default"],
        vec![
            "run",
            "jobs",
            "spawn",
            "--target",
            "threads",
            "--schedule",
            "2099-01-01T00:00:00Z",
        ],
    ] {
        h.error(&args, 1);
        assert_eq!(h.ok(&["buffer", "show"]), before);
        assert!(!dir.join("request.json").exists());
    }
    assert_eq!(
        h.ok(&[
            "run",
            "jobs",
            "spawn",
            "--target",
            "threads",
            "--text",
            "local task"
        ])["status"],
        "completed"
    );
    assert_eq!(h.ok(&["buffer", "show"])["text"], "local task");
    let request: Value =
        serde_json::from_slice(&fs::read(dir.join("request.json")).unwrap()).unwrap();
    assert_eq!(request["method"], "spawn");
}

#[test]
fn provider_errors_preserve_draft_and_confirmed_publication_clears_it() {
    let h = Harness::new();
    let directory =
        h.publisher(json!({"status":"published", "url":"https://fixture.invalid/post/1"}));
    h.ok(&["buffer", "set", "--text", "local fixture only"]);
    fs::write(
        directory.join("response.json"),
        r#"{"ok":false,"error":{"code":"rejected","message":"fixture refusal"}}"#,
    )
    .unwrap();
    let error = h.error(&["run", "fixture", "post"], 1);
    assert_eq!(error["code"], "operation_failed");
    assert!(error["message"]
        .as_str()
        .unwrap()
        .contains("fixture refusal"));
    assert_eq!(h.ok(&["buffer", "show"])["text"], "local fixture only");
    Harness::response(
        &directory,
        json!({"status":"published", "url":"https://fixture.invalid/post/1"}),
    );
    assert_eq!(h.ok(&["run", "fixture", "post"])["status"], "published");
    assert_eq!(h.ok(&["receipt"])["url"], "https://fixture.invalid/post/1");
    assert_eq!(h.ok(&["buffer", "show"])["text"], "");
}

#[test]
fn accepted_and_uncertain_results_preserve_draft_and_block_blind_retries() {
    for uncertain in [false, true] {
        let h = Harness::new();
        let directory = h.publisher(json!({"status":"accepted", "reference":"pending"}));
        h.ok(&["buffer", "set", "--text", "must survive"]);
        if uncertain {
            fs::write(directory.join("response.json"), "not valid JSON").unwrap();
            assert_eq!(
                h.error(&["run", "fixture", "post"], 1)["code"],
                "outcome_unknown"
            );
        } else {
            assert_eq!(h.ok(&["run", "fixture", "post"])["status"], "accepted");
            assert_eq!(h.ok(&["receipt"])["reference"], "pending");
        }
        assert_eq!(h.ok(&["buffer", "show"])["text"], "must survive");
        assert_eq!(
            h.error(&["run", "fixture", "post"], 1)["code"],
            "outcome_unknown"
        );
    }
}

#[test]
fn transforms_preview_then_explicitly_apply_and_status_never_saves() {
    let h = Harness::new();
    h.module("rewrite", "transform", json!({"text":"rewritten"}));
    h.module(
        "counter",
        "status",
        json!([{"text":"4 / 280", "tone":"normal"}]),
    );
    h.ok(&["buffer", "set", "--text", "seed"]);
    let before = h.ok(&["buffer", "show"]);
    let preview = h.ok(&["transform", "rewrite"]);
    assert_eq!(preview["applied"], false);
    assert_eq!(preview["draft"]["text"], "rewritten");
    assert_eq!(h.ok(&["buffer", "show"]), before);
    assert_eq!(h.ok(&["status", "counter"])[0]["text"], "4 / 280");
    assert_eq!(h.ok(&["buffer", "show"]), before);
    assert_eq!(h.ok(&["transform", "rewrite", "--apply"])["applied"], true);
    assert_eq!(h.ok(&["buffer", "show"])["text"], "rewritten");
}

#[cfg(unix)]
#[test]
fn compose_and_toggle_reuse_the_same_window_and_restore_pin() {
    use std::os::unix::fs::PermissionsExt;
    let h = Harness::new();
    let bin = h.path().join("bin");
    fs::create_dir(&bin).unwrap();
    let shell = std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|p| p.join("sh"))
        .find(|p| p.is_file())
        .unwrap();
    for (name, script) in [
        (
            "hyprctl",
            r#"if [ "$1" = '-j' ]; then
  if [ ! -f "$QP_TEST_WINDOW" ]; then printf '[]'; exit 0; fi
  workspace=2
  pinned=false
  [ ! -f "$QP_TEST_WINDOW.parked" ] || workspace=special:quickpost-hidden
  [ ! -f "$QP_TEST_WINDOW.pinned" ] || pinned=true
  printf '[{"class":"quickpost","address":"0x123","workspace":{"name":"%s"},"pinned":%s}]' "$workspace" "$pinned"
else
  printf '%s\n' "$@" >> "$QP_TEST_FOCUS"
  case "$2" in
    *'action = "disable"'*) rm -f "$QP_TEST_WINDOW.pinned";;
    *'action = "enable"'*) touch "$QP_TEST_WINDOW.pinned";;
    *'workspace = "special:quickpost-hidden"'*)
      [ ! -f "$QP_TEST_WINDOW.pinned" ] || exit 1
      touch "$QP_TEST_WINDOW.parked";;
    *'monitor = "current"'*) rm -f "$QP_TEST_WINDOW.parked";;
    *'hl.dsp.focus'*)
      [ -f "$QP_TEST_WINDOW.pinned" ] && [ ! -f "$QP_TEST_WINDOW.parked" ] || exit 1;;
    *) exit 1;;
  esac
  printf 'ok\n'
fi
"#,
        ),
        (
            "quickpost-ui",
            "printf 'launch\\n' >> \"$QP_TEST_LAUNCH\"\n: > \"$QP_TEST_WINDOW\"\n",
        ),
    ] {
        let path = bin.join(name);
        fs::write(&path, format!("#!{}\n{script}", shell.display())).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let path = std::env::join_paths(
        std::iter::once(bin).chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
    )
    .unwrap();
    let run = |args: &[&str]| {
        let output = h
            .command()
            .args(args)
            .arg("--json")
            .env("PATH", &path)
            .env("HYPRLAND_INSTANCE_SIGNATURE", "fixture-not-a-real-session")
            .env("QP_TEST_WINDOW", h.path().join("window"))
            .env("QP_TEST_FOCUS", h.path().join("focus"))
            .env("QP_TEST_LAUNCH", h.path().join("launch"))
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice::<Value>(&output.stdout).unwrap()["result"].clone()
    };
    assert_eq!(
        run(&["compose", "--text", "saved before launch"])["action"],
        "launched"
    );
    assert_eq!(run(&["compose"])["action"], "focused");
    assert_eq!(run(&["toggle"])["action"], "hidden");
    assert!(h.path().join("window.parked").exists());
    assert_eq!(run(&["toggle"])["action"], "shown");
    assert!(h.path().join("window.pinned").exists());
    assert_eq!(run(&["hide"])["action"], "hidden");
    assert_eq!(run(&["compose"])["action"], "shown");
    assert_eq!(
        fs::read_to_string(h.path().join("launch")).unwrap(),
        "launch\n"
    );
    let focus = fs::read_to_string(h.path().join("focus")).unwrap();
    assert!(focus.contains("address:0x123"));
    assert!(!focus.contains("saved before launch"));
    assert_eq!(h.ok(&["buffer", "show"])["text"], "saved before launch");
}
