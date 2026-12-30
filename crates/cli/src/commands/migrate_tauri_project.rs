//! What a new Lepton project takes from a Tauri one (`migrate_move.rs` writes it).

use std::path::Path;

use lepton_template_injector::{Language, Manifest, Target};
use serde_json::Value;

use super::migrate_move::{Command, Project};
use super::migrate_package::Scripts;
use super::migrate_tauri::{at, text_at, windows};

/// Tauri's own window when the configuration gives no size.
const SIZE: (u32, u32) = (800, 600);

pub fn project(
    root: &Path,
    config: &Value,
    crate_manifest: &str,
    plugins: Vec<&'static str>,
    commands: Vec<Command>,
) -> Project {
    let package = json(&root.join("package.json"));
    let name = text_at(config, &["/productName", "/package/productName"])
        .or_else(|| text_at(&package, &["/name"]))
        .unwrap_or_else(|| "App".to_owned());
    let mut manifest = Manifest::new(&name);
    if let Some(identifier) = text_at(config, &["/identifier", "/tauri/bundle/identifier"]) {
        manifest.channel_name = format!("/lepton-{identifier}");
        manifest.identifier = identifier;
    }
    if let Some(version) = version(root, config, crate_manifest) {
        manifest.version = version;
    }
    let window = windows(config).first();
    let size = |key: &str, otherwise: u32| {
        window
            .and_then(|window| window.get(key))
            .and_then(Value::as_f64)
            .filter(|size| (1.0..=16384.0).contains(size))
            .map_or(otherwise, |size| size.round() as u32)
    };
    manifest.window_width = size("width", SIZE.0);
    manifest.window_height = size("height", SIZE.1);
    if let Some(title) = window
        .and_then(|window| window.get("title"))
        .and_then(Value::as_str)
        .filter(|title| !title.is_empty())
    {
        manifest.window_title = title.to_owned();
    }
    let (target, dev_args) = target(&package);
    manifest.target = target;
    manifest.language = if root.join("tsconfig.json").exists() {
        Language::TypeScript
    } else {
        Language::JavaScript
    };
    manifest.plugins = plugins;

    let scripts = Scripts {
        dev: command(config, "beforeDevCommand"),
        build: command(config, "beforeBuildCommand"),
    };
    let mut notes = Vec::new();
    let named = text_at(config, &["/build/frontendDist", "/build/distDir"]);
    let page = named.as_deref().and_then(from_the_top);
    let bundled = scripts.build.is_some() || package.pointer("/scripts/build").is_some();
    let is_page = |page: &String| root.join(page).join("index.html").is_file();
    let (dist, page) = match page {
        Some(page) if !bundled && is_page(&page) => (None, page),
        Some(page) if page != "." => (Some(page), String::new()),
        _ => {
            notes.push(
                "Where the page is built to was not read from tauri.conf.json: check \
                 `frontend.dist` in `lepton.config.json`."
                    .to_owned(),
            );
            (Some("dist".to_owned()), String::new())
        }
    };
    let core = root.join("src-tauri");
    Project {
        manifest,
        decorated: window
            .and_then(|window| window.get("decorations"))
            .and_then(Value::as_bool)
            != Some(false),
        from: root.to_path_buf(),
        dist,
        page,
        scripts,
        dev_args,
        icon: Some(core.join("icons/icon.png")).filter(|icon| icon.is_file()),
        backend: core,
        language: "Rust",
        tool: ("@tauri-apps/cli", "tauri"),
        commands,
        notes,
    }
}

pub fn json(path: &Path) -> Value {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(text.trim_start_matches('\u{feff}')).ok())
        .unwrap_or(Value::Null)
}

/// The configuration's version, the `package.json` it names, or the crate's.
fn version(root: &Path, config: &Value, crate_manifest: &str) -> Option<String> {
    match text_at(config, &["/version", "/package/version"]) {
        Some(path) if path.ends_with(".json") => {
            text_at(&json(&root.join("src-tauri").join(path)), &["/version"])
        }
        Some(version) => Some(version),
        None => crate_manifest
            .split_once("[package]")?
            .1
            .lines()
            .take_while(|line| !line.starts_with('['))
            .find_map(|line| {
                line.trim()
                    .strip_prefix("version")?
                    .trim()
                    .strip_prefix('=')
            })
            .map(|value| value.trim().trim_matches('"').to_owned())
            .filter(|value| value.starts_with(|c: char| c.is_ascii_digit())),
    }
}

/// `"npm run dev"`, or `{ "script": "npm run dev", "cwd": … }`.
fn command(config: &Value, key: &str) -> Option<String> {
    let command = at(config, &[&format!("/build/{key}")])?;
    command
        .as_str()
        .or_else(|| command.get("script")?.as_str())
        .filter(|text| !text.trim().is_empty())
        .map(str::to_owned)
}

/// A path written from `src-tauri`, from the project's top; `None` for an address or a path
/// out of the project.
fn from_the_top(path: &str) -> Option<String> {
    if path.contains(':') || path.starts_with(['/', '\\']) {
        return None;
    }
    let mut parts = vec!["src-tauri"];
    for part in path.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    Some(if parts.is_empty() {
        ".".to_owned()
    } else {
        parts.join("/")
    })
}

/// The framework, and the dev server's flags where they are not Vite's.
pub fn target(package: &Value) -> (Target, Option<Vec<String>>) {
    let has = |name: &str| {
        ["dependencies", "devDependencies"]
            .iter()
            .any(|list| package.get(list).and_then(|list| list.get(name)).is_some())
    };
    let nuxt = has("nuxt");
    let target = [
        ("next", Target::Next),
        ("astro", Target::Astro),
        ("@angular/core", Target::Angular),
        ("preact", Target::Preact),
        ("react", Target::React),
        ("nuxt", Target::Vue),
        ("vue", Target::Vue),
        ("svelte", Target::Svelte),
        ("solid-js", Target::Solid),
        ("lit", Target::Lit),
    ]
    .into_iter()
    .find(|(name, _)| has(name))
    .map_or(Target::VanillaTs, |(_, target)| target);
    let flags = ["--port", "{port}", "--host", "{host}"].map(str::to_owned);
    (target, nuxt.then(|| flags.to_vec()))
}

#[cfg(test)]
mod tests {
    use super::{from_the_top, version};
    use crate::commands::migrate_move::write;
    use crate::commands::migrate_tauri::survey;
    use lepton_orchestrator::testing::{Failure, Scratch, fail};
    use lepton_orchestrator::{assert_eq, assert_err, ensure};
    use serde_json::json;
    use std::path::Path;

    #[test]
    fn a_path_from_src_tauri_is_read_from_the_top() -> Result<(), Failure> {
        for (path, top) in [
            ("../dist", Some("dist")),
            ("../apps/web/out/", Some("apps/web/out")),
            ("../", Some(".")),
            ("ui", Some("src-tauri/ui")),
            ("../../elsewhere", None),
            ("http://localhost:1420", None),
        ] {
            assert_eq!(from_the_top(path).as_deref(), top);
        }
        Ok(())
    }

    #[test]
    fn the_crates_version_is_used_when_the_configuration_has_none() -> Result<(), Failure> {
        let manifest =
            "[package]\nname = \"a\"\nversion = \"2.1.0\"\n[dependencies]\ntauri = \"2\"";
        let none = json!({});
        assert_eq!(
            version(Path::new("."), &none, manifest).as_deref(),
            Some("2.1.0")
        );
        assert_eq!(
            version(
                Path::new("."),
                &none,
                "[package]\nversion.workspace = true\n"
            ),
            None::<String>
        );
        Ok(())
    }

    #[test]
    fn a_project_is_made_beside_the_old_one() -> Result<(), Failure> {
        let scratch = Scratch::new("migrate-into")?;
        for (path, text) in [
            (
                "old/src-tauri/tauri.conf.json",
                r#"{ "productName": "My Notes", "identifier": "com.example.notes",
                    "build": { "beforeBuildCommand": "npm run web", "frontendDist": "../out" } }"#,
            ),
            (
                "old/src-tauri/Cargo.toml",
                "[dependencies]\ntauri = \"2\"\n",
            ),
            (
                "old/src-tauri/src/lib.rs",
                "#[tauri::command]\nfn greet() {}\n",
            ),
            (
                "old/package.json",
                r#"{ "scripts": { "dev": "vite", "web": "vite build", "tauri": "tauri" },
                    "devDependencies": { "@tauri-apps/cli": "2" } }"#,
            ),
            ("old/src/build/a.js", "invoke('greet')"),
            ("old/out/index.html", "built"),
            ("old/node_modules/x/a.js", "x"),
            ("old/crate/Cargo.toml", "[package]"),
        ] {
            scratch.write(path, text)?;
        }
        let root = scratch.path().join("old");
        let into = scratch.path().join("new");
        let found = survey(&root).map_err(|error| fail("a survey", error))?;
        let project = found
            .project
            .clone()
            .ok_or_else(|| fail("a project", "none"))?;
        assert_err!(
            write(&root, &root.join("new"), &found, &project),
            "a directory inside the old project"
        );
        write(&root, &into, &found, &project).map_err(|error| fail("a move", error))?;

        let read = |path: &str| std::fs::read_to_string(into.join(path)).unwrap_or_default();
        assert_eq!(read("src/build/a.js"), "invoke('greet')");
        for path in ["out", "node_modules", "crate", "src-tauri"] {
            ensure!(!into.join(path).exists(), "{path} stays");
        }
        for (path, text) in [
            ("package.json", "\"build\": \"vite build\""),
            ("package.json", "\"@lepton-desk/api\""),
            ("lepton.config.json", "\"app.greet\""),
            ("lepton.config.json", "\"dist\": \"out\""),
            ("src-lepton/commands.zig", "pub fn greet("),
            (
                "MIGRATION.md",
                "- [ ] `greet`: `invoke(\"app.greet\", bytes)`",
            ),
            (".gitignore", "src-lepton/zig-out"),
        ] {
            ensure!(read(path).contains(text), "{path} should have {text}");
        }
        ensure!(
            !read("package.json").contains("tauri"),
            "Tauri's tool is gone"
        );
        ensure!(
            into.join("src-lepton/vendor/lepton-core").is_dir(),
            "the core is there"
        );
        ensure!(
            root.join("src-tauri/src/lib.rs").is_file(),
            "the old one stays"
        );
        assert_err!(
            write(&root, &into, &found, &project),
            "a directory with something in it"
        );
        Ok(())
    }
}
