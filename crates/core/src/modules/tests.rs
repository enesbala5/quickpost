use super::*;
use crate::modules::Uncertain;

fn module(dir: &Path, id: &str, kind: &str) {
    fs::create_dir_all(dir).unwrap();
    fs::write(dir.join("quickpost.json"), serde_json::to_vec(&json!({
            "version": 1, "id": id, "type": kind, "command": ["node", "index.mjs"],
            "methods": if kind == "publisher" { json!([{"id":"post","label":"Post"}]) } else { json!([]) },
            "targets": [{"platformId":"x", "accountId":"default", "label":"X", "accountLabel":"@example", "icon":"X", "limit":280}]
        })).unwrap()).unwrap();
}

#[test]
fn default_unlink_persists_and_paths_are_canonical() {
    let temp = tempfile::tempdir().unwrap();
    let config = temp.path().join("config");
    let registry = Registry::open(&config).unwrap();
    assert_eq!(registry.list().unwrap()[0].id, "zernio");
    registry.unlink("zernio").unwrap();
    assert!(Registry::open(&config).unwrap().list().unwrap().is_empty());
    let dir = temp.path().join("example");
    module(&dir, "example", "publisher");
    registry.link(&dir.join(".")).unwrap();
    assert_eq!(
        registry.load().unwrap().links[0].path,
        fs::canonicalize(&dir).unwrap()
    );
    let linked = Registry::open(&config).unwrap().list().unwrap();
    assert_eq!(linked[0].id, "example");
    assert_eq!(
        linked[0].targets[0].account_label.as_deref(),
        Some("@example")
    );
}

#[test]
fn declared_publisher_methods_control_dispatch() {
    let temp = tempfile::tempdir().unwrap();
    let registry = Registry::open(&temp.path().join("config")).unwrap();
    let dir = temp.path().join("example");
    module(&dir, "example", "publisher");

    let path = dir.join("quickpost.json");
    let mut manifest: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    manifest["command"] = json!([
        "sh",
        "-c",
        "printf '%s' '{\"ok\":true,\"result\":{\"status\":\"published\"}}'"
    ]);
    manifest["methods"] = json!([{"id":"post","label":"Post"}]);
    fs::write(&path, serde_json::to_vec(&manifest).unwrap()).unwrap();

    let linked = registry.link(&dir).unwrap();
    assert!(!linked.supports_publisher_method("draft"));
    assert!(linked.supports_publisher_method("post"));
    let input = PostInput::from(&crate::Draft::default());
    let error = registry.invoke("example", "draft", &input).unwrap_err();
    assert_eq!(
        error.to_string(),
        "publisher example does not support draft"
    );
    let result = registry.invoke("example", "post", &input).unwrap();
    assert_eq!(result["status"], "published");

    for methods in [None, Some(json!([]))] {
        manifest.as_object_mut().unwrap().remove("methods");
        if let Some(value) = methods {
            manifest["methods"] = value;
        }
        fs::write(&path, serde_json::to_vec(&manifest).unwrap()).unwrap();
        let module = registry.link(&dir).unwrap();
        assert!(module.methods.is_empty());
        assert!(registry.invoke("example", "post", &input).is_err());
    }
    for (methods, ids) in [
        (json!(["post"]), vec!["post"]),
        (json!(["draft", "post"]), vec!["post", "draft"]),
    ] {
        manifest["methods"] = methods;
        fs::write(&path, serde_json::to_vec(&manifest).unwrap()).unwrap();
        // Upgrade an already-linked module without rewriting its manifest.
        let modules = registry.list().unwrap();
        let loaded = modules
            .iter()
            .find(|module| module.id == "example")
            .unwrap();
        assert_eq!(
            loaded
                .methods
                .iter()
                .map(|m| m.id.as_str())
                .collect::<Vec<_>>(),
            ids
        );
        assert_eq!(loaded.methods[0].label, "Post");
        assert!(!loaded.methods[0].schedule);
        assert_eq!(
            registry.invoke("example", "post", &input).unwrap()["status"],
            "published"
        );
    }
    for invalid in [
        json!([{"id":"status","label":"Status"}]),
        json!([{"id":"x","label":"A"},{"id":"x","label":"B"}]),
        json!(["save"]),
        json!(["post", "post"]),
        json!(["post", {"id":"draft","label":"Draft"}]),
    ] {
        manifest["methods"] = invalid;
        fs::write(&path, serde_json::to_vec(&manifest).unwrap()).unwrap();
        assert!(registry.link(&dir).is_err());
    }
}

#[test]
fn managed_builtin_upgrade_repair_and_external_links() {
    let temp = tempfile::tempdir().unwrap();
    let config = temp.path().join("config");
    let registry = Registry::open(&config).unwrap();
    let current = registry.load().unwrap().links.remove(0).path;
    assert_eq!(fs::read(current.join("index.mjs")).unwrap(), ZERNIO_SCRIPT);

    // An installed legacy bundle is upgraded without invoking old code.
    let legacy = config.join("modules/builtin-zernio");
    module(&legacy, "zernio", "publisher");
    fs::write(legacy.join("index.mjs"), b"old installed code").unwrap();
    registry
        .save(&State {
            version: 1,
            links: vec![Link {
                id: "zernio".into(),
                env_file: None,
                path: fs::canonicalize(&legacy).unwrap(),
            }],
        })
        .unwrap();
    let upgraded = Registry::open(&config).unwrap();
    assert_eq!(upgraded.load().unwrap().links[0].path, current);
    assert_eq!(
        fs::read(legacy.join("index.mjs")).unwrap(),
        b"old installed code"
    );

    // An older versioned installation is also migrated and retained.
    let old_version = config.join("modules/bundled-zernio/old-version");
    module(&old_version, "zernio", "publisher");
    registry
        .save(&State {
            version: 1,
            links: vec![Link {
                id: "zernio".into(),
                env_file: None,
                path: fs::canonicalize(&old_version).unwrap(),
            }],
        })
        .unwrap();
    assert_eq!(
        Registry::open(&config).unwrap().load().unwrap().links[0].path,
        current
    );
    assert!(old_version.exists());

    // Missing/corrupt managed files are repaired on open, not from cwd.
    fs::remove_file(current.join("quickpost.json")).unwrap();
    fs::write(
        current.join("index.mjs"),
        vec![b'x'; ZERNIO_SCRIPT.len() + 1],
    )
    .unwrap();
    Registry::open(&config).unwrap();
    assert_eq!(
        fs::read(current.join("quickpost.json")).unwrap(),
        ZERNIO_MANIFEST
    );
    assert_eq!(fs::read(current.join("index.mjs")).unwrap(), ZERNIO_SCRIPT);

    // Explicit external replacements and unlink choices survive upgrades.
    let external = temp.path().join("external");
    module(&external, "zernio", "publisher");
    registry.link(&external).unwrap();
    assert_eq!(
        Registry::open(&config).unwrap().load().unwrap().links[0].path,
        fs::canonicalize(&external).unwrap()
    );
    registry.unlink("zernio").unwrap();
    fs::remove_dir_all(&current).unwrap();
    assert!(Registry::open(&config).unwrap().list().unwrap().is_empty());
    assert!(!current.exists());
}

#[cfg(unix)]
#[test]
fn managed_adapter_shadows_mutable_link_and_receives_runtime_env() {
    use std::os::unix::fs::PermissionsExt;
    let temp = tempfile::tempdir().unwrap();
    let config = temp.path().join("config");
    let registry = Registry::open(&config).unwrap();
    let mutable = temp.path().join("original");
    let managed = temp.path().join("declarative");
    for path in [&mutable, &managed] {
        module(path, "example", "publisher");
    }
    registry.link(&mutable).unwrap();
    let previous = fs::read(config.join("modules.json")).unwrap();
    let file = temp.path().join("private.env");
    fs::write(&file, "QUICKPOST_TEST_SCOPE=fixture\n").unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    let manifest = managed.join("quickpost.json");
    let mut value: Value = serde_json::from_slice(&fs::read(&manifest).unwrap()).unwrap();
    // A declarative overlay can still point at a package built for the old host.
    value["methods"] = json!(["post"]);
    value["command"] = json!([
        "sh",
        "-c",
        r#"cat >/dev/null; test "$QUICKPOST_TEST_SCOPE" = fixture && printf '%s' '{"ok":true,"result":{"status":"published"}}'"#
    ]);
    fs::write(manifest, serde_json::to_vec(&value).unwrap()).unwrap();
    let overlay = config.join("managed-modules.json");
    fs::write(
        &overlay,
        serde_json::to_vec(&json!({
            "version": 1, "links": [{"id":"example", "path":managed, "env_file":file}]
        }))
        .unwrap(),
    )
    .unwrap();
    let registry = Registry::open(&config).unwrap();
    assert!(registry.link(&mutable).is_err());
    assert!(registry.unlink("example").is_err());
    let result = registry
        .invoke(
            "example",
            "post",
            &PostInput::from(&crate::Draft::default()),
        )
        .unwrap();
    assert_eq!(result["status"], "published");
    assert_eq!(fs::read(config.join("modules.json")).unwrap(), previous);
    fs::remove_file(overlay).unwrap();
    assert_eq!(
        registry
            .load()
            .unwrap()
            .links
            .iter()
            .find(|l| l.id == "example")
            .unwrap()
            .path,
        mutable
    );
}

#[test]
fn corrupt_registry_is_not_reinitialized() {
    let temp = tempfile::tempdir().unwrap();
    fs::write(temp.path().join("modules.json"), b"bad").unwrap();
    assert!(Registry::open(temp.path()).is_err());
    assert_eq!(fs::read(temp.path().join("modules.json")).unwrap(), b"bad");
}

#[test]
fn links_replace_by_id_and_identity_changes_fail() {
    let temp = tempfile::tempdir().unwrap();
    let registry = Registry::open(&temp.path().join("config")).unwrap();
    registry.unlink("zernio").unwrap();
    let a = temp.path().join("a");
    let b = temp.path().join("b");
    module(&a, "same", "status");
    module(&b, "same", "status");
    registry.link(&a).unwrap();
    registry.link(&b).unwrap();
    assert_eq!(registry.list().unwrap().len(), 1);
    assert_eq!(
        registry.load().unwrap().links[0].path,
        fs::canonicalize(&b).unwrap()
    );
    module(&b, "changed", "status");
    assert!(registry.list().is_err());
    registry.unlink("same").unwrap();
}

#[test]
fn manifest_validation_and_dispatch() {
    let temp = tempfile::tempdir().unwrap();
    module(temp.path(), "../invalid", "publisher");
    assert!(read_manifest(temp.path()).is_err());
    module(temp.path(), "valid", "unknown");
    assert!(read_manifest(temp.path()).is_err());
    module(temp.path(), "valid", "publisher");
    let path = temp.path().join("quickpost.json");
    let mut value: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    value["targets"] = json!([]);
    fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
    assert!(read_manifest(temp.path()).is_err());
    assert!(validate_dispatch("publisher", "post").is_ok());
    assert!(validate_dispatch("publisher", "transform").is_err());
    assert!(validate_dispatch("status", "post").is_err());
    assert!(validate_dispatch("transform", "transform").is_ok());
    module(temp.path(), "valid", "publisher");
    let mut value: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    for key in ["platformId", "accountId"] {
        let original = value["targets"][0][key].clone();
        value["targets"][0][key] = json!("invalid:selector");
        fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
        assert!(read_manifest(temp.path()).is_err());
        value["targets"][0][key] = original;
    }
}

#[test]
fn typed_responses_and_redacted_errors() {
    assert!(decode_response("publisher", br#"{"ok":true,"result":{"status":"scheduled","reference":"r","at":"2026-12-03T12:30:00+01:00"}}"#).is_ok());
    for at in [
        "2026-12-03T12:30:00",
        "2026-02-30T12:30:00Z",
        "2026-12-03T25:30:00Z",
    ] {
        let bytes = serde_json::to_vec(
            &json!({"ok":true,"result":{"status":"scheduled","reference":"r","at":at}}),
        )
        .unwrap();
        assert!(decode_response("publisher", &bytes).is_err());
    }
    assert!(
        decode_response(
            "publisher",
            br#"{"ok":true,"result":{"status":"scheduled","at":"2026-12-03T12:30:00Z"}}"#
        )
        .is_err()
    );
    assert!(decode_response("transform", br#"{"ok":true,"result":{"text":"new","media":[{"path":"/tmp/a","mime":"image/png"}]}}"#).is_ok());
    assert!(
        decode_response(
            "status",
            br#"{"ok":true,"result":[{"text":"ready","tone":"muted"}]}"#
        )
        .is_ok()
    );
    assert!(decode_response("status", br#"{"ok":true,"result":{"text":"bad"}}"#).is_err());
    assert!(decode_response("transform", b"{} {}").is_err());
    let error = decode_response("status", br#"{"ok":false,"error":{"code":"missing_configuration","message":"Set the publisher API key."}}"#).unwrap_err().to_string();
    assert_eq!(
        error,
        "module error [missing_configuration]: Set the publisher API key."
    );
    let safe = decode_response("status", &serde_json::to_vec(&json!({"ok":false,"error":{"code":"missing_config\n\u{1b}","message":format!("Set ZERNIO_API_KEY.\n\u{1b}{}", "x".repeat(500))}})).unwrap()).unwrap_err().to_string();
    assert!(!safe.chars().any(char::is_control));
    assert!(safe.len() < 300);
    assert!(safe.contains("Set ZERNIO_API_KEY"));
    assert!(
        decode_response(
            "publisher",
            br#"{"ok":true,"result":{"status":"accepted"}}"#
        )
        .is_ok()
    );
    assert!(
        decode_response(
            "publisher",
            br#"{"ok":true,"result":{"status":"rejected"}}"#
        )
        .unwrap_err()
        .is::<Uncertain>()
    );
    assert!(
        !decode_response(
            "publisher",
            br#"{"ok":false,"error":{"code":"rejected","message":"Provider rejected the post."}}"#
        )
        .unwrap_err()
        .is::<Uncertain>()
    );
    assert!(
        !decode_response(
            "status",
            br#"{"ok":false,"error":{"code":"invalid_input","message":"private"}}"#
        )
        .unwrap_err()
        .is::<Uncertain>()
    );
    for code in ["unknown", "outcome_unknown"] {
        let bytes =
            serde_json::to_vec(&json!({"ok":false,"error":{"code":code,"message":"private"}}))
                .unwrap();
        assert!(
            decode_response("publisher", &bytes)
                .unwrap_err()
                .is::<Uncertain>()
        );
    }
    assert!(
        decode_response("publisher", b"not JSON")
            .unwrap_err()
            .is::<Uncertain>()
    );
}

#[cfg(unix)]
#[test]
fn invoke_round_trip_and_reject_before_spawn() {
    let temp = tempfile::tempdir().unwrap();
    let registry = Registry::open(&temp.path().join("config")).unwrap();
    let dir = temp.path().join("publisher");
    module(&dir, "example", "publisher");
    let path = dir.join("quickpost.json");
    let mut manifest: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    manifest["command"] = json!(["/bin/sh", "run.sh"]);
    fs::write(path, serde_json::to_vec(&manifest).unwrap()).unwrap();
    fs::write(dir.join("run.sh"), "cat > request.json; printf '%s' '{\"ok\":true,\"result\":{\"status\":\"published\",\"reference\":\"test\"}}'").unwrap();
    registry.link(&dir).unwrap();
    let input: PostInput = serde_json::from_value(json!({
        "requestId":"test-request", "target":{"platformId":"x","accountId":"default"},
        "text":"private draft", "media":[]
    }))
    .unwrap();
    assert!(registry.invoke("example", "status", &input).is_err());
    assert!(!dir.join("request.json").exists());
    let mut invalid: Value = serde_json::to_value(&input).unwrap();
    invalid["target"]["accountId"] = json!("not-declared");
    assert!(
        registry
            .invoke("example", "post", &serde_json::from_value(invalid).unwrap())
            .is_err()
    );
    assert!(!dir.join("request.json").exists());
    assert_eq!(
        registry.invoke("example", "post", &input).unwrap()["status"],
        "published"
    );
    let request: Value =
        serde_json::from_slice(&fs::read(dir.join("request.json")).unwrap()).unwrap();
    assert_eq!(request["version"], 1);
    assert_eq!(request["method"], "post");
    assert_eq!(request["input"]["requestId"], "test-request");
    assert_eq!(request["input"]["text"], "private draft");
    fs::write(dir.join("run.sh"), "cat >/dev/null; printf not-json").unwrap();
    assert!(
        registry
            .invoke("example", "post", &input)
            .unwrap_err()
            .is::<Uncertain>()
    );
    fs::write(dir.join("run.sh"), "cat >/dev/null; exit 7").unwrap();
    assert!(
        registry
            .invoke("example", "post", &input)
            .unwrap_err()
            .is::<Uncertain>()
    );
}

#[cfg(unix)]
#[test]
fn runner_literal_arguments_cwd_and_eof() {
    let temp = tempfile::tempdir().unwrap();
    let command = vec![
        "/bin/sh".into(),
        "-c".into(),
        "cat > request; printf '%s' \"$1\"".into(),
        "module".into(),
        "literal; $(false)".into(),
    ];
    let result = run(
        temp.path(),
        &command,
        b"request bytes",
        Duration::from_secs(2),
        None,
    )
    .unwrap();
    assert_eq!(result, b"literal; $(false)");
    assert_eq!(
        fs::read(temp.path().join("request")).unwrap(),
        b"request bytes"
    );
}

#[cfg(unix)]
#[test]
fn runner_bounds_runtime_output_and_duplex_io() {
    let temp = tempfile::tempdir().unwrap();
    let shell = |script: &str| vec!["/bin/sh".into(), "-c".into(), script.into()];
    let start = std::time::Instant::now();
    assert!(
        run(
            temp.path(),
            &shell("sleep 10"),
            b"x",
            Duration::from_millis(80),
            None,
        )
        .is_err()
    );
    assert!(start.elapsed() < Duration::from_secs(2));
    assert!(
        run(
            temp.path(),
            &shell("yes x"),
            b"x",
            Duration::from_secs(2),
            None
        )
        .unwrap_err()
        .to_string()
        .contains("size limit")
    );
    assert!(
        run(
            temp.path(),
            &shell("yes x >&2"),
            b"x",
            Duration::from_secs(2),
            None,
        )
        .unwrap_err()
        .to_string()
        .contains("size limit")
    );
    let script = "head -c 131072 /dev/zero; cat >/dev/null";
    let result = run(
        temp.path(),
        &shell(script),
        &vec![b'x'; 262144],
        Duration::from_secs(2),
        None,
    )
    .unwrap();
    assert_eq!(result.len(), 131072);
    assert!(
        run(
            temp.path(),
            &shell("exit 7"),
            b"x",
            Duration::from_secs(2),
            None
        )
        .is_err()
    );
    // An inherited pipe held by a background child cannot hang the host.
    assert!(
        run(
            temp.path(),
            &shell("sleep 10 & exit 0"),
            b"x",
            Duration::from_millis(80),
            None,
        )
        .is_err()
    );
}
