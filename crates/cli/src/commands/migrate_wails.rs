//! Reading a Wails 2 or 3 project for `lepton migrate wails`.
//!
//! Read as text: `go.mod` for the version, `wails.json` (2) or `build/config.yml` (3) for
//! what the application is called, the Go code for its window and for the methods it gives
//! the page (`migrate_wails_go.rs`), and what the page takes from Wails' runtime: functions
//! by name in 2 (`WindowMinimise`), members of an object in 3 (`Window.Minimise`).

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::Value;

use super::CliError;
use super::migrate::{Effort, Finding, Survey};
use super::migrate_source::{clauses, is_word, members, page_sources, read, sources};
use super::migrate_wails_go::{
    BACKEND, MODULE, Method, SERVICES, bound, direct, position, wails, window,
};
use super::migrate_wails_names::{SECOND, THIRD};
use super::migrate_wails_project::project;

/// The major versions there are names for.
const KNOWN: [u64; 2] = [2, 3];

/// Wails 2's runtime, as Go imports it.
const RUNTIME: &str = "\"github.com/wailsapp/wails/v2/pkg/runtime\"";

/// Wails 3's plugin for Vite.
const PLUGIN: &str = "@wailsio/runtime/plugins/vite";

/// What the binding generators write: calls of the page's own Go methods, not the page.
const GENERATED: [&str; 2] = ["wailsjs/", "bindings/"];

/// Reads the project at `root`.
pub fn survey(root: &Path) -> Result<Survey, CliError> {
    let path = root.join("go.mod");
    let module = std::fs::read_to_string(&path).map_err(|error| {
        CliError::Invalid(format!(
            "no Wails project here: could not read {}: {error}",
            path.display()
        ))
    })?;
    let Some((major, version)) = wails(&module) else {
        return Err(CliError::Invalid(format!(
            "no Wails project here: {} does not require {MODULE}",
            path.display()
        )));
    };
    let mut survey = Survey::default();
    survey.settings.push(("wails".to_owned(), version.clone()));
    if !KNOWN.contains(&major) {
        survey.caution = Some(format!(
            "this report knows Wails 2 and 3, not {version}: names that changed since are \
             missing or wrong below"
        ));
    }
    let go: Vec<(String, String)> = sources(root, &["go"], root, &mut survey.unread)
        .into_iter()
        .filter(|(place, _)| !place.ends_with("_test.go") && !in_directory(place, "vendor/"))
        .map(|(place, code)| (place, plain_runtime(code)))
        .collect();
    let page: Vec<(String, String)> = page_sources(root, &mut survey.unread)
        .into_iter()
        .filter(|(place, _)| !GENERATED.iter().any(|made| in_directory(place, made)))
        .collect();

    if major == 2 {
        second_settings(root, &mut survey);
    } else {
        third_settings(root, &mut survey);
    }
    let shape = window(&go);
    if let Some(words) = shape.words() {
        survey.settings.push(("window".to_owned(), words));
    }
    let requires = direct(&module);
    if requires > 0 {
        survey.settings.push((
            "go modules".to_owned(),
            format!("{requires} besides Wails; what they do is Zig's, or the page's"),
        ));
    }
    from_page(&page, major, &mut survey);
    from_go(&go, &mut survey);
    let methods = methods(&go, &page, &mut survey);
    if root.join("build/appicon.png").exists() {
        survey.findings.push(Finding {
            effort: Effort::Changes,
            name: "icons".to_owned(),
            note: "lepton icon build/appicon.png draws every size".to_owned(),
            place: "build/appicon.png".to_owned(),
        });
    }
    survey.project = project(root, major, &go, &shape, &methods, &survey);
    Ok(survey)
}

/// Go code that calls Wails 2's runtime package `runtime`, whatever it imports it as.
fn plain_runtime(code: String) -> String {
    let alias = code.lines().find_map(|line| {
        let before = line.trim().strip_suffix(RUNTIME)?;
        let alias = before.trim_start_matches("import").trim();
        (!alias.is_empty()).then(|| alias.to_owned())
    });
    match alias {
        Some(alias) => code.replace(&format!("{alias}."), "runtime."),
        None => code,
    }
}

fn in_directory(place: &str, directory: &str) -> bool {
    place.starts_with(directory) || place.contains(&format!("/{directory}"))
}

fn second_settings(root: &Path, survey: &mut Survey) {
    let Some(config) = read(&root.join("wails.json"), root, &mut survey.unread) else {
        return;
    };
    let config: Value = match serde_json::from_str(config.trim_start_matches('\u{feff}')) {
        Ok(config) => config,
        Err(error) => {
            survey.unread.push(format!("wails.json: {error}"));
            return;
        }
    };
    let word = |path: &str| config.pointer(path).and_then(Value::as_str);
    let name = word("/info/productName").or_else(|| word("/name"));
    for (label, value) in [
        ("productName", name),
        ("version", word("/info/productVersion")),
    ] {
        if let Some(value) = value {
            survey.settings.push((label.to_owned(), value.to_owned()));
        }
    }
    let schemes = config
        .pointer("/info/protocols")
        .and_then(Value::as_array)
        .is_some_and(|list| !list.is_empty());
    let files = config
        .pointer("/info/fileAssociations")
        .and_then(Value::as_array)
        .is_some_and(|list| !list.is_empty());
    associations(schemes, files, "wails.json", survey);
}

fn third_settings(root: &Path, survey: &mut Survey) {
    const CONFIG: &str = "build/config.yml";
    let path = root.join(CONFIG);
    if !path.exists() {
        return;
    }
    let Some(config) = read(&path, root, &mut survey.unread) else {
        return;
    };
    for (key, label) in [
        ("productName", "productName"),
        ("productIdentifier", "identifier"),
        ("version", "version"),
    ] {
        if let Some(value) = info(&config, key) {
            survey.settings.push((label.to_owned(), value));
        }
    }
    let listed = |key: &str| {
        let mut lines = config.lines().skip_while(|line| line.trim_end() != key);
        lines.next();
        lines
            .find(|line| !line.trim().is_empty() && !line.trim_start().starts_with('#'))
            .is_some_and(|line| line.trim_start().starts_with("- "))
    };
    associations(
        listed("protocols:"),
        listed("fileAssociations:"),
        CONFIG,
        survey,
    );
}

/// `key` under `info:` of `build/config.yml`: a plain `key: "value"`.
fn info(config: &str, key: &str) -> Option<String> {
    let mut lines = config.lines();
    lines.find(|line| line.trim_end() == "info:")?;
    let line = lines
        .take_while(|line| line.is_empty() || line.starts_with([' ', '\t', '#']))
        .find_map(|line| line.trim().strip_prefix(key)?.strip_prefix(':'))?
        .trim();
    let value = match line.chars().next()? {
        quote @ ('"' | '\'') => line[1..].split(quote).next()?,
        _ => line.split(" #").next()?.trim(),
    };
    (!value.is_empty()).then(|| value.to_owned())
}

fn associations(schemes: bool, files: bool, place: &str, survey: &mut Survey) {
    if schemes {
        survey.findings.push(Finding {
            effort: Effort::Changes,
            name: "protocols".to_owned(),
            note: "deepLinks in lepton.config.json".to_owned(),
            place: place.to_owned(),
        });
    }
    if files {
        survey.findings.push(Finding {
            effort: Effort::Missing,
            name: "fileAssociations".to_owned(),
            note: "no file types yet".to_owned(),
            place: place.to_owned(),
        });
    }
}

/// What the page takes from Wails' runtime, each once, where it is first.
fn from_page(page: &[(String, String)], major: u64, survey: &mut Survey) {
    let mut calls: BTreeMap<String, String> = BTreeMap::new();
    for (place, code) in page {
        let mut add = |name: String, line: usize| {
            calls
                .entry(name)
                .or_insert_with(|| format!("{place}:{line}"));
        };
        if major == 2 {
            for clause in clauses(code, "wailsjs/runtime") {
                for name in clause.names {
                    // Functions have capitals here: a type is what is neither known nor called.
                    let called = SECOND.iter().any(|(known, _, _)| *known == name.imported)
                        || calls_it(code, &name.local);
                    if called || !name.maybe_type {
                        add(name.imported, clause.line);
                    }
                }
            }
            for name in members(code, "window.runtime") {
                let line = position(code, &format!("window.runtime.{name}"));
                add(name, line);
            }
        } else {
            for clause in clauses(code, "@wailsio/runtime") {
                for object in clause.names {
                    let used = members(code, &object.local);
                    if used.is_empty() && !object.maybe_type {
                        add(object.imported, clause.line);
                        continue;
                    }
                    for member in used {
                        let line = position(code, &format!("{}.{member}", object.local));
                        add(format!("{}.{member}", object.imported), line);
                    }
                }
            }
        }
    }
    let names = if major == 2 { SECOND } else { THIRD };
    if let Some((place, code)) = page.iter().find(|(_, code)| code.contains(PLUGIN)) {
        survey.findings.push(Finding {
            effort: Effort::Changes,
            name: PLUGIN.to_owned(),
            note: "take it out of Vite's plugins: without Wails' generated files it stops the \
                   build"
                .to_owned(),
            place: format!("{place}:{}", position(code, PLUGIN)),
        });
    }
    for (name, place) in calls {
        let (effort, note) = known(names, &name);
        survey.findings.push(Finding {
            effort,
            name,
            note: note.to_owned(),
            place,
        });
    }
}

/// `name` in a table; an entry `Screens.` stands for all of its members.
fn known(names: &[(&str, Effort, &'static str)], name: &str) -> (Effort, &'static str) {
    names
        .iter()
        .find(|(known, _, _)| {
            *known == name || (known.ends_with('.') && format!("{name}.").starts_with(known))
        })
        .map_or(
            (Effort::Missing, "no counterpart known"),
            |(_, effort, note)| (*effort, *note),
        )
}

/// What the Go code asks of Wails that is not a method of the page's.
fn from_go(go: &[(String, String)], survey: &mut Survey) {
    let first = |word: &str| {
        go.iter().find_map(|(place, code)| {
            code.lines()
                .position(|line| !line.trim_start().starts_with("//") && line.contains(word))
                .map(|line| format!("{place}:{}", line + 1))
        })
    };
    for (name, words, effort, note) in BACKEND {
        if let Some(place) = words.iter().find_map(|word| first(word)) {
            survey.findings.push(Finding {
                effort: *effort,
                name: (*name).to_owned(),
                note: (*note).to_owned(),
                place,
            });
        }
    }
    for (name, effort, note) in SERVICES {
        if let Some(place) = first(&format!("{MODULE}/v3/pkg/services/{name}\"")) {
            survey.findings.push(Finding {
                effort: *effort,
                name: format!("services/{name}"),
                note: (*note).to_owned(),
                place,
            });
        }
    }
    // Wails 2's runtime has the page's functions for Go too.
    for (place, code) in go {
        if !code.contains(RUNTIME) {
            continue;
        }
        for name in members(code, "runtime") {
            let elsewhere = name.starts_with("Events") || name.starts_with("Log");
            let named = survey.findings.iter().any(|finding| finding.name == name);
            if let Some((_, effort, note)) = SECOND.iter().find(|(known, _, _)| *known == name)
                && !elsewhere
                && !named
            {
                let line = position(code, &format!("runtime.{name}"));
                survey.findings.push(Finding {
                    effort: *effort,
                    name,
                    note: (*note).to_owned(),
                    place: format!("{place}:{line}"),
                });
            }
        }
    }
    let windows: usize = go
        .iter()
        .flat_map(|(_, code)| code.lines())
        .filter(|line| !line.trim_start().starts_with("//"))
        .filter(|line| line.contains(".Window.New") || line.contains(".NewWebviewWindow"))
        .count();
    if windows > 1 {
        survey.findings.push(Finding {
            effort: Effort::Missing,
            name: "more windows".to_owned(),
            note: format!(
                "made in {windows} places; Lepton opens one, and window.open for the app's own pages"
            ),
            place: String::new(),
        });
    }
}

/// The Go methods the page can call: each is a Zig command.
fn methods(go: &[(String, String)], page: &[(String, String)], survey: &mut Survey) -> Vec<Method> {
    let mut found = bound(go);
    for unknown in found.unknown {
        survey.unread.push(unknown);
    }
    for method in &mut found.methods {
        method.called = page.iter().any(|(_, code)| says(code, &method.name));
        survey.findings.push(Finding {
            effort: Effort::ByHand,
            name: format!("{}.{}", method.of, method.name),
            note: if method.called {
                ""
            } else {
                "not named in the page"
            }
            .to_owned(),
            place: method.place.clone(),
        });
    }
    found.methods
}

/// Whether `code` has `name(`, not as the end of a longer name.
fn calls_it(code: &str, name: &str) -> bool {
    code.match_indices(&format!("{name}("))
        .any(|(at, _)| !code[..at].chars().next_back().is_some_and(is_word))
}

/// Whether `code` has `name` as a word of its own.
fn says(code: &str, name: &str) -> bool {
    code.match_indices(name).any(|(at, _)| {
        !code[..at].chars().next_back().is_some_and(is_word)
            && !code[at + name.len()..].chars().next().is_some_and(is_word)
    })
}

#[cfg(test)]
mod tests {
    use super::super::migrate::{Effort, Survey};
    use super::{info, survey};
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
    fn a_wails_2_project_is_read() -> Result<(), Failure> {
        let scratch = Scratch::new("migrate-wails-2")?;
        scratch.write(
            "go.mod",
            "module notes\n\nrequire (\n\tgithub.com/wailsapp/wails/v2 v2.17.8\n\tgithub.com/x/y v1.0.0\n\tgithub.com/x/z v1.0.0 // indirect\n)\n",
        )?;
        scratch.write(
            "wails.json",
            r#"{ "name": "notes", "info": { "productName": "Notes", "fileAssociations": [{ "ext": "n" }] } }"#,
        )?;
        scratch.write(
            "main.go",
            "package main\n\nfunc main() {\n\tapp := NewApp()\n\t// systray.Run()\n\terr := wails.Run(&options.App{\n\t\tTitle:     \"Notes\",\n\t\tWidth:     800,\n\t\tHeight:    600,\n\t\tFrameless: true,\n\t\tBind: []interface{}{\n\t\t\tapp,\n\t\t},\n\t})\n}\n",
        )?;
        scratch.write(
            "app.go",
            "package main\n\nimport wails \"github.com/wailsapp/wails/v2/pkg/runtime\"\n\ntype App struct{}\n\nfunc NewApp() *App {\n\treturn &App{}\n}\n\nfunc (a *App) startup(ctx context.Context) {}\n\nfunc (a *App) Greet(name string) string {\n\twails.EventsEmit(a.ctx, \"x\"); wails.WindowShow(a.ctx)\n}\n\nfunc (a *App) Unused() {}\n",
        )?;
        scratch.write("app_test.go", "package main\n\nfunc (a *App) Test() {}\n")?;
        scratch.write("frontend/package.json", "{}")?;
        scratch.write(
            "frontend/src/main.js",
            "import {Greet} from '../wailsjs/go/main/App';\nimport {\n  WindowMinimise as min,\n  EventsOn,\n  Size,\n} from '../wailsjs/runtime/runtime';\nwindow.runtime.WindowSetSize(1, 2);\n",
        )?;
        scratch.write(
            "frontend/wailsjs/runtime/runtime.js",
            "export function Quit() { window.runtime.Quit(); }\n",
        )?;

        let found = survey(scratch.path()).map_err(|error| fail("a survey", error))?;
        assert_eq!(found.caution, None::<String>);
        assert_eq!(found.unread, Vec::<String>::new());
        for (name, expected, place) in [
            ("WindowMinimise", Effort::Changes, "frontend/src/main.js:6"),
            ("EventsOn", Effort::Changes, "frontend/src/main.js:6"),
            ("WindowSetSize", Effort::Missing, "frontend/src/main.js:7"),
            ("App.Greet", Effort::ByHand, "app.go:13"),
            ("App.Unused", Effort::ByHand, "app.go:17"),
            ("events from Go", Effort::ByHand, "app.go:14"),
            ("WindowShow", Effort::Missing, "app.go:14"),
            ("fileAssociations", Effort::Missing, "wails.json"),
        ] {
            assert_eq!(effort(&found, name), Some((expected, place.to_owned())));
        }
        for name in ["Quit", "Size", "App.startup", "App.Test", "tray icon"] {
            ensure!(effort(&found, name).is_none(), "{name} is not to be moved");
        }
        for (label, value) in [
            ("productName", "Notes"),
            ("window", "\"Notes\", 800 × 600, decorations: false"),
        ] {
            ensure!(
                found
                    .settings
                    .contains(&(label.to_owned(), value.to_owned())),
                "{label} is read: {:?}",
                found.settings
            );
        }
        let project = found.project.ok_or_else(|| fail("a project", "none"))?;
        ensure!(!project.decorated, "the window has no title bar");
        assert_eq!(project.manifest.window_width, 800);
        Ok(())
    }

    #[test]
    fn a_wails_3_project_is_read() -> Result<(), Failure> {
        let scratch = Scratch::new("migrate-wails-3")?;
        scratch.write(
            "go.mod",
            "module notes\n\nrequire github.com/wailsapp/wails/v3 v3.2.0\n",
        )?;
        scratch.write(
            "build/config.yml",
            "version: '3'\n\ninfo:\n  # the name\n  productName: \"Notes\" # shown\n  version: 1.2.0\n\nfileAssociations:\n#  - ext: n\nprotocols:\n  - scheme: notes\n",
        )?;
        scratch.write(
            "main.go",
            "package main\n\nimport (\n\t\"github.com/wailsapp/wails/v3/pkg/services/kvstore\"\n)\n\nfunc main() {\n\tapp := application.New(application.Options{\n\t\tServices: []application.Service{\n\t\t\tapplication.NewService(&greet.Service{}),\n\t\t\tapplication.NewService(kvstore.New()),\n\t\t\tapplication.NewService(lost),\n\t\t},\n\t})\n\tapp.Window.New()\n\tapp.Window.NewWithOptions(application.WebviewWindowOptions{Title: \"x\"})\n}\n",
        )?;
        scratch.write(
            "internal/greet/greet.go",
            "package greet\n\ntype Service struct{}\n\nfunc (g *Service) Greet() {}\nfunc (g *Service) ServiceStartup() {}\n",
        )?;
        scratch.write(
            "frontend/src/main.ts",
            "import { Events, Window as W, Screens, WML } from \"@wailsio/runtime\";\nEvents.On(\"time\", () => W.Minimise());\nScreens.GetAll(); WML.Enable();\n",
        )?;
        let found = survey(scratch.path()).map_err(|error| fail("a survey", error))?;
        for (name, expected) in [
            ("Events.On", Effort::Changes),
            ("Screens.GetAll", Effort::Missing),
            ("Window.Minimise", Effort::Changes),
            ("WML.Enable", Effort::Missing),
            ("Service.Greet", Effort::ByHand),
            ("services/kvstore", Effort::Changes),
            ("more windows", Effort::Missing),
            ("protocols", Effort::Changes),
        ] {
            assert_eq!(effort(&found, name).map(|found| found.0), Some(expected));
        }
        ensure!(
            effort(&found, "fileAssociations").is_none(),
            "a commented list is empty"
        );
        ensure!(
            effort(&found, "Service.ServiceStartup").is_none(),
            "Wails calls it, not the page"
        );
        assert_eq!(found.unread.len(), 1);
        Ok(())
    }

    #[test]
    fn what_is_not_known_is_said() -> Result<(), Failure> {
        let scratch = Scratch::new("migrate-wails-none")?;
        let error = survey(scratch.path())
            .err()
            .ok_or_else(|| fail("an error", "a survey"))?;
        ensure!(
            error.to_string().starts_with("no Wails project here"),
            "{error}"
        );
        scratch.write("go.mod", "require github.com/wailsapp/wails/v4 v4.0.0\n")?;
        let found = survey(scratch.path()).map_err(|error| fail("a survey", error))?;
        ensure!(
            found
                .caution
                .as_ref()
                .is_some_and(|text| text.contains("not 4.0.0")),
            "a newer Wails is said"
        );
        assert_eq!(
            info(
                "info:\n  version: '1.0' # x\nother:\n  productName: y\n",
                "productName"
            ),
            None::<String>
        );
        Ok(())
    }
}
