//! Persistent explicit links and embedded publisher installation.
use super::{
    protocol::{decode_response, validate_dispatch},
    runner::run,
};
use crate::{Action, Destination, Manifest, PostInput};
use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};

const MANIFEST_LIMIT: usize = 64 * 1024;
const STATE_LIMIT: usize = 1024 * 1024;
const INPUT_LIMIT: usize = 8 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(30);
const ZERNIO_MANIFEST: &[u8] = include_bytes!("../../../../adapters/zernio/quickpost.json");
const ZERNIO_SCRIPT: &[u8] = include_bytes!("../../../../adapters/zernio/index.mjs");

#[derive(Debug, Clone)]
pub struct Registry {
    config_dir: PathBuf,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct State {
    version: u32,
    links: Vec<Link>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Link {
    id: String,
    path: PathBuf,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    env_file: Option<PathBuf>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ManifestFile {
    version: u32,
    id: String,
    #[serde(rename = "type")]
    kind: String,
    command: Vec<String>,
    #[serde(default)]
    targets: Vec<Destination>,
    name: Option<String>,
    #[serde(default)]
    methods: ManifestMethods,
}

// Installed v1 manifests can outlive the host (e.g. a Home Manager package).
#[derive(Deserialize)]
#[serde(untagged)]
enum ManifestMethods {
    Declared(Vec<Action>),
    Legacy(Vec<LegacyMethod>),
}

impl Default for ManifestMethods {
    fn default() -> Self {
        Self::Declared(vec![])
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum LegacyMethod {
    Draft,
    Post,
}

impl LegacyMethod {
    fn into_action(self) -> Action {
        let (id, label) = match self {
            Self::Draft => ("draft", "Draft"),
            Self::Post => ("post", "Post"),
        };
        Action {
            id: id.into(),
            label: label.into(),
            schedule: false,
        }
    }
}

impl Registry {
    pub fn open(config_dir: &Path) -> Result<Self> {
        fs::create_dir_all(config_dir).context("create module configuration directory")?;
        let registry = Self {
            config_dir: fs::canonicalize(config_dir)?,
        };
        if !registry.state_path().try_exists()? {
            // Absence, not an empty link list, is the first-install marker.
            // No project directory or cwd is ever searched for modules.
            let builtin = registry.install_builtin()?;
            registry.save(&State {
                version: 1,
                links: vec![Link {
                    id: "zernio".into(),
                    path: builtin,
                    env_file: None,
                }],
            })?;
        } else {
            let mut state = registry.load_mutable()?;
            if let Some(link) = state
                .links
                .iter_mut()
                .find(|link| link.id == "zernio" && registry.is_managed_builtin(&link.path))
            {
                // Publish a complete new bundle before atomically switching the
                // link. Retain old bundles for invocations already in progress.
                let builtin = registry.install_builtin()?;
                if link.path != builtin {
                    link.path = builtin;
                    registry.save(&state)?;
                }
            }
        }
        Ok(registry)
    }

    pub fn list(&self) -> Result<Vec<Manifest>> {
        self.load()?.links.iter().map(checked_manifest).collect()
    }

    pub fn link(&self, dir: &Path) -> Result<Manifest> {
        let path = fs::canonicalize(dir).context("resolve module directory")?;
        let manifest = read_manifest(&path)?;
        let mut state = self.load_mutable()?;
        if self.managed_links()?.iter().any(|l| l.id == manifest.id) {
            bail!(
                "module is managed declaratively; remove it from managed-modules.json to change it"
            );
        }
        if let Some(link) = state.links.iter_mut().find(|link| link.id == manifest.id) {
            link.path = path;
        } else {
            state.links.push(Link {
                id: manifest.id.clone(),
                path,
                env_file: None,
            });
        }
        self.save(&state)?;
        Ok(manifest)
    }

    pub fn unlink(&self, id: &str) -> Result<()> {
        let mut state = self.load_mutable()?;
        if self.managed_links()?.iter().any(|l| l.id == id) {
            bail!(
                "module is managed declaratively; remove it from managed-modules.json to unlink it"
            );
        }
        let before = state.links.len();
        state.links.retain(|link| link.id != id);
        if state.links.len() == before {
            bail!("module is not linked");
        }
        self.save(&state)
    }

    pub fn invoke(&self, id: &str, method: &str, input: &PostInput) -> Result<Value> {
        // Take an owned snapshot before starting the child. No registry writes,
        // state locks, credential logging, or automatic retries happen here.
        let state = self.load()?;
        let link = state
            .links
            .iter()
            .find(|link| link.id == id)
            .ok_or_else(|| anyhow!("module is not linked"))?;
        let manifest = checked_manifest(link)?;
        validate_dispatch(&manifest.kind, method)?;
        let input = serde_json::to_value(input).context("encode module input")?;
        if manifest.kind == "publisher" {
            if !manifest.supports_publisher_method(method) {
                bail!("publisher {} does not support {method}", manifest.id);
            }
            if input.get("schedule").is_some()
                && !manifest
                    .methods
                    .iter()
                    .any(|m| m.id == method && m.schedule)
            {
                bail!("action does not support scheduling");
            }
            let target = input
                .get("target")
                .ok_or_else(|| anyhow!("missing target"))?;
            if !manifest.targets.iter().any(|t| {
                target.get("platformId").and_then(Value::as_str) == Some(t.platform_id.as_str())
                    && target.get("accountId").and_then(Value::as_str)
                        == Some(t.account_id.as_str())
            }) {
                bail!("target is not declared by publisher");
            }
        }
        let mut request =
            serde_json::to_vec(&json!({"version": 1, "method": method, "input": input}))?;
        request.push(b'\n');
        if request.len() > INPUT_LIMIT {
            bail!("module input exceeds size limit");
        }
        let output = run(
            &link.path,
            &manifest.command,
            &request,
            TIMEOUT,
            link.env_file.as_deref(),
        )?;
        decode_response(&manifest.kind, &output)
    }

    fn is_managed_builtin(&self, path: &Path) -> bool {
        let modules = self.config_dir.join("modules");
        let modules = fs::canonicalize(&modules).unwrap_or(modules);
        let bundles = modules.join("bundled-zernio");
        let bundles = fs::canonicalize(&bundles).unwrap_or(bundles);
        path == modules.join("builtin-zernio") || path.parent() == Some(bundles.as_path())
    }

    fn install_builtin(&self) -> Result<PathBuf> {
        use std::hash::{Hash, Hasher};
        // This is a cache identity, not a security boundary. A changed bundle
        // (or future hash implementation) installs alongside previous versions.
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        ZERNIO_MANIFEST.hash(&mut hash);
        ZERNIO_SCRIPT.hash(&mut hash);
        let builtin = self
            .config_dir
            .join("modules/bundled-zernio")
            .join(format!("{:016x}", hash.finish()));
        fs::create_dir_all(&builtin)
            .context("install bundled Zernio; check configuration directory permissions")?;
        for (name, embedded) in [
            ("quickpost.json", ZERNIO_MANIFEST),
            ("index.mjs", ZERNIO_SCRIPT),
        ] {
            let path = builtin.join(name);
            if !read_bounded(&path, embedded.len()).is_ok_and(|bytes| bytes == embedded) {
                atomic_write(&path, embedded)
                    .context("install bundled Zernio; check configuration directory permissions")?;
            }
        }
        let manifest = read_manifest(&builtin)?;
        if manifest.id != "zernio" || manifest.kind != "publisher" {
            bail!("invalid embedded Zernio manifest; reinstall or update Quickpost");
        }
        fs::canonicalize(builtin).context("resolve bundled Zernio directory")
    }

    fn state_path(&self) -> PathBuf {
        self.config_dir.join("modules.json")
    }

    fn managed_links(&self) -> Result<Vec<Link>> {
        let path = self.config_dir.join("managed-modules.json");
        // A dangling HM link is a configuration error, not an instruction
        // to silently fall back to a shadowed, mutable publisher.
        match fs::symlink_metadata(&path) {
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
            result => result?,
        };
        Ok(Self::read_state(&path, true)
            .context("read managed module overlay")?
            .links)
    }

    fn load(&self) -> Result<State> {
        let mut state = self.load_mutable()?;
        let managed = self.managed_links()?;
        let ids: std::collections::HashSet<_> = managed.iter().map(|l| &l.id).collect();
        state.links.retain(|l| !ids.contains(&l.id));
        state.links.extend(managed);
        Ok(state)
    }

    fn load_mutable(&self) -> Result<State> {
        Self::read_state(&self.state_path(), false)
    }

    fn read_state(path: &Path, managed: bool) -> Result<State> {
        let state: State =
            serde_json::from_slice(&read_bounded(path, STATE_LIMIT)?).map_err(|_| {
                anyhow!("invalid module registry JSON; restore the configuration from a backup")
            })?;
        if state.version != 1 {
            bail!(
                "unsupported module registry version; update Quickpost or restore a compatible registry"
            );
        }
        let mut ids = std::collections::HashSet::new();
        for link in &state.links {
            if !valid_id(&link.id)
                || !link.path.is_absolute()
                || !ids.insert(&link.id)
                || link
                    .env_file
                    .as_ref()
                    .is_some_and(|p| !managed || !p.is_absolute())
            {
                bail!("invalid module registry link");
            }
        }
        Ok(state)
    }

    fn save(&self, state: &State) -> Result<()> {
        let bytes = serde_json::to_vec_pretty(state)?;
        if bytes.len() > STATE_LIMIT {
            bail!("module registry exceeds size limit");
        }
        atomic_write(&self.state_path(), &bytes)
    }
}

fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| anyhow!("missing parent directory"))?;
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    file.persist(path)
        .map_err(|e| e.error)
        .context("replace module configuration")?;
    fs::File::open(parent)?.sync_all()?;
    Ok(())
}

fn read_bounded(path: &Path, limit: usize) -> Result<Vec<u8>> {
    let file = fs::File::open(path).context("open module configuration")?;
    if !file.metadata()?.is_file() {
        bail!("module configuration is not a regular file");
    }
    let mut bytes = Vec::new();
    file.take(limit as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        bail!("module configuration exceeds size limit");
    }
    Ok(bytes)
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'.'))
        && id != "."
        && id != ".."
}

fn read_manifest(dir: &Path) -> Result<Manifest> {
    let raw: ManifestFile =
        serde_json::from_slice(&read_bounded(&dir.join("quickpost.json"), MANIFEST_LIMIT)?)
            .map_err(|_| anyhow!("invalid module manifest JSON"))?;
    if raw.version != 1 {
        bail!("unsupported module protocol version");
    }
    if !valid_id(&raw.id) {
        bail!("invalid module id");
    }
    if !matches!(raw.kind.as_str(), "publisher" | "transform" | "status") {
        bail!("unsupported module type");
    }
    if raw.command.is_empty()
        || raw.command[0].trim().is_empty()
        || raw.command.iter().any(|arg| arg.contains('\0'))
    {
        bail!("invalid module command");
    }
    // Bare executable names use PATH; relative executable paths must be explicit.
    let executable = Path::new(&raw.command[0]);
    if !executable.is_absolute()
        && raw.command[0].contains('/')
        && !raw.command[0].starts_with("./")
    {
        bail!("relative module executable must start with ./");
    }
    if raw.kind == "publisher" && raw.targets.is_empty() {
        bail!("publisher has no targets");
    }
    let methods = match raw.methods {
        ManifestMethods::Declared(methods) => methods,
        ManifestMethods::Legacy(methods) => {
            // Post was the default when both legacy actions were available.
            let mut actions: Vec<_> = methods.into_iter().map(LegacyMethod::into_action).collect();
            actions.sort_by_key(|action| action.id != "post");
            actions
        }
    };
    let mut distinct = std::collections::HashSet::new();
    if raw.name.as_ref().is_some_and(|n| n.trim().is_empty())
        || methods.iter().any(|m| {
            raw.kind != "publisher"
                || !valid_id(&m.id)
                || matches!(m.id.as_str(), "transform" | "status")
                || m.label.trim().is_empty()
                || !distinct.insert(&m.id)
        })
    {
        bail!("invalid or duplicate connector method or name");
    }
    let mut targets = std::collections::HashSet::new();
    for target in &raw.targets {
        if !valid_target_id(&target.platform_id)
            || !valid_target_id(&target.account_id)
            || target.label.trim().is_empty()
            || target.limit == Some(0)
            || !targets.insert((&target.platform_id, &target.account_id))
        {
            bail!("invalid or duplicate module target");
        }
    }
    Ok(Manifest {
        version: raw.version,
        id: raw.id,
        kind: raw.kind,
        command: raw.command,
        targets: raw.targets,
        methods,
        name: raw.name,
    })
}

fn valid_target_id(id: &str) -> bool {
    !id.trim().is_empty()
        && id.len() <= 256
        && !id.contains(':')
        && !id.chars().any(char::is_control)
}

fn checked_manifest(link: &Link) -> Result<Manifest> {
    // Resolve again to detect symlink retargeting of a persisted canonical path.
    if fs::canonicalize(&link.path).context("linked module directory is unavailable; restore it, relink its directory, or unlink the module")? != link.path {
        bail!("linked module path changed; relink its directory or unlink the module");
    }
    let manifest = read_manifest(&link.path)
        .with_context(|| format!("cannot load module {}; check its quickpost.json", link.id))?;
    if manifest.id != link.id {
        bail!("linked module id changed; relink explicitly");
    }
    Ok(manifest)
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
