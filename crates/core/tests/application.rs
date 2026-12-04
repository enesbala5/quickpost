use quickpost_core::{App, Schedule, paste_path};
use std::{fs, path::PathBuf};
use tempfile::tempdir;

fn example(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples")
        .join(name)
}
fn scheduled() -> Schedule {
    Schedule {
        at: "2099-01-02T10:00:00Z".into(),
    }
}

#[test]
fn independent_clients_share_persistence_and_reject_stale_writes() -> anyhow::Result<()> {
    let temp = tempdir()?;
    let first = App::at(temp.path())?;
    let second = App::at(temp.path())?;
    let stale = second.snapshot()?;
    let mut draft = first.snapshot()?;
    draft.text = "shared draft".into();
    draft.schedule = Some(scheduled());
    let saved = first.save(draft)?;
    assert_eq!(second.snapshot()?, saved);
    assert_eq!(App::at(temp.path())?.snapshot()?, saved);
    assert!(second.save(stale.clone()).is_err());
    assert!(second.reset(stale.revision).is_err());
    assert_eq!(first.snapshot()?, saved);
    Ok(())
}

#[test]
fn linked_examples_draft_schedule_publish_transform_status_and_switch_targets() -> anyhow::Result<()>
{
    let temp = tempdir()?;
    let app = App::at(temp.path())?;
    let publisher = app.link(&example("local-publisher"))?;
    let transform = app.link(&example("trim-text"))?;
    let status = app.link(&example("char-count"))?;
    let mut draft = app.snapshot()?;
    app.select(&mut draft, &format!("{}:x:default", publisher.id))?;
    draft.text = "  hello  ".into();
    draft.schedule = Some(scheduled());
    let draft = app.save(draft)?;
    let preview = app.transform(&transform.id, &draft)?;
    assert_eq!(preview.text, "hello");
    assert_eq!(preview.schedule, draft.schedule);
    assert_eq!(app.snapshot()?, draft, "transform must be preview-only");
    let footer = app.status(&status.id, &draft)?;
    assert_eq!(footer[0].text, "9/280 characters");
    let receipt = app.submit(draft.revision, "draft")?;
    assert_eq!(receipt.status, "draft");
    assert_eq!(
        app.snapshot()?,
        draft,
        "remote draft must not clear or enqueue"
    );
    assert_eq!(app.last_receipt()?, Some(receipt));
    let receipt = app.submit(draft.revision, "post")?;
    assert_eq!(receipt.status, "scheduled");
    assert_eq!(receipt.at.as_deref(), Some(scheduled().at.as_str()));
    assert!(receipt.reference.is_some());
    let mut next = app.snapshot()?;
    assert!(next.is_empty());
    assert!(next.revision > draft.revision);
    assert_eq!(next.publisher, publisher.id);
    app.select(&mut next, &format!("{}:threads:default", publisher.id))?;
    next.text = "post now".into();
    let next = app.save(next)?;
    assert_eq!(app.status(&status.id, &next)?[0].text, "8/500 characters");
    let receipt = app.submit(next.revision, "post")?;
    assert_eq!(receipt.status, "published");
    assert!(receipt.url.as_deref().unwrap().contains("/threads/"));
    assert!(app.snapshot()?.is_empty());
    assert_eq!(app.snapshot()?.target, next.target);
    app.unlink(&publisher.id)?;
    assert!(!app.modules()?.iter().any(|m| m.id == publisher.id));
    Ok(())
}

#[test]
fn accepted_and_unknown_outcomes_preserve_draft_and_guard_retry() -> anyhow::Result<()> {
    for (name, response) in [
        (
            "accepted",
            r#"{"ok":true,"result":{"status":"accepted","reference":"pending"}}"#,
        ),
        ("unknown", r#"{"ok":true,"result":{"status":"unexpected"}}"#),
    ] {
        let temp = tempdir()?;
        let module = temp.path().join("module");
        fs::create_dir(&module)?;
        fs::write(
            module.join("quickpost.json"),
            serde_json::to_vec(&serde_json::json!({
                "version":1,"id":name,"type":"publisher","methods":[{"id":"post","label":"Post"}],"command":["node","index.mjs"],
                "targets":[{"platformId":"x","accountId":"default","label":"X"}]
            }))?,
        )?;
        fs::write(
            module.join("index.mjs"),
            format!(
                "import fs from 'node:fs'; fs.readFileSync(0); fs.appendFileSync('calls','x'); console.log({response:?});"
            ),
        )?;
        let app = App::at(temp.path())?;
        app.link(&module)?;
        let mut draft = app.snapshot()?;
        app.select(&mut draft, &format!("{name}:x:default"))?;
        draft.text = "do not duplicate".into();
        let draft = app.save(draft)?;
        let result = app.submit(draft.revision, "post");
        if name == "accepted" {
            assert_eq!(result?.status, "accepted");
        } else {
            assert!(result.is_err());
        }
        assert_eq!(app.snapshot()?, draft);
        // A second host instance must also honor the persisted ambiguity guard.
        let error = App::at(temp.path())?
            .submit(draft.revision, "post")
            .unwrap_err();
        assert!(
            error.to_string().contains("pending or unknown"),
            "{error:#}"
        );
        assert_eq!(fs::read_to_string(module.join("calls"))?, "x");
    }
    Ok(())
}

#[test]
fn managed_media_reset_preserves_original_and_paste_accepts_spaces() -> anyhow::Result<()> {
    let temp = tempdir()?;
    let original = temp.path().join("original image with spaces.png");
    image::RgbImage::new(1, 1).save(&original)?;
    let bytes = fs::read(&original)?;
    let canonical = original.canonicalize()?;
    assert_eq!(
        paste_path(original.to_str().unwrap()),
        Some(canonical.clone())
    );
    assert_eq!(
        paste_path(&format!("\"{}\"", original.display())),
        Some(canonical.clone())
    );
    assert_eq!(
        paste_path(url::Url::from_file_path(&original).unwrap().as_str()),
        Some(canonical)
    );
    assert_eq!(paste_path("https://example.invalid/image.png"), None);
    let app = App::at(temp.path())?;
    let imported = app.import_image(&original)?;
    assert_ne!(imported.path, original);
    let mut draft = app.snapshot()?;
    draft.media.push(imported.clone());
    let draft = app.save(draft)?;
    assert!(imported.path.exists());
    assert!(app.reset(draft.revision)?.is_empty());
    assert!(!imported.path.exists());
    assert_eq!(fs::read(original)?, bytes);
    Ok(())
}

#[test]
fn simultaneous_submit_across_clients_invokes_publisher_once() -> anyhow::Result<()> {
    use std::{
        thread,
        time::{Duration, Instant},
    };
    let temp = tempdir()?;
    let module = temp.path().join("slow-publisher");
    fs::create_dir(&module)?;
    fs::write(
        module.join("quickpost.json"),
        serde_json::to_vec(&serde_json::json!({
            "version":1,"id":"slow","type":"publisher","methods":[{"id":"post","label":"Post"}],"command":["node","index.mjs"],
            "targets":[{"platformId":"x","accountId":"default","label":"X"}]
        }))?,
    )?;
    // File handshake holds the first invocation open until the competing submit finishes.
    fs::write(
        module.join("index.mjs"),
        r#"
import fs from 'node:fs';
fs.readFileSync(0);
fs.appendFileSync('calls', 'x');
const deadline = Date.now() + 10000;
while (!fs.existsSync('release')) {
  if (Date.now() > deadline) process.exit(1);
  await new Promise(resolve => setTimeout(resolve, 10));
}
console.log(JSON.stringify({ok:true,result:{status:'published',reference:'one'}}));
"#,
    )?;
    let first = App::at(temp.path())?;
    first.link(&module)?;
    let second = App::at(temp.path())?;
    let mut draft = first.snapshot()?;
    first.select(&mut draft, "slow:x:default")?;
    draft.text = "exactly once".into();
    let revision = first.save(draft)?.revision;
    let worker = thread::spawn(move || first.submit(revision, "post"));
    let deadline = Instant::now() + Duration::from_secs(5);
    while !module.join("calls").exists() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
    let started = module.join("calls").exists();
    let duplicate = second.submit(revision, "post");
    // Always release and join, even if an assertion below fails.
    fs::write(module.join("release"), "go")?;
    let receipt = worker.join().expect("submit thread panicked")?;
    assert!(started, "publisher did not reach handshake before deadline");
    assert!(duplicate.unwrap_err().to_string().contains("busy"));
    assert_eq!(receipt.status, "published");
    assert_eq!(fs::read_to_string(module.join("calls"))?, "x");
    assert!(second.snapshot()?.is_empty());
    Ok(())
}

#[test]
fn external_media_transform_is_preview_until_apply_and_preserves_original() -> anyhow::Result<()> {
    let temp = tempdir()?;
    let original = temp.path().join("external original.png");
    image::RgbImage::new(2, 1).save(&original)?;
    let original_bytes = fs::read(&original)?;
    let module = temp.path().join("media-transform");
    fs::create_dir(&module)?;
    fs::write(
        module.join("quickpost.json"),
        serde_json::to_vec(&serde_json::json!({
            "version":1,"id":"external-media","type":"transform","command":["node","index.mjs"]
        }))?,
    )?;
    let response = serde_json::json!({"ok":true,"result":{
        "text":"transformed","media":[{"path":original,"mime":"image/png"}]
    }});
    fs::write(
        module.join("index.mjs"),
        format!(
            "import fs from 'node:fs'; fs.readFileSync(0); console.log({:?});",
            response.to_string()
        ),
    )?;
    let app = App::at(temp.path())?;
    app.link(&module)?;
    let mut draft = app.snapshot()?;
    draft.text = "before".into();
    let before = app.save(draft)?;
    let preview = app.transform("external-media", &before)?;
    assert_eq!(preview.text, "transformed");
    assert_eq!(app.snapshot()?, before);
    assert_eq!(App::at(temp.path())?.snapshot()?, before);
    assert_eq!(preview.media.len(), 1);
    let managed = preview.media[0].path.clone();
    assert_ne!(managed, original);
    assert_eq!(fs::read(&managed)?, original_bytes);
    let applied = app.save(preview)?;
    assert_eq!(app.snapshot()?, applied);
    assert_eq!(applied.media[0].path, managed);
    assert!(app.reset(applied.revision)?.is_empty());
    assert!(!managed.exists());
    assert_eq!(fs::read(&original)?, original_bytes);
    Ok(())
}
