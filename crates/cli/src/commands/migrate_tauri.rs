//! Reading a Tauri 1 or 2 project for `lepton migrate tauri`.
//!
//! Four things are read: `src-tauri/tauri.conf.json`, the `tauri-plugin-*` dependencies in
//! `src-tauri/Cargo.toml`, the `#[tauri::command]` functions, and what the page imports
//! from `@tauri-apps/*` (`migrate_source.rs`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::Value;

use super::CliError;
use super::migrate::{Effort, Finding, Survey};
use super::migrate_source::{commands, imports, page_sources, quotes, read, sources};
use super::migrate_tauri_config::{Config, caution, load, version};

/// A `@tauri-apps` module with a counterpart. A name in neither list has none.
struct Module {
    /// Tauri 2's name, then Tauri 1's.
    from: &'static [&'static str],
    /// The Lepton package of the names in `same`.
    to: &'static str,
    same: &'static [&'static str],
    changed: &'static [(&'static str, &'static str)],
}

const WINDOW: &str = "@lepton-desk/api/window: functions for the one window (close, minimize, maximize, startDragging, title, state)";

const FOLDER: &str = "baseDir in @lepton-desk/plugin-fs names the folder; its path is not told";

const MODULES: [Module; 10] = [
    Module {
        from: &["api/core", "api/tauri"],
        to: "@lepton-desk/api/core",
        same: &[],
        changed: &[
            (
                "invoke",
                "@lepton-desk/api/core: arguments and replies are bytes, not JSON",
            ),
            ("isTauri", "isLepton in @lepton-desk/api/core"),
        ],
    },
    Module {
        from: &["api/event"],
        to: "@lepton-desk/api/event",
        same: &[],
        changed: &[
            (
                "listen",
                "@lepton-desk/api/event: the payload is bytes, not JSON",
            ),
            (
                "once",
                "listen in @lepton-desk/api/event, stopped by its own handler",
            ),
        ],
    },
    Module {
        from: &["api/app"],
        to: "@lepton-desk/api/app",
        same: &[],
        changed: &[
            ("getName", "info().name in @lepton-desk/api/app, at once"),
            (
                "getVersion",
                "info().version in @lepton-desk/api/app, at once",
            ),
            (
                "getIdentifier",
                "info().identifier in @lepton-desk/api/app, at once",
            ),
        ],
    },
    Module {
        from: &["api/window", "api/webviewWindow"],
        to: "@lepton-desk/api/window",
        same: &[],
        changed: &[
            ("getCurrentWindow", WINDOW),
            ("getCurrentWebviewWindow", WINDOW),
            ("getCurrent", WINDOW),
            ("appWindow", WINDOW),
        ],
    },
    Module {
        from: &["api/path"],
        to: "@lepton-desk/plugin-fs",
        same: &[],
        changed: &[
            (
                "join",
                "\"/\" between the parts; @lepton-desk/plugin-fs takes it on every system",
            ),
            ("appDataDir", FOLDER),
            ("appConfigDir", FOLDER),
            ("appCacheDir", FOLDER),
            ("homeDir", FOLDER),
            ("documentDir", FOLDER),
            ("downloadDir", FOLDER),
            ("desktopDir", FOLDER),
        ],
    },
    Module {
        from: &["api/menu"],
        to: "@lepton-desk/api/window",
        same: &[],
        changed: &[(
            "Menu",
            "popupMenu in @lepton-desk/api/window: context menus only",
        )],
    },
    Module {
        from: &["plugin-fs", "api/fs"],
        to: "@lepton-desk/plugin-fs",
        same: &[
            "exists",
            "mkdir",
            "readDir",
            "readFile",
            "readTextFile",
            "remove",
            "rename",
            "stat",
            "writeFile",
            "writeTextFile",
        ],
        changed: &[
            (
                "BaseDirectory",
                "@lepton-desk/plugin-fs: AppData, AppConfig, AppCache, Home, Document, Download, Desktop, Picture, Music, Video",
            ),
            (
                "watch",
                "@lepton-desk/plugin-fs: one path, and events of another shape",
            ),
            (
                "lstat",
                "stat in @lepton-desk/plugin-fs, which follows links",
            ),
            ("size", "(await stat(path)).size"),
            ("readBinaryFile", "readFile in @lepton-desk/plugin-fs"),
            ("writeBinaryFile", "writeFile in @lepton-desk/plugin-fs"),
            ("createDir", "mkdir in @lepton-desk/plugin-fs"),
            ("removeFile", "remove in @lepton-desk/plugin-fs"),
            ("removeDir", "remove in @lepton-desk/plugin-fs"),
            ("renameFile", "rename in @lepton-desk/plugin-fs"),
        ],
    },
    Module {
        from: &["plugin-dialog", "api/dialog"],
        to: "@lepton-desk/plugin-dialog",
        same: &["open"],
        changed: &[
            (
                "save",
                "@lepton-desk/plugin-dialog: the proposed name is defaultName",
            ),
            ("message", "a <dialog> of the page, or alert()"),
            ("ask", "a <dialog> of the page, or confirm()"),
            ("confirm", "a <dialog> of the page, or confirm()"),
        ],
    },
    Module {
        from: &["plugin-clipboard-manager", "api/clipboard"],
        to: "@lepton-desk/plugin-clipboard",
        same: &["readText", "writeText"],
        changed: &[],
    },
    Module {
        from: &["plugin-os", "api/os"],
        to: "@lepton-desk/plugin-os",
        same: &["hostname", "locale"],
        changed: &[
            ("platform", "@lepton-desk/plugin-os: a promise"),
            ("arch", "@lepton-desk/plugin-os: a promise"),
            ("family", "@lepton-desk/plugin-os: a promise"),
            ("version", "@lepton-desk/plugin-os: a promise"),
            ("exeExtension", "@lepton-desk/plugin-os: a promise"),
        ],
    },
];

/// Plugins without a package of the same shape, by the name after `plugin-`. One that is
/// not here has nothing in Lepton.
const PLUGINS: [(&str, Effort, &str); 13] = [
    (
        "fs-watch",
        Effort::Changes,
        "watch in @lepton-desk/plugin-fs: one path, and events of another shape",
    ),
    (
        "notification",
        Effort::Changes,
        "the web's Notification; allow it in webPermissions",
    ),
    (
        "opener",
        Effort::Changes,
        "a web or mail link leaving the page opens in the user's browser; files do not",
    ),
    (
        "shell",
        Effort::Changes,
        "web and mail links open in the user's browser; programs start from Zig",
    ),
    (
        "single-instance",
        Effort::Changes,
        "built in; onOpened in @lepton-desk/api/app",
    ),
    (
        "deep-link",
        Effort::Changes,
        "deepLinks in lepton.config.json",
    ),
    (
        "http",
        Effort::Changes,
        "the page's fetch; the server's CORS rules then apply",
    ),
    ("websocket", Effort::Changes, "the page's WebSocket"),
    (
        "process",
        Effort::Changes,
        "close in @lepton-desk/api/window; no relaunch",
    ),
    (
        "store",
        Effort::Changes,
        "a JSON file with @lepton-desk/plugin-fs",
    ),
    ("sql", Effort::ByHand, "a database opened from the Zig core"),
    ("updater", Effort::Missing, "no updater yet"),
    (
        "global-shortcut",
        Effort::Missing,
        "no global shortcuts yet",
    ),
];

/// Tauri 1 kept these in `@tauri-apps/api`.
const FIRST_API_PLUGINS: [&str; 7] = [
    "global-shortcut",
    "http",
    "notification",
    "process",
    "shell",
    "updater",
    "cli",
];

/// Reads the project at `root`.
pub fn survey(root: &Path) -> Result<Survey, CliError> {
    let core = root.join("src-tauri");
    let mut survey = Survey::default();
    let configs = load(&core, &mut survey.unread)?;
    let version = version(root);
    survey.caution = caution(version.as_deref());
    survey
        .settings
        .extend(version.map(|version| ("tauri".to_owned(), version)));
    let manifest = read(&core.join("Cargo.toml"), root, &mut survey.unread).unwrap_or_default();
    let page = page_sources(root, &mut survey.unread);
    let rust = sources(&core.join("src"), &["rs"], root, &mut survey.unread);

    from_config(&configs, &rust, &mut survey);

    let mut plugins: BTreeMap<String, String> = crate_plugins(&manifest)
        .into_iter()
        .map(|name| (name, "src-tauri/Cargo.toml".to_owned()))
        .collect();
    let mut calls: BTreeMap<(String, String), String> = BTreeMap::new();
    for (place, text) in &page {
        for import in imports(text) {
            let at = format!("{place}:{}", import.line);
            let first = import
                .module
                .strip_prefix("api/")
                .map(|name| {
                    if name == "globalShortcut" {
                        "global-shortcut"
                    } else {
                        name
                    }
                })
                .filter(|name| FIRST_API_PLUGINS.contains(name));
            let plugin = import.module.strip_prefix("plugin-").or(first);
            if module(&import.module).is_none()
                && let Some(plugin) = plugin
            {
                plugins.insert(plugin.to_owned(), at);
                continue;
            }
            for name in import.names {
                calls
                    .entry((import.module.clone(), name))
                    .or_insert_with(|| at.clone());
            }
        }
    }
    let wanted = |package: &str| {
        plugins
            .keys()
            .any(|name| module(&format!("plugin-{name}")).is_some_and(|m| m.to == package))
            || calls
                .keys()
                .any(|(from, _)| module(from).is_some_and(|m| m.to == package))
    };
    let packages: Vec<&str> = ["fs", "dialog", "clipboard", "os"]
        .into_iter()
        .filter(|name| wanted(&format!("@lepton-desk/plugin-{name}")))
        .collect();
    settings(&configs, &packages, root, &mut survey);
    for ((from, name), place) in calls {
        survey.findings.push(call(&from, &name, place));
    }
    for (name, place) in plugins {
        // Reported by what the page calls of it.
        if module(&format!("plugin-{name}")).is_some() {
            continue;
        }
        let (effort, note) = PLUGINS.iter().find(|(known, _, _)| *known == name).map_or(
            (Effort::Missing, "no counterpart known"),
            |(_, effort, note)| (*effort, *note),
        );
        survey.findings.push(Finding {
            effort,
            name: format!("tauri-plugin-{name}"),
            note: note.to_owned(),
            place,
        });
    }
    let mut listed = BTreeSet::new();
    for (place, text) in &rust {
        for (line, name) in commands(text) {
            // One for each system, under `#[cfg]`, is one command.
            if !listed.insert(name.clone()) {
                continue;
            }
            let called = page.iter().any(|(_, text)| quotes(text, &name));
            survey.findings.push(Finding {
                effort: Effort::ByHand,
                note: if called { "" } else { "not named in the page" }.to_owned(),
                name,
                place: format!("{place}:{line}"),
            });
        }
    }
    Ok(survey)
}

/// The first of `paths` that is there: Tauri 2's place, then Tauri 1's.
fn at<'a>(config: &'a Value, paths: &[&str]) -> Option<&'a Value> {
    paths
        .iter()
        .filter_map(|path| config.pointer(path))
        .find(|value| !value.is_null())
}

fn text_at(config: &Value, paths: &[&str]) -> Option<String> {
    at(config, paths).and_then(Value::as_str).map(str::to_owned)
}

fn windows(config: &Value) -> &[Value] {
    at(config, &["/app/windows", "/tauri/windows"])
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// What `lepton.config.json` takes as it is.
fn facts(config: &Value) -> Vec<(&'static str, String)> {
    let mut facts = Vec::new();
    let mut add = |label, value: Option<String>| {
        if let Some(value) = value {
            facts.push((label, value));
        }
    };
    add(
        "productName",
        text_at(config, &["/productName", "/package/productName"]),
    );
    add(
        "identifier",
        text_at(config, &["/identifier", "/tauri/bundle/identifier"]),
    );
    add(
        "version",
        text_at(config, &["/version", "/package/version"]),
    );
    if let Some(window) = windows(config).first() {
        let number = |key: &str| window.get(key).and_then(Value::as_f64);
        let mut shape = Vec::new();
        if let Some(title) = window.get("title").and_then(Value::as_str) {
            shape.push(format!("\"{title}\""));
        }
        if let (Some(width), Some(height)) = (number("width"), number("height")) {
            shape.push(format!("{width} × {height}"));
        }
        if window.get("decorations").and_then(Value::as_bool) == Some(false) {
            shape.push("decorations: false".to_owned());
        }
        add("window", (!shape.is_empty()).then(|| shape.join(", ")));
    }
    facts
}

/// The shared settings, where a system's own file changes one, and the command that starts
/// the new project with `packages`.
fn settings(configs: &[Config], packages: &[&str], root: &Path, survey: &mut Survey) {
    let shared = configs
        .first()
        .map(|config| facts(&config.value))
        .unwrap_or_default();
    for (label, value) in &shared {
        survey.settings.push(((*label).to_owned(), value.clone()));
    }
    for config in configs {
        let Some(system) = config.system else {
            continue;
        };
        for fact in facts(&config.value) {
            if !shared.contains(&fact) {
                survey
                    .settings
                    .push((format!("{}, {system}", fact.0), fact.1));
            }
        }
    }
    let known = |wanted: &str| {
        shared
            .iter()
            .find(|(label, _)| *label == wanted)
            .map(|(_, value)| value.as_str())
    };
    if let Some(template) = template(root) {
        let mut command = format!(
            "lepton new \"{}\" --template {template}",
            known("productName").unwrap_or("App")
        );
        if let Some(identifier) = known("identifier") {
            command.push_str(&format!(" --identifier {identifier}"));
        }
        if !packages.is_empty() {
            command.push_str(&format!(" --plugins {}", packages.join(",")));
        }
        survey.settings.push(("start with".to_owned(), command));
    }
}

/// The template nearest to the page's `package.json`; none for a framework there is no
/// plain template for.
fn template(root: &Path) -> Option<String> {
    let package: Value = std::fs::read_to_string(root.join("package.json"))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())?;
    let has = |name: &str| {
        ["dependencies", "devDependencies"]
            .iter()
            .any(|key| package.get(key).and_then(|list| list.get(name)).is_some())
    };
    if [
        "next",
        "nuxt",
        "astro",
        "@sveltejs/kit",
        "@angular/core",
        "preact",
    ]
    .iter()
    .any(|name| has(name))
    {
        return None;
    }
    let framework = [
        ("react", "react"),
        ("vue", "vue"),
        ("svelte", "svelte"),
        ("solid-js", "solid"),
    ]
    .iter()
    .find(|(package, _)| has(package))
    .map_or("vanilla", |(_, template)| *template);
    let language = if root.join("tsconfig.json").exists() {
        "ts"
    } else {
        "js"
    };
    Some(format!("{framework}-{language}"))
}

/// What the configuration and the Rust code ask for that is not a call of the page.
fn from_config(configs: &[Config], rust: &[(String, String)], survey: &mut Survey) {
    let mut add = |effort, name: &str, note: &str, place: &str| {
        survey.findings.push(Finding {
            effort,
            name: name.to_owned(),
            note: note.to_owned(),
            place: place.to_owned(),
        });
    };
    let in_rust = |words: &[&str]| {
        rust.iter().find_map(|(place, text)| {
            text.lines()
                .position(|line| {
                    !line.trim_start().starts_with("//")
                        && words.iter().any(|word| line.contains(word))
                })
                .map(|line| format!("{place}:{}", line + 1))
        })
    };
    let file_with = |paths: &[&str]| {
        configs
            .iter()
            .find(|config| at(&config.value, paths).is_some())
            .map(Config::file)
    };
    let tray = file_with(&["/app/trayIcon", "/tauri/systemTray"]);
    if let Some(place) = tray.or_else(|| in_rust(&["TrayIconBuilder", "SystemTray::"])) {
        add(Effort::Missing, "tray icon", "no tray icon yet", &place);
    }
    let one = "Lepton opens one, and window.open for the app's own pages";
    let several = configs
        .iter()
        .find(|config| windows(&config.value).len() > 1);
    if let Some(config) = several {
        let note = format!("{} windows; {one}", windows(&config.value).len());
        add(Effort::Missing, "more windows", &note, &config.file());
    } else if let Some(place) = in_rust(&["WebviewWindowBuilder::new", "WindowBuilder::new"]) {
        add(Effort::Missing, "windows from Rust", one, &place);
    }
    if let Some(place) = file_with(&["/bundle/icon", "/tauri/bundle/icon"]) {
        add(
            Effort::Changes,
            "icons",
            "lepton icon <SVG or PNG of 512 px or more> draws every size",
            &place,
        );
    }
}

fn module(name: &str) -> Option<&'static Module> {
    MODULES.iter().find(|module| module.from.contains(&name))
}

fn call(from: &str, name: &str, place: String) -> Finding {
    let (effort, note) = match module(from) {
        Some(module) if module.same.contains(&name) => (Effort::Same, module.to.to_owned()),
        Some(module) => match module.changed.iter().find(|(known, _)| *known == name) {
            Some((_, note)) => (Effort::Changes, (*note).to_owned()),
            None => (
                Effort::Missing,
                format!("no counterpart (@tauri-apps/{from})"),
            ),
        },
        None => (
            Effort::Missing,
            format!("no counterpart (@tauri-apps/{from})"),
        ),
    };
    Finding {
        effort,
        name: name.to_owned(),
        note,
        place,
    }
}

/// `tauri-plugin-<name>` keys of a `Cargo.toml`, in any dependency table.
fn crate_plugins(manifest: &str) -> BTreeSet<String> {
    manifest
        .lines()
        .filter_map(|line| {
            let line = line.trim().trim_start_matches('[').trim_end_matches(']');
            let key = line.split(['=', ' ']).next()?;
            // `[dependencies.tauri-plugin-fs]`, `tauri-plugin-fs.workspace = true`.
            let name = key
                .split('.')
                .find_map(|part| part.trim_matches('"').strip_prefix("tauri-plugin-"))?;
            Some(name.to_owned())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{crate_plugins, survey};
    use crate::commands::migrate::{Effort, Survey};
    use lepton_orchestrator::testing::{Failure, Scratch, fail};
    use lepton_orchestrator::{assert_eq, ensure};

    fn effort(survey: &Survey, name: &str) -> Option<(Effort, String)> {
        survey
            .findings
            .iter()
            .find(|finding| finding.name == name)
            .map(|finding| (finding.effort, finding.place.clone()))
    }

    #[test]
    fn a_tauri_2_project_is_sorted_by_the_work_it_leaves() -> Result<(), Failure> {
        let scratch = Scratch::new("migrate-tauri-2")?;
        scratch.write(
            "src-tauri/tauri.conf.json",
            r#"{ "productName": "My Notes", "version": "1.2.0", "identifier": "com.example.notes",
                "app": { "windows": [{ "title": "Notes", "width": 800, "height": 600, "decorations": false }],
                         "trayIcon": { "iconPath": "icons/icon.png" } } }"#,
        )?;
        scratch.write(
            "src-tauri/Cargo.toml",
            "[dependencies]\ntauri = \"2\"\ntauri-plugin-fs = \"2\"\ntauri-plugin-updater = \"2\"\n",
        )?;
        scratch.write(
            "src-tauri/src/lib.rs",
            "// #[tauri::command]\n#[tauri::command]\nasync fn greet(name: &str) -> String {\n}\n",
        )?;
        scratch.write("package.json", r#"{ "dependencies": { "react": "19" } }"#)?;
        scratch.write("tsconfig.json", "{}")?;
        scratch.write(
            "src/main.ts",
            "import { invoke } from \"@tauri-apps/api/core\";\nimport { readTextFile, copyFile } from '@tauri-apps/plugin-fs';\ninvoke<string>(\"greet\", { name });\n",
        )?;
        scratch.write(
            "node_modules/x/index.js",
            "import { emit } from '@tauri-apps/api/event';",
        )?;

        let found = survey(scratch.path()).map_err(|error| fail("a survey", error))?;
        assert_eq!(
            effort(&found, "readTextFile"),
            Some((Effort::Same, "src/main.ts:2".to_owned()))
        );
        assert_eq!(
            effort(&found, "invoke"),
            Some((Effort::Changes, "src/main.ts:1".to_owned()))
        );
        assert_eq!(
            effort(&found, "greet"),
            Some((Effort::ByHand, "src-tauri/src/lib.rs:3".to_owned()))
        );
        assert_eq!(
            effort(&found, "copyFile").map(|found| found.0),
            Some(Effort::Missing)
        );
        assert_eq!(
            effort(&found, "tray icon").map(|found| found.0),
            Some(Effort::Missing)
        );
        assert_eq!(
            effort(&found, "tauri-plugin-updater").map(|found| found.0),
            Some(Effort::Missing)
        );
        ensure!(effort(&found, "emit").is_none(), "emit is not the page's");
        assert_eq!(found.unread, Vec::<String>::new());
        ensure!(
            found.settings.contains(&(
                "window".to_owned(),
                "\"Notes\", 800 × 600, decorations: false".to_owned()
            )),
            "the window's shape is read: {:?}",
            found.settings
        );
        ensure!(
            found.settings.contains(&(
                "start with".to_owned(),
                "lepton new \"My Notes\" --template react-ts --identifier com.example.notes --plugins fs".to_owned()
            )),
            "the new project's command is given: {:?}",
            found.settings
        );
        Ok(())
    }

    #[test]
    fn a_tauri_1_project_is_read_from_its_own_places() -> Result<(), Failure> {
        let scratch = Scratch::new("migrate-tauri-1")?;
        scratch.write(
            "src-tauri/tauri.conf.json",
            r#"{ "package": { "productName": "Old" }, "tauri": { "bundle": { "identifier": "com.example.old" },
                "systemTray": { "iconPath": "i.png" }, "windows": [{}, {}] } }"#,
        )?;
        scratch.write("src-tauri/Cargo.toml", "[dependencies]\n")?;
        scratch.write(
            "src-tauri/src/main.rs",
            "#[tauri::command]\nfn ocr() {}\n#[tauri::command]\nfn ocr() {}\n",
        )?;
        scratch.write(
            "src/a.js",
            "import * as fs from '@tauri-apps/api/fs';\nimport { register } from '@tauri-apps/api/globalShortcut';\nimport { invoke, dialog } from '@tauri-apps/api';\ndialog.save(); invoke('x');\nimport { sendNotification } from '@tauri-apps/api/notification';\nfs.readBinaryFile('x'); offs.nothing();\n",
        )?;
        let found = survey(scratch.path()).map_err(|error| fail("a survey", error))?;
        assert_eq!(
            found.settings.first(),
            Some(&("productName".to_owned(), "Old".to_owned()))
        );
        assert_eq!(
            effort(&found, "readBinaryFile").map(|found| found.0),
            Some(Effort::Changes)
        );
        ensure!(
            effort(&found, "nothing").is_none(),
            "nothing is not the page's"
        );
        assert_eq!(
            effort(&found, "tauri-plugin-global-shortcut").map(|found| found.0),
            Some(Effort::Missing)
        );
        assert_eq!(
            effort(&found, "tauri-plugin-notification").map(|found| found.0),
            Some(Effort::Changes)
        );
        assert_eq!(
            effort(&found, "more windows").map(|found| found.0),
            Some(Effort::Missing)
        );
        assert_eq!(
            effort(&found, "tray icon").map(|found| found.0),
            Some(Effort::Missing)
        );
        for name in ["invoke", "save"] {
            assert_eq!(
                effort(&found, name).map(|found| found.0),
                Some(Effort::Changes)
            );
        }
        let ocr = found
            .findings
            .iter()
            .filter(|finding| finding.name == "ocr")
            .count();
        assert_eq!(ocr, 1);
        ensure!(
            found.caution.is_some(),
            "a project that names no version is said"
        );
        Ok(())
    }

    #[test]
    fn a_directory_without_tauri_says_so() -> Result<(), Failure> {
        let scratch = Scratch::new("migrate-none")?;
        let error = survey(scratch.path())
            .err()
            .ok_or_else(|| fail("an error", "a survey"))?;
        ensure!(
            error.to_string().starts_with("no Tauri project here"),
            "{error}"
        );
        scratch.write("src-tauri/Tauri.toml", "")?;
        let error = survey(scratch.path())
            .err()
            .ok_or_else(|| fail("an error", "a survey"))?;
        ensure!(error.to_string().contains("TOML or JSON5"), "{error}");
        Ok(())
    }

    #[test]
    fn plugins_are_read_from_every_way_to_name_a_crate() -> Result<(), Failure> {
        assert_eq!(
            crate_plugins("tauri-plugin-fs = \"2\"\ntauri-plugin-os.workspace = true\n[dependencies.tauri-plugin-sql]\n# tauri-plugin-store\n")
                .into_iter()
                .collect::<Vec<_>>(),
            vec!["fs", "os", "sql"]
        );
        Ok(())
    }
}
