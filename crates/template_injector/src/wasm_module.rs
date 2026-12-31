//! `lepton new --wasm`: a WebAssembly module of the page's own, written in Zig or Rust.
//!
//! An option rather than templates of their own: the module is the same for every
//! framework, because it is served from `public/` (Vite, Next.js, Astro and Angular all
//! copy it to the page's root) and loaded by its address, never through a bundler's
//! import. Zig without a name, because a Lepton project already needs it; Rust
//! (`--wasm rust`) as a Cargo package, for its crates. The CLI compiles it
//! (`page_module.rs`), and one row of the starting screen is computed by it.

use std::path::Path;

use crate::manifest::{Language, Manifest};
use crate::plan::{Injection, Mode};

/// What the module is written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Zig,
    Rust,
}

impl Source {
    pub fn name(self) -> &'static str {
        match self {
            Self::Zig => "Zig",
            Self::Rust => "Rust",
        }
    }

    /// `wasm.source`: what is compiled.
    pub fn setting(self) -> &'static str {
        match self {
            Self::Zig => CODE_ZIG,
            Self::Rust => "src-wasm/Cargo.toml",
        }
    }

    /// The file the developer writes in.
    pub fn code(self) -> &'static str {
        match self {
            Self::Zig => CODE_ZIG,
            Self::Rust => "src-wasm/lib.rs",
        }
    }

    /// Which one a `wasm.source` names.
    pub fn of_setting(setting: &str) -> Option<Self> {
        if setting.ends_with(".zig") {
            Some(Self::Zig)
        } else if setting == "Cargo.toml" || setting.ends_with("/Cargo.toml") {
            Some(Self::Rust)
        } else {
            None
        }
    }
}

const CODE_ZIG: &str = "src-wasm/main.zig";
/// Where the compiled module goes: the page fetches `/page.wasm`.
pub const OUTPUT: &str = "public/page.wasm";

const ZIG: &str = include_str!("../assets/wasm/main.zig");
const RUST: &str = include_str!("../assets/wasm/rust/lib.rs");
// Not named `Cargo.toml` here: Cargo would take the directory for a package of its own.
const CARGO: &str = include_str!("../assets/wasm/rust/Cargo.toml.in");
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
    let Some(source) = manifest.wasm else {
        return Vec::new();
    };
    let loader = match manifest.language {
        Language::TypeScript => LOADER,
        Language::JavaScript => JS_LOADER,
    };
    let mut files = match source {
        Source::Zig => vec![(CODE_ZIG.to_owned(), ZIG.to_owned())],
        Source::Rust => vec![
            (source.setting().to_owned(), CARGO.to_owned()),
            (source.code().to_owned(), RUST.to_owned()),
        ],
    };
    files.push((
        format!("src/wasm.{}", manifest.language.extension()),
        loader.replace(CODE_ZIG, source.code()),
    ));
    files
        .into_iter()
        .map(|(path, contents)| Injection {
            path,
            contents,
            mode: Mode::Write,
        })
        .collect()
}

/// `measures.ts` (or its JavaScript form) with the row the module computes.
pub fn measures(measures: &str, language: Language, source: Source) -> String {
    let text = match language {
        Language::TypeScript => measures.replacen(
            TS_IMPORT_AFTER,
            &format!("{TS_IMPORT_AFTER}import {{ ringUsed }} from \"./wasm.ts\";\n"),
            1,
        ),
        Language::JavaScript => measures.replacen(
            JS_IMPORT_BEFORE,
            &format!("import {{ ringUsed }} from \"./wasm.js\";\n\n{JS_IMPORT_BEFORE}"),
            1,
        ),
    };
    let row = ROW.replace(CODE_ZIG, source.code());
    text.replacen(ROW_BEFORE, &format!("{row}{ROW_BEFORE}"), 1)
}

/// Adds the compiled module to the project's `.gitignore`: it is built, not written.
/// Cargo's own `target` too, which `cargo test` makes there.
pub fn ignore_output(root: &Path, source: Source) -> std::io::Result<()> {
    let path = root.join(".gitignore");
    let mut text = std::fs::read_to_string(&path)?;
    let lines: &[&str] = match source {
        Source::Zig => &[OUTPUT],
        Source::Rust => &[OUTPUT, "src-wasm/target"],
    };
    for line in lines {
        if text.lines().any(|known| known.trim() == *line) {
            continue;
        }
        if !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(line);
        text.push('\n');
    }
    std::fs::write(&path, text)
}

#[cfg(test)]
mod tests {
    use super::{OUTPUT, Source, ignore_output};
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
            for (language, source) in [
                (Language::TypeScript, Source::Zig),
                (Language::JavaScript, Source::Zig),
                (Language::TypeScript, Source::Rust),
                (Language::JavaScript, Source::Rust),
            ] {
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
                ensure!(
                    file(&plain, source.setting()).is_none(),
                    "{target:?} did not ask"
                );
                manifest.wasm = Some(source);
                let with = assert_ok!(plan(&manifest), "plans");
                for path in [source.setting(), source.code()] {
                    ensure!(file(&with, path).is_some(), "{target:?} lacks {path}");
                }
                assert_eq!(Source::of_setting(source.setting()), Some(source));
                let loader = file(&with, &format!("src/wasm.{extension}")).unwrap_or_default();
                assert_contains!(&loader, "/page.wasm");
                assert_contains!(&loader, source.code());
                let measures =
                    file(&with, &format!("src/measures.{extension}")).unwrap_or_default();
                assert_contains!(
                    &measures,
                    &format!("import {{ ringUsed }} from \"./wasm.{extension}\";")
                );
                assert_contains!(&measures, "label: \"ring used\"");
                assert_contains!(&measures, source.code());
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
            assert_ok!(ignore_output(scratch.path(), Source::Rust), "written");
        }
        assert_eq!(
            scratch.read(".gitignore")?,
            format!("node_modules\ndist\n{OUTPUT}\nsrc-wasm/target\n")
        );
        Ok(())
    }
}
