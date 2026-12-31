//! `lepton new --wasm`: a WebAssembly module of the page's own, written in Zig.
//!
//! An option rather than templates of their own: the module is the same for every
//! framework, because it is served from `public/` (Vite, Next.js, Astro and Angular all
//! copy it to the page's root) and loaded by its address, never through a bundler's
//! import. Zig because a Lepton project already needs it. The CLI compiles it
//! (`page_module.rs`), and one row of the starting screen is computed by it.

use std::path::Path;

use crate::manifest::{Language, Manifest};
use crate::plan::{Injection, Mode};

/// `wasm.source` in a project made with `--wasm`.
pub const SOURCE: &str = "src-wasm/main.zig";
/// Where the compiled module goes: the page fetches `/page.wasm`.
pub const OUTPUT: &str = "public/page.wasm";

const ZIG: &str = include_str!("../assets/wasm/main.zig");
const LOADER: &str = include_str!("../assets/wasm/wasm.ts");
const JS_LOADER: &str = include_str!("../assets/js/wasm/wasm.js");

/// What the row is put before in `measures.ts` and its JavaScript form.
const ROW_BEFORE: &str = "    {\n      // The only number on this screen";
const ROW: &str = "    {
      // Computed in the page by src-wasm/main.zig, compiled to WebAssembly.
      label: \"ring used\",
      value: ringUsed(reading.ringFreeCells, reading.ringCapacityCells),
      exact: \"computed by page.wasm\",
      trend: null,
    },
";
const TS_IMPORT_AFTER: &str = "import type { MeasureSet } from \"./lepton.ts\";\n";
const JS_IMPORT_BEFORE: &str = "/** The half-millisecond";

/// The module and its loader; nothing without `--wasm`.
pub fn injections(manifest: &Manifest) -> Vec<Injection> {
    if !manifest.wasm {
        return Vec::new();
    }
    let loader = match manifest.language {
        Language::TypeScript => LOADER,
        Language::JavaScript => JS_LOADER,
    };
    [
        (SOURCE.to_owned(), ZIG),
        (
            format!("src/wasm.{}", manifest.language.extension()),
            loader,
        ),
    ]
    .map(|(path, contents)| Injection {
        path,
        contents: contents.to_owned(),
        mode: Mode::Write,
    })
    .to_vec()
}

/// `measures.ts` (or its JavaScript form) with the row the module computes.
pub fn measures(source: &str, language: Language) -> String {
    let source = match language {
        Language::TypeScript => source.replacen(
            TS_IMPORT_AFTER,
            &format!("{TS_IMPORT_AFTER}import {{ ringUsed }} from \"./wasm.ts\";\n"),
            1,
        ),
        Language::JavaScript => source.replacen(
            JS_IMPORT_BEFORE,
            &format!("import {{ ringUsed }} from \"./wasm.js\";\n\n{JS_IMPORT_BEFORE}"),
            1,
        ),
    };
    source.replacen(ROW_BEFORE, &format!("{ROW}{ROW_BEFORE}"), 1)
}

/// Adds the compiled module to the project's `.gitignore`: it is built, not written.
pub fn ignore_output(root: &Path) -> std::io::Result<()> {
    let path = root.join(".gitignore");
    let mut text = std::fs::read_to_string(&path)?;
    if text.lines().any(|line| line.trim() == OUTPUT) {
        return Ok(());
    }
    if !text.ends_with('\n') {
        text.push('\n');
    }
    std::fs::write(&path, format!("{text}{OUTPUT}\n"))
}

#[cfg(test)]
mod tests {
    use super::{OUTPUT, SOURCE, ignore_output};
    use crate::manifest::{Language, Manifest, Target};
    use crate::plan::plan;
    use lepton_orchestrator::testing::{Failure, Scratch};
    use lepton_orchestrator::{assert_absent, assert_contains, assert_eq, assert_ok, ensure};

    const TARGETS: [Target; 10] = [
        Target::VanillaTs,
        Target::React,
        Target::Vue,
        Target::Svelte,
        Target::Solid,
        Target::Preact,
        Target::Lit,
        Target::Angular,
        Target::Astro,
        Target::Next,
    ];

    #[test]
    fn every_framework_gets_the_module_and_only_when_asked() -> Result<(), Failure> {
        for target in TARGETS {
            for language in [Language::TypeScript, Language::JavaScript] {
                let mut manifest = Manifest::new("Notes");
                manifest.target = target;
                manifest.language = language;
                let extension = language.extension();
                let file = |files: &crate::plan::Plan, path: &str| {
                    files
                        .files
                        .iter()
                        .find(|file| file.path == path)
                        .map(|file| file.contents.clone())
                };
                let plain = assert_ok!(plan(&manifest), "plans");
                ensure!(file(&plain, SOURCE).is_none(), "{target:?} did not ask");
                manifest.wasm = true;
                let with = assert_ok!(plan(&manifest), "plans");
                ensure!(file(&with, SOURCE).is_some(), "{target:?} has the module");
                let loader = file(&with, &format!("src/wasm.{extension}")).unwrap_or_default();
                assert_contains!(&loader, "/page.wasm");
                let measures =
                    file(&with, &format!("src/measures.{extension}")).unwrap_or_default();
                assert_contains!(
                    &measures,
                    &format!("import {{ ringUsed }} from \"./wasm.{extension}\";")
                );
                assert_contains!(&measures, "label: \"ring used\"");
                let before = file(&plain, &format!("src/measures.{extension}")).unwrap_or_default();
                assert_absent!(&before, "ringUsed");
            }
        }
        Ok(())
    }

    #[test]
    fn the_built_module_is_ignored_once() -> Result<(), Failure> {
        let scratch = Scratch::new("wasm-ignore")?;
        scratch.write(".gitignore", "node_modules\ndist")?;
        for _ in 0..2 {
            assert_ok!(ignore_output(scratch.path()), "written");
        }
        assert_eq!(
            scratch.read(".gitignore")?,
            format!("node_modules\ndist\n{OUTPUT}\n")
        );
        Ok(())
    }
}
