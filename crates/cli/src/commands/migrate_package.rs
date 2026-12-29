//! `package.json` of a moved project: the page's own `dev` and `build`, and Lepton's packages.

use std::path::Path;

use serde_json::{Map, Value};

use super::CliError;
use super::migrate_move::{Project, failed, save};

/// What the old framework ran to serve and to build the page.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Scripts {
    pub dev: Option<String>,
    pub build: Option<String>,
}

/// Vite as `lepton new` has it, for a page that had no bundler: `import` from a package
/// needs one.
const VITE: &str = "^8.3.0";

/// Writes `package.json` in `staging` and says what to look at in it.
pub fn write(staging: &Path, project: &Project) -> Result<Vec<String>, CliError> {
    let path = staging.join("package.json");
    let mut notes = Vec::new();
    let mut package: Value = match std::fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|error| {
            CliError::Invalid(format!("package.json is not valid JSON: {error}"))
        })?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => serde_json::json!({
            "name": lepton_template_injector::manifest::identifier_for(&project.manifest.product_name),
            "private": true,
            "version": project.manifest.version,
            "type": "module",
        }),
        Err(error) => return Err(failed("read", &path, &error)),
    };
    let (tool, script) = project.tool;
    for list in ["dependencies", "devDependencies"] {
        if let Some(list) = package.get_mut(list).and_then(Value::as_object_mut) {
            list.shift_remove(tool);
        }
    }

    let added: Value = serde_json::from_str(&lepton_template_injector::package_manifest(
        &project.manifest.plugins,
    ))
    .map_err(|error| CliError::Invalid(format!("Lepton's packages: {error}")))?;
    put(
        &mut package,
        "dependencies",
        added.get("dependencies"),
        |_| true,
    );
    // Biome stays the developer's choice: the page has tools of its own.
    put(
        &mut package,
        "devDependencies",
        added.get("devDependencies"),
        |name| name.starts_with("@lepton-desk/"),
    );

    let scripts = object(&mut package, "scripts")?;
    scripts.shift_remove(script);
    if project.dist.is_none() {
        let page = &project.page;
        let up = "../".repeat(page.split('/').filter(|part| *part != ".").count());
        scripts.insert("dev".to_owned(), format!("vite {page}").into());
        scripts.insert(
            "build".to_owned(),
            format!("vite build {page} --outDir {up}dist --emptyOutDir").into(),
        );
        object(&mut package, "devDependencies")?.insert("vite".to_owned(), VITE.into());
        notes.push(format!(
            "`{page}` had no bundler. Vite serves and builds it now, so its scripts can `import` \
             `@lepton-desk/api`; a script without `type=\"module\"` is not bundled."
        ));
    } else {
        for (name, command) in [
            ("dev", &project.scripts.dev),
            ("build", &project.scripts.build),
        ] {
            notes.extend(own(scripts, name, command.as_deref(), script));
        }
    }
    object(&mut package, "scripts")?.insert("lepton".to_owned(), "lepton".into());
    save(&path, &pretty(&package)?)?;
    Ok(notes)
}

/// Makes `name` the script that serves or builds the page alone. The old one often started
/// the old framework, which in turn ran this.
fn own(
    scripts: &mut Map<String, Value>,
    name: &str,
    command: Option<&str>,
    tool: &str,
) -> Option<String> {
    let old = scripts.get(name).and_then(Value::as_str).map(str::to_owned);
    let Some(command) = command else {
        let runs_tool = |text: &String| text.split_whitespace().any(|word| word == tool);
        return match old {
            Some(old) if !runs_tool(&old) => None,
            _ => Some(format!(
                "`package.json` needs a `{name}` script that {} the page: none was named in the \
                 old configuration.",
                if name == "dev" { "serves" } else { "builds" }
            )),
        };
    };
    let wanted = resolve(command, scripts);
    if old.as_deref() == Some(wanted.as_str()) {
        return None;
    }
    scripts.insert(name.to_owned(), wanted.clone().into());
    let old = old?;
    let hook = format!("pre{name}");
    let hook = if scripts.contains_key(&hook) {
        format!(" `{hook}` now runs before it with npm: is it still wanted?")
    } else {
        String::new()
    };
    Some(format!(
        "The `{name}` script was `{old}`; it is `{wanted}` now.{hook}"
    ))
}

/// `pnpm run web:dev` as what `web:dev` runs; any other command as it is.
fn resolve(command: &str, scripts: &Map<String, Value>) -> String {
    let mut words = command.split_whitespace();
    let manager = words
        .next()
        .is_some_and(|word| ["npm", "pnpm", "yarn", "bun"].contains(&word));
    let mut name = words.next();
    if name == Some("run") {
        name = words.next();
    }
    let script = name
        .filter(|_| manager)
        .and_then(|name| scripts.get(name))
        .and_then(Value::as_str);
    match script {
        Some(script) => std::iter::once(script)
            .chain(words.filter(|word| *word != "--"))
            .collect::<Vec<_>>()
            .join(" "),
        None => command.to_owned(),
    }
}

/// Adds the entries of `from` that `wanted` lets through to the object `list`.
fn put(package: &mut Value, list: &str, from: Option<&Value>, wanted: fn(&str) -> bool) {
    let (Ok(target), Some(Value::Object(from))) = (object(package, list), from) else {
        return;
    };
    for (name, version) in from.iter().filter(|(name, _)| wanted(name)) {
        target.insert(name.clone(), version.clone());
    }
}

/// The object `name` of `package`, made when there is none.
fn object<'a>(package: &'a mut Value, name: &str) -> Result<&'a mut Map<String, Value>, CliError> {
    package
        .as_object_mut()
        .map(|package| {
            package
                .entry(name)
                .or_insert_with(|| Value::Object(Map::new()))
        })
        .and_then(Value::as_object_mut)
        .ok_or_else(|| CliError::Invalid(format!("package.json: `{name}` is not an object")))
}

pub fn pretty(value: &Value) -> Result<String, CliError> {
    serde_json::to_string_pretty(value)
        .map(|text| text + "\n")
        .map_err(|error| CliError::Invalid(format!("could not write JSON: {error}")))
}

#[cfg(test)]
mod tests {
    use super::{own, resolve};
    use lepton_orchestrator::testing::Failure;
    use lepton_orchestrator::{assert_eq, ensure};
    use serde_json::json;

    #[test]
    fn a_script_that_started_the_old_framework_becomes_the_pages_own() -> Result<(), Failure> {
        let value = json!({ "dev": "tauri dev", "web:dev": "vite", "prebuild": "node a.mjs",
            "build": "tauri build", "web:build": "tsc && vite build" });
        let mut scripts = value.as_object().cloned().unwrap_or_default();
        assert_eq!(
            resolve("pnpm run web:dev -- --open", &scripts),
            "vite --open"
        );
        assert_eq!(resolve("yarn web:dev", &scripts), "vite");
        assert_eq!(resolve("trunk serve", &scripts), "trunk serve");
        let note = own(&mut scripts, "build", Some("npm run web:build"), "tauri");
        ensure!(
            note.as_ref().is_some_and(|note| note.contains("prebuild")),
            "a hook that now runs is said"
        );
        assert_eq!(scripts.get("build"), Some(&json!("tsc && vite build")));
        ensure!(
            own(&mut scripts, "dev", None, "tauri").is_some(),
            "a `dev` that starts Tauri is said"
        );
        assert_eq!(own(&mut scripts, "build", None, "tauri"), None::<String>);
        Ok(())
    }
}
