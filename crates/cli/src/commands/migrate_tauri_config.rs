//! What a Tauri project says about itself: its Tauri version, and its configuration as
//! each system Lepton runs on gets it.

use std::path::Path;

use serde_json::Value;

use super::CliError;

/// The major versions `migrate_tauri.rs` has names for.
pub const KNOWN: [u64; 2] = [1, 2];

/// The systems with a configuration file of their own that Lepton builds for.
const SYSTEMS: [&str; 2] = ["windows", "linux"];

/// One system's configuration, or the one all share.
pub struct Config {
    /// `None` for `tauri.conf.json`.
    pub system: Option<&'static str>,
    pub value: Value,
}

impl Config {
    pub fn file(&self) -> String {
        match self.system {
            Some(system) => format!("tauri.{system}.conf.json"),
            None => "tauri.conf.json".to_owned(),
        }
    }
}

/// `tauri.conf.json`, then what each system's own file makes of it.
pub fn load(core: &Path, unread: &mut Vec<String>) -> Result<Vec<Config>, CliError> {
    let path = core.join("tauri.conf.json");
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(_)
            if ["Tauri.toml", "tauri.conf.json5"]
                .iter()
                .any(|name| core.join(name).exists()) =>
        {
            return Err(CliError::Invalid(format!(
                "{} is configured in TOML or JSON5; only tauri.conf.json is read",
                core.display()
            )));
        }
        Err(error) => {
            return Err(CliError::Invalid(format!(
                "no Tauri project here: could not read {}: {error}",
                path.display()
            )));
        }
    };
    let shared = parse(&text).map_err(|error| {
        CliError::Invalid(format!(
            "{} is not plain JSON ({error}); JSON5 is not read",
            path.display()
        ))
    })?;
    let mut configs = vec![Config {
        system: None,
        value: shared.clone(),
    }];
    for system in SYSTEMS {
        let name = format!("tauri.{system}.conf.json");
        let path = core.join(&name);
        if !path.exists() {
            continue;
        }
        let own = std::fs::read_to_string(&path)
            .map_err(|error| error.to_string())
            .and_then(|text| parse(&text).map_err(|error| error.to_string()));
        match own {
            Ok(own) => {
                let mut value = shared.clone();
                merge(&mut value, &own);
                configs.push(Config {
                    system: Some(system),
                    value,
                });
            }
            Err(error) => unread.push(format!("src-tauri/{name}: {error}")),
        }
    }
    Ok(configs)
}

fn parse(text: &str) -> serde_json::Result<Value> {
    serde_json::from_str(text.trim_start_matches('\u{feff}'))
}

/// JSON Merge Patch (RFC 7396), as Tauri merges its files: a list replaces a list, `null`
/// removes.
fn merge(target: &mut Value, patch: &Value) {
    let Value::Object(patch) = patch else {
        *target = patch.clone();
        return;
    };
    if !target.is_object() {
        *target = Value::Object(serde_json::Map::new());
    }
    if let Value::Object(target) = target {
        for (key, value) in patch {
            if value.is_null() {
                target.remove(key);
            } else {
                merge(target.entry(key.clone()).or_insert(Value::Null), value);
            }
        }
    }
}

/// The project's Tauri version: the locked one, else what its manifests ask for.
pub fn version(root: &Path) -> Option<String> {
    let core = root.join("src-tauri");
    let text = |path: &Path| std::fs::read_to_string(path).ok();
    [core.join("Cargo.lock"), root.join("Cargo.lock")]
        .iter()
        .find_map(|path| locked(&text(path)?))
        .or_else(|| {
            [core.join("Cargo.toml"), root.join("Cargo.toml")]
                .iter()
                .find_map(|path| asked(&text(path)?))
        })
}

/// `version` of the package `tauri` in a `Cargo.lock`.
fn locked(lock: &str) -> Option<String> {
    let mut lines = lock.lines();
    lines.find(|line| line.trim() == "name = \"tauri\"")?;
    quoted(lines.next()?.trim().strip_prefix("version")?)
}

/// `tauri = "2"`, `tauri = { version = "2", … }`, `[dependencies.tauri]`; not `workspace = true`.
fn asked(manifest: &str) -> Option<String> {
    let mut own_table = false;
    for line in manifest.lines().map(str::trim) {
        if line.starts_with('[') {
            own_table = line.ends_with("dependencies.tauri]");
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let (key, value) = (key.trim(), value.trim());
        if (own_table && key == "version") || (key == "tauri" && value.starts_with('"')) {
            return quoted(value);
        }
        if key == "tauri"
            && let Some((_, rest)) = value.split_once("version")
        {
            return quoted(rest);
        }
    }
    None
}

/// The first string in `text`.
fn quoted(text: &str) -> Option<String> {
    let (_, rest) = text.split_once('"')?;
    Some(rest.split_once('"')?.0.to_owned())
}

/// `2` of `2.13.0`, `^2`, `=2.0.0-rc.1`.
fn major(version: &str) -> Option<u64> {
    let digits: String = version
        .trim_start_matches(|c: char| !c.is_ascii_digit())
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

/// What to say when the names below may not be this project's.
pub fn caution(version: Option<&str>) -> Option<String> {
    let known = KNOWN.map(|known| known.to_string()).join(" and ");
    match version {
        None => Some(format!(
            "the project's Tauri version was not found; this report knows Tauri {known}"
        )),
        Some(version) if major(version).is_some_and(|major| KNOWN.contains(&major)) => None,
        Some(version) => Some(format!(
            "this report knows Tauri {known}, not {version}: names that changed since are \
             missing or wrong below"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::{asked, caution, locked, merge};
    use lepton_orchestrator::testing::Failure;
    use lepton_orchestrator::{assert_eq, ensure};
    use serde_json::json;

    #[test]
    fn the_version_is_read_from_the_lock_or_the_manifest() -> Result<(), Failure> {
        let lock = "[[package]]\nname = \"tauri-build\"\nversion = \"2.5.0\"\n\n[[package]]\nname = \"tauri\"\nversion = \"2.13.0\"\n";
        assert_eq!(locked(lock).as_deref(), Some("2.13.0"));
        for (manifest, version) in [
            ("tauri-build = \"9\"\ntauri = \"2\"", Some("2")),
            ("tauri = { features = [], version = \"1.8\" }", Some("1.8")),
            (
                "[dependencies.tauri]\nversion = \"3.0.0-alpha.7\"",
                Some("3.0.0-alpha.7"),
            ),
            ("tauri = { workspace = true }", None),
        ] {
            assert_eq!(asked(manifest).as_deref(), version);
        }
        Ok(())
    }

    #[test]
    fn an_unknown_version_is_said() -> Result<(), Failure> {
        assert_eq!(caution(Some("^2.1")), None::<String>);
        assert_eq!(caution(Some("1.8.3")), None::<String>);
        ensure!(caution(None).is_some(), "a version not found is said");
        ensure!(
            caution(Some("3.0.0-alpha.7")).is_some_and(|text| text.contains("not 3.0.0-alpha.7")),
            "a newer Tauri is said"
        );
        Ok(())
    }

    #[test]
    fn a_systems_file_replaces_lists_and_removes_nulls() -> Result<(), Failure> {
        let mut config =
            json!({ "app": { "windows": [{ "width": 1 }, {}], "trayIcon": {} }, "version": "1" });
        merge(
            &mut config,
            &json!({ "app": { "windows": [{ "width": 2 }], "trayIcon": null } }),
        );
        assert_eq!(
            config,
            json!({ "app": { "windows": [{ "width": 2 }] }, "version": "1" })
        );
        Ok(())
    }
}
