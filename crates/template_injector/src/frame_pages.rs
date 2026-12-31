//! The files of a framework that brings its own pages and server: Astro, Next.js, Angular,
//! Leptos.
//!
//! A Vite template gets `index.html` and `src/main.*`; these frameworks have no such pair.
//! Astro renders `src/pages/*.astro`, Next.js `app/`, Angular `src/index.html` with a
//! bootstrapped component, Leptos a Rust program Trunk compiles from `index.html`. Each still gets every Lepton file a Vite project gets —
//! `lepton.ts`, `measures.ts`, the stylesheet, `src-lepton/` — and the same screen, in its
//! own form (measured in a window, 2026-10-19: the table filled from the shared channel
//! under `lepton run` and `lepton dev` for all three).

use crate::manifest::{Language, Manifest, Target, json_string};
use crate::plan::{Injection, Mode};

/// Whether `target` brings its own pages: no `index.html` is written for it.
pub fn own_pages(target: Target) -> bool {
    target.frontend().is_some()
}

/// Whether the plain-DOM `src/main.*` entry is part of the project. Astro's page loads it;
/// Next.js, Angular and Leptos start from their own files.
pub fn uses_plain_entry(target: Target) -> bool {
    !matches!(target, Target::Next | Target::Angular | Target::Leptos)
}

/// The framework's own files for `manifest`, or nothing for a Vite template.
pub fn injections(manifest: &Manifest) -> Vec<Injection> {
    let javascript = manifest.language == Language::JavaScript;
    let title = &manifest.window_title;
    let files: Vec<(String, String)> = match manifest.target {
        Target::Astro => vec![(
            String::from("src/pages/index.astro"),
            crate::assets::ASTRO_PAGE
                // The frontmatter's string, not the `{title}` expression in `<title>`.
                .replace("\"{title}\"", &json_string(title))
                .replace(
                    "\"../main.ts\"",
                    &format!("\"../main.{}\"", manifest.language.extension()),
                ),
        )],
        Target::Next => {
            let (jsx, layout, page, screen, app) = if javascript {
                (
                    "jsx",
                    crate::assets::JS_NEXT_LAYOUT,
                    crate::assets::JS_NEXT_PAGE,
                    crate::assets::JS_NEXT_SCREEN,
                    crate::assets::JS_REACT_SCREEN,
                )
            } else {
                (
                    "tsx",
                    crate::assets::NEXT_LAYOUT,
                    crate::assets::NEXT_PAGE,
                    crate::assets::NEXT_SCREEN,
                    crate::assets::REACT_SCREEN,
                )
            };
            vec![
                (
                    format!("app/layout.{jsx}"),
                    layout.replace("\"{title}\"", &json_string(title)),
                ),
                (format!("app/page.{jsx}"), page.to_owned()),
                (format!("src/Screen.{jsx}"), screen.to_owned()),
                // React's screen, as the React template has it.
                (format!("src/App.{jsx}"), app.to_owned()),
            ]
        }
        Target::Angular => vec![
            (
                String::from("src/index.html"),
                crate::assets::ANGULAR_INDEX.replace("{title}", &escape_html(title)),
            ),
            (
                String::from("src/main.ts"),
                crate::assets::ANGULAR_ENTRY.to_owned(),
            ),
            (
                String::from("src/app/app.ts"),
                crate::assets::ANGULAR_SCREEN.to_owned(),
            ),
        ],
        Target::Leptos => vec![
            (
                String::from("Cargo.toml"),
                crate::assets::LEPTOS_CARGO.to_owned(),
            ),
            (String::from("index.html"), leptos_index(manifest)),
            (
                String::from("src/main.rs"),
                crate::assets::LEPTOS_ENTRY.to_owned(),
            ),
            (
                String::from("src/app.rs"),
                crate::assets::LEPTOS_SCREEN.to_owned(),
            ),
            (
                String::from("src/lepton.rs"),
                crate::assets::LEPTOS_BINDING.to_owned(),
            ),
        ],
        _ => Vec::new(),
    };
    files
        .into_iter()
        .map(|(path, contents)| Injection {
            path,
            contents,
            mode: Mode::Write,
        })
        .collect()
}

/// Leptos's `index.html`: the SDK's modules and the chosen plugins', copied beside the page
/// and named in an import map, since no bundler resolves them.
fn leptos_index(manifest: &Manifest) -> String {
    const MODULES: [&str; 6] = ["app", "core", "download", "event", "permission", "window"];
    let mut imports: Vec<String> = MODULES
        .iter()
        .map(|name| format!("          \"@lepton-desk/api/{name}\": \"/sdk/api/{name}.js\""))
        .collect();
    let mut packages = vec!["api"];
    for name in &manifest.plugins {
        let Some(package) = crate::plugin_catalog::find(name)
            .and_then(|plugin| plugin.package.strip_prefix("@lepton-desk/"))
        else {
            continue;
        };
        imports.push(format!(
            "          \"@lepton-desk/{package}\": \"/sdk/{package}/index.js\""
        ));
        packages.push(package);
    }
    let copies: Vec<String> = packages
        .iter()
        .map(|package| {
            format!(
                "    <link data-trunk rel=\"copy-dir\" href=\"node_modules/@lepton-desk/{package}/dist\" data-target-path=\"sdk/{package}\" />"
            )
        })
        .collect();
    crate::assets::LEPTOS_INDEX
        .replace("{imports}", &imports.join(",\n"))
        .replace("{copies}", &copies.join("\n"))
        .replace("{title}", &escape_html(&manifest.window_title))
}

fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::{injections, own_pages, uses_plain_entry};
    use crate::manifest::{Language, Manifest, Target};
    use crate::plan::plan;
    use lepton_orchestrator::testing::Failure;
    use lepton_orchestrator::{assert_contains, assert_ok, ensure};

    fn manifest(target: Target, language: Language, title: &str) -> Manifest {
        let mut manifest = Manifest::new("notes");
        manifest.target = target;
        manifest.language = language;
        manifest.window_title = title.to_owned();
        manifest
    }

    fn paths(manifest: &Manifest) -> Result<Vec<String>, Failure> {
        let planned = assert_ok!(plan(manifest), "plans");
        Ok(planned
            .files
            .into_iter()
            .filter(|file| file.mode == crate::plan::Mode::Write)
            .map(|file| file.path)
            .collect())
    }

    #[test]
    fn a_framework_with_its_own_pages_gets_no_index_html() -> Result<(), Failure> {
        for (target, language, page) in [
            (Target::Astro, Language::TypeScript, "src/pages/index.astro"),
            (Target::Astro, Language::JavaScript, "src/pages/index.astro"),
            (Target::Next, Language::TypeScript, "app/page.tsx"),
            (Target::Next, Language::JavaScript, "app/page.jsx"),
            (Target::Angular, Language::TypeScript, "src/app/app.ts"),
        ] {
            ensure!(own_pages(target), "{target:?} has its own pages");
            let written = paths(&manifest(target, language, "Notes"))?;
            ensure!(
                !written.iter().any(|path| path == "index.html"),
                "{target:?}: {written:?}"
            );
            ensure!(
                written.iter().any(|path| path == page),
                "{target:?} lacks {page}: {written:?}"
            );
            ensure!(
                written.iter().any(|path| path.starts_with("src/lepton.")),
                "{target:?} lacks the binding: {written:?}"
            );
        }
        Ok(())
    }

    #[test]
    fn only_astro_keeps_the_plain_entry() -> Result<(), Failure> {
        let astro = paths(&manifest(Target::Astro, Language::JavaScript, "Notes"))?;
        ensure!(astro.iter().any(|path| path == "src/main.js"), "{astro:?}");
        ensure!(uses_plain_entry(Target::React), "a Vite template keeps it");
        let next = paths(&manifest(Target::Next, Language::TypeScript, "Notes"))?;
        ensure!(
            !next.iter().any(|path| path.starts_with("src/main.")),
            "{next:?}"
        );
        let angular = assert_ok!(
            plan(&manifest(Target::Angular, Language::TypeScript, "N")),
            "plans"
        );
        let entry = angular
            .files
            .iter()
            .filter(|file| file.path == "src/main.ts")
            .collect::<Vec<_>>();
        ensure!(
            entry.len() == 1,
            "one Angular entry, not two: {}",
            entry.len()
        );
        ensure!(
            entry
                .iter()
                .all(|file| file.contents.contains("bootstrapApplication")),
            "the Angular entry, not the plain one"
        );
        Ok(())
    }

    #[test]
    fn leptos_finds_the_sdk_and_the_chosen_plugins_without_a_bundler() -> Result<(), Failure> {
        let mut leptos = manifest(Target::Leptos, Language::JavaScript, "Notes & <beta>");
        leptos.plugins = vec!["fs"];
        let written = paths(&leptos)?;
        for path in [
            "Cargo.toml",
            "src/main.rs",
            "src/lepton.js",
            "src/measures.js",
        ] {
            ensure!(
                written.iter().any(|one| one == path),
                "no {path}: {written:?}"
            );
        }
        ensure!(
            !written.iter().any(|path| path == "src/main.js"),
            "{written:?}"
        );

        let page = super::leptos_index(&leptos);
        assert_contains!(&page, "<title>Notes &amp; &lt;beta&gt;</title>");
        assert_contains!(&page, "node_modules/@lepton-desk/plugin-fs/dist");
        let map = page
            .split_once("importmap\">")
            .and_then(|(_, rest)| rest.split_once("</script>"))
            .map(|(map, _)| map)
            .unwrap_or_default();
        let map: serde_json::Value = assert_ok!(serde_json::from_str(map), "an import map");
        // Every module the SDK's package.json exports is named.
        let package: serde_json::Value = assert_ok!(
            serde_json::from_str(include_str!("../../../packages/api/package.json")),
            "the SDK's package.json"
        );
        let exports = package["exports"].as_object().cloned().unwrap_or_default();
        for name in exports.keys().filter(|name| !name.ends_with(".json")) {
            let name = name.trim_start_matches("./");
            ensure!(
                map["imports"][format!("@lepton-desk/api/{name}")] == format!("/sdk/api/{name}.js"),
                "{name} is missing: {map}"
            );
        }
        ensure!(
            map["imports"]["@lepton-desk/plugin-fs"] == "/sdk/plugin-fs/index.js",
            "{map}"
        );
        Ok(())
    }

    #[test]
    fn the_title_is_escaped_for_each_page() -> Result<(), Failure> {
        let title = "Notes & \"Tasks\" <beta>";
        let astro = injections(&manifest(Target::Astro, Language::TypeScript, title));
        let page = &astro[0].contents;
        assert_contains!(page, r#"const title = "Notes & \"Tasks\" <beta>";"#);
        // Astro's own expression is left for Astro.
        assert_contains!(page, "<title>{title}</title>");
        assert_contains!(page, "import \"../main.ts\";");
        let astro_js = injections(&manifest(Target::Astro, Language::JavaScript, title));
        assert_contains!(&astro_js[0].contents, "import \"../main.js\";");

        let next = injections(&manifest(Target::Next, Language::JavaScript, title));
        assert_contains!(&next[0].contents, r#"title: "Notes & \"Tasks\" <beta>""#);

        let angular = injections(&manifest(Target::Angular, Language::TypeScript, title));
        assert_contains!(
            &angular[0].contents,
            "<title>Notes &amp; \"Tasks\" &lt;beta&gt;</title>"
        );
        Ok(())
    }
}
