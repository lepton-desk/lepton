//! What a new Lepton project takes from a Wails one (`migrate_move.rs` writes it).
//!
//! A Wails project keeps its page in a directory of its own, `frontend`, with its own
//! `package.json`: that directory is the new project, and the Go code around it stays.

use std::collections::BTreeSet;
use std::path::Path;

use lepton_template_injector::{Language, Manifest};
use serde_json::Value;

use super::migrate::{Effort, Survey};
use super::migrate_move::{Command, Project, command_name};
use super::migrate_package::Scripts;
use super::migrate_source::is_word;
use super::migrate_tauri_project::{json, target};
use super::migrate_wails_go::{Method, Shape, constructed, text};

/// Wails' own windows when the code gives no size: 2, and 3.
const SIZES: [(u32, u32); 2] = [(1024, 768), (800, 600)];

/// The plugins a note of the report can name, as `lepton new` names them.
const PLUGINS: [&str; 4] = ["fs", "dialog", "clipboard", "os"];

/// `None` when the page's directory is not found.
pub fn project(
    root: &Path,
    major: u64,
    go: &[(String, String)],
    shape: &Shape,
    methods: &[Method],
    survey: &Survey,
) -> Option<Project> {
    let config = json(&root.join("wails.json"));
    let word = |key: &str| {
        config
            .get(key)
            .and_then(Value::as_str)
            .filter(|text| !text.trim().is_empty())
    };
    let embedded = embedded(go);
    let directory = directory(root, word("frontend:dir"), &embedded)?;
    let from = root.join(&directory);
    let package = json(&from.join("package.json"));

    let setting = |label: &str| {
        let mut settings = survey.settings.iter();
        settings
            .find(|(name, _)| name == label)
            .map(|(_, value)| value.clone())
    };
    let mut manifest = Manifest::new(&setting("productName").unwrap_or_else(|| named(root, go)));
    if let Some(identifier) = setting("identifier") {
        manifest.channel_name = format!("/lepton-{identifier}");
        manifest.identifier = identifier;
    }
    if let Some(version) = setting("version") {
        manifest.version = version.trim_start_matches('v').to_owned();
    }
    let mut notes = Vec::new();
    let size = SIZES[usize::from(major != 2)];
    (manifest.window_width, manifest.window_height) = shape.size.unwrap_or(size);
    if shape.size.is_none() {
        notes.push(format!(
            "The window's size is not written as numbers in the Go code: `window` in \
             `lepton.config.json` has Wails' own, {} × {}.",
            size.0, size.1
        ));
    }
    if let Some(title) = shape.title.as_ref().filter(|title| !title.is_empty()) {
        manifest.window_title.clone_from(title);
    }
    let (target, dev_args) = target(&package);
    manifest.target = target;
    manifest.language = if from.join("tsconfig.json").exists() {
        Language::TypeScript
    } else {
        Language::JavaScript
    };
    manifest.plugins = PLUGINS
        .into_iter()
        .filter(|name| {
            let package = format!("@lepton-desk/plugin-{name}");
            survey
                .findings
                .iter()
                .any(|finding| finding.effort == Effort::Changes && finding.note.contains(&package))
        })
        .collect();

    let scripts = Scripts {
        dev: word("frontend:dev:watcher").map(str::to_owned),
        build: word("frontend:build").map(str::to_owned),
    };
    let bundled = scripts.build.is_some() || package.pointer("/scripts/build").is_some();
    let inside = embedded.iter().find_map(|path| below(path, &directory));
    let (dist, page) = match inside {
        Some(page) if !bundled && from.join(&page).join("index.html").is_file() => (None, page),
        Some(page) if page != "." => (Some(page), String::new()),
        _ => {
            notes.push(
                "Where the page is built to was not read from a `//go:embed` line: check \
                 `frontend.dist` in `lepton.config.json`."
                    .to_owned(),
            );
            (Some("dist".to_owned()), String::new())
        }
    };
    if directory == "." {
        notes.push("The page is the whole project's directory: Go files were copied too.".into());
    } else {
        notes.push(format!(
            "Only `{directory}` was copied, and it is the top of the new project. The Go code \
             and everything else around it stay in the old one."
        ));
    }
    notes.extend(generated(root, &from, major, word("wailsjsdir")));

    Some(Project {
        manifest,
        decorated: !shape.frameless,
        from,
        dist,
        page,
        scripts,
        dev_args,
        // The Go code is around the page, not in it.
        backend: root.to_path_buf(),
        language: "Go",
        icon: Some(root.join("build/appicon.png")).filter(|icon| icon.is_file()),
        // Its command comes with Go, not from npm.
        tool: ("", "wails"),
        commands: commands(methods),
        notes,
    })
}

/// The name in Wails 3's own options, or the Go module's.
fn named(root: &Path, go: &[(String, String)]) -> String {
    let options = go
        .iter()
        .find_map(|(_, code)| constructed(code, "application.Options{"));
    let module = || {
        let text = std::fs::read_to_string(root.join("go.mod")).ok()?;
        let path = text.lines().find_map(|line| line.strip_prefix("module "))?;
        path.trim().rsplit('/').next().map(str::to_owned)
    };
    options
        .and_then(|options| text(options, "Name"))
        .filter(|name| !name.is_empty())
        .or_else(module)
        .unwrap_or_else(|| "App".to_owned())
}

/// The page calls its Go methods through files Wails writes. A build without them fails.
fn generated(root: &Path, from: &Path, major: u64, named: Option<&str>) -> Option<String> {
    let (name, make) = if major == 2 {
        ("wailsjs", "wails generate module")
    } else {
        ("bindings", "wails3 generate bindings")
    };
    let place = named.map_or_else(|| from.to_path_buf(), |path| root.join(path));
    if from.join(name).is_dir() {
        Some(format!(
            "`{name}` holds the calls Wails wrote for the Go methods. The page builds with it; \
             take it out when no source imports it."
        ))
    } else {
        Some(format!(
            "`{name}`, which Wails writes for the page, was not in {}: the page does not build \
             until its imports of it are changed. To have it while you move, run `{make}` in the \
             old project and copy it here.",
            if place == *from {
                "the page's directory"
            } else {
                "the copied directory"
            }
        ))
    }
}

/// Every path of a `//go:embed` line, from the project's top.
fn embedded(go: &[(String, String)]) -> Vec<String> {
    let mut out = Vec::new();
    for (place, code) in go {
        let here = place
            .rsplit_once('/')
            .map_or("", |(directory, _)| directory);
        for line in code.lines() {
            let Some(paths) = line.strip_prefix("//go:embed ") else {
                continue;
            };
            for path in paths.split_whitespace() {
                let path = path.trim_matches('"').trim_start_matches("all:");
                let path = path.trim_end_matches("/*").trim_end_matches('/');
                if path.contains('*') {
                    continue;
                }
                out.push(if here.is_empty() {
                    path.to_owned()
                } else {
                    format!("{here}/{path}")
                });
            }
        }
    }
    out
}

/// `path` as seen from `directory`; `None` when it is not in it.
fn below(path: &str, directory: &str) -> Option<String> {
    if directory == "." {
        return Some(path.to_owned());
    }
    let rest = path.strip_prefix(directory)?;
    match rest.strip_prefix('/') {
        Some(rest) => Some(rest.to_owned()),
        None => rest.is_empty().then(|| ".".to_owned()),
    }
}

/// Where the page's project is: what `wails.json` names, `frontend`, or the nearest directory
/// with a `package.json` above what the Go code embeds.
fn directory(root: &Path, named: Option<&str>, embedded: &[String]) -> Option<String> {
    let is_page = |path: &str| {
        let path = root.join(path);
        path.join("package.json").is_file() || path.join("index.html").is_file()
    };
    if let Some(named) = named {
        let named = named.replace('\\', "/");
        let named = named.trim_start_matches("./").trim_end_matches('/');
        // A directory out of the project is not the project's to move.
        let outside = named.starts_with('/') || named.contains(':') || named.contains("..");
        return (!outside && root.join(named).is_dir()).then(|| {
            if named.is_empty() {
                ".".to_owned()
            } else {
                named.to_owned()
            }
        });
    }
    if is_page("frontend") {
        return Some("frontend".to_owned());
    }
    let above = |path: &String| {
        Path::new(path)
            .ancestors()
            .map(|path| path.to_string_lossy().replace('\\', "/"))
            .find(|path| !path.is_empty() && root.join(path).join("package.json").is_file())
    };
    embedded
        .iter()
        .find_map(above)
        .or_else(|| {
            // No bundler: `frontend/src`, or `frontend/dist` written by hand.
            let page = embedded.iter().find(|path| is_page(path))?;
            Some(page.split('/').next()?.to_owned())
        })
        .or_else(|| is_page(".").then(|| ".".to_owned()))
}

/// The methods the page names, each with a name of its own: `Greet` is `greet`, and `Start`
/// of two services is `clientStart` and `serverStart`.
fn commands(methods: &[Method]) -> Vec<Command> {
    let named: Vec<&Method> = methods.iter().filter(|method| method.called).collect();
    let short = |method: &Method| lowered(&method.name);
    let mut taken = BTreeSet::new();
    named
        .iter()
        .map(|method| {
            let name = command_name(&short(method));
            let alone = named
                .iter()
                .filter(|other| command_name(&short(other)) == name)
                .count()
                == 1;
            let mut function = if alone {
                short(method)
            } else {
                format!("{}{}", lowered(&method.of), method.name)
            };
            let base = function.clone();
            let mut next = 2;
            while !taken.insert(command_name(&function)) {
                function = format!("{base}{next}");
                next += 1;
            }
            Command {
                name: format!("{}.{}", method.of, method.name),
                function,
                signature: method.signature.clone(),
                place: method.place.clone(),
            }
        })
        .collect()
}

/// `Greet` as `greet`, `URLFor` as `urlFor`, `OS` as `os`; what ASCII cannot name is `_`.
fn lowered(name: &str) -> String {
    let letters: Vec<char> = name.chars().filter(|c| is_word(*c)).collect();
    let capitals = letters.iter().take_while(|c| c.is_uppercase()).count();
    let first = if capitals > 1 && capitals < letters.len() {
        capitals - 1
    } else {
        capitals
    };
    letters
        .into_iter()
        .enumerate()
        .map(|(index, c)| match c {
            c if !c.is_ascii() => '_',
            c if index < first => c.to_ascii_lowercase(),
            c => c,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{below, commands, embedded, lowered, named};
    use crate::commands::migrate_move::{command_name, write};
    use crate::commands::migrate_wails::survey;
    use crate::commands::migrate_wails_go::Method;
    use lepton_orchestrator::testing::{Failure, Scratch, fail};
    use lepton_orchestrator::{assert_eq, ensure};

    #[test]
    fn go_names_become_zigs() -> Result<(), Failure> {
        for (go, zig, lepton) in [
            ("Greet", "greet", "app.greet"),
            ("URLFor", "urlFor", "app.url_for"),
            ("OS", "os", "app.os"),
            ("SaveLastDB", "saveLastDB", "app.save_last_db"),
        ] {
            assert_eq!(lowered(go), zig);
            assert_eq!(command_name(&lowered(go)), lepton);
        }
        Ok(())
    }

    #[test]
    fn two_services_methods_do_not_share_a_name() -> Result<(), Failure> {
        let method = |of: &str, name: &str, called| Method {
            of: of.to_owned(),
            name: name.to_owned(),
            signature: String::new(),
            place: String::new(),
            called,
        };
        let made = commands(&[
            method("Client", "Start", true),
            method("server", "Start", true),
            method("server", "Stop", true),
            method("server", "Close", false),
            method("server", "GetURL", true),
            method("server", "GetUrl", true),
        ]);
        let names: Vec<&str> = made.iter().map(|c| c.function.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "clientStart",
                "serverStart",
                "stop",
                "serverGetURL",
                "serverGetUrl2"
            ]
        );
        Ok(())
    }

    #[test]
    fn a_name_is_the_applications_or_the_modules() -> Result<(), Failure> {
        let scratch = Scratch::new("migrate-wails-name")?;
        scratch.write("go.mod", "module example.com/x/notes\n")?;
        assert_eq!(named(scratch.path(), &[]), "notes");
        let code = "application.New(application.Options{\n\tName: \"My Notes\",\n})";
        let go = [("main.go".to_owned(), code.to_owned())];
        assert_eq!(named(scratch.path(), &go), "My Notes");
        Ok(())
    }

    #[test]
    fn what_go_embeds_is_read_from_the_page() -> Result<(), Failure> {
        let go = [(
            "cmd/main.go".to_owned(),
            "//go:embed all:ui/dist a/*.json\nvar x embed.FS\n//go:embed \"ui/*\"\n".to_owned(),
        )];
        assert_eq!(embedded(&go), vec!["cmd/ui/dist", "cmd/ui"]);
        assert_eq!(below("ui/dist", "ui").as_deref(), Some("dist"));
        assert_eq!(below("ui", "ui").as_deref(), Some("."));
        assert_eq!(below("uis", "ui"), None::<String>);
        Ok(())
    }

    #[test]
    fn a_page_is_moved_without_the_go_around_it() -> Result<(), Failure> {
        let scratch = Scratch::new("migrate-wails-into")?;
        for (path, text) in [
            (
                "old/go.mod",
                "module x\nrequire github.com/wailsapp/wails/v2 v2.17.8\n",
            ),
            (
                "old/wails.json",
                r#"{ "name": "notes", "frontend:build": "npm run build",
                    "info": { "productVersion": "1.4.0" } }"#,
            ),
            (
                "old/main.go",
                "package main\n\n//go:embed all:frontend/out\nvar assets embed.FS\n\nfunc main() {\n\twails.Run(&options.App{\n\t\tWidth: 640,\n\t\tHeight: 480,\n\t\tBind: []interface{}{&App{}},\n\t})\n}\n\ntype App struct{}\n\nfunc (a *App) Greet(\n\tname string,\n) string {\n}\n\nfunc (a *App) Unused() {}\n",
            ),
            (
                "old/frontend/package.json",
                r#"{ "scripts": { "dev": "vite", "build": "vite build" } }"#,
            ),
            (
                "old/frontend/src/main.js",
                "import {Greet} from '../wailsjs/go/main/App';\nimport {ClipboardGetText} from '../wailsjs/runtime';\n",
            ),
            ("old/frontend/out/index.html", "built"),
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
        write(&root, &into, &found, &project).map_err(|error| fail("a move", error))?;
        let read = |path: &str| std::fs::read_to_string(into.join(path)).unwrap_or_default();
        for path in ["go.mod", "main.go", "out", "frontend"] {
            ensure!(!into.join(path).exists(), "{path} stays");
        }
        for (path, text) in [
            ("src/main.js", "wailsjs/go/main/App"),
            ("package.json", "\"build\": \"vite build\""),
            ("package.json", "\"@lepton-desk/plugin-clipboard\""),
            ("lepton.config.json", "\"app.greet\""),
            ("lepton.config.json", "\"dist\": \"out\""),
            ("lepton.config.json", "\"width\": 640"),
            ("lepton.config.json", "\"version\": \"1.4.0\""),
            ("src-lepton/commands.zig", "had in Go"),
            (
                "src-lepton/commands.zig",
                "/// `func (a *App) Greet( name string, ) string`\npub fn greet(",
            ),
            (
                "MIGRATION.md",
                "- [ ] `App.Greet`: `invoke(\"app.greet\", bytes)`",
            ),
            ("MIGRATION.md", "- [ ] `App.Unused`: not named in the page"),
            ("MIGRATION.md", "wails generate module"),
        ] {
            ensure!(
                read(path).contains(text),
                "{path} should have {text}: {}",
                read(path)
            );
        }
        ensure!(
            !read("lepton.config.json").contains("app.unused"),
            "what the page does not call is no command"
        );
        ensure!(root.join("main.go").is_file(), "the old one stays");
        Ok(())
    }
}
