//! `lepton update` — an existing project's core brought to this version.
//!
//! Only `lepton new` vendors the core and writes `src-lepton/`, so a fix made after a
//! project was created never reached it. This command replaces `src-lepton/vendor/
//! lepton-core` (the framework's alone) and brings `main.zig`, `build.zig` and
//! `lepton-commands.zig` up to today's template, keeping the developer's edits by a
//! three-way merge (`lepton_template_injector::update`). The dev server's configuration
//! is given `wasm.threads` when it is still the template's (`dev_headers`).
//!
//! First the npm side (`update_packages.rs`): the newest `@lepton-desk/cli` on the
//! registry (or `--to`), the project's `@lepton-desk/*` dependencies moved to it and
//! installed with its own manager; when that release is newer than this CLI, the newly
//! installed CLI is run to finish, since the core and templates it writes are its own.
//!
//! All or nothing: when a file conflicts, nothing is written but `<file>.merge` beside it,
//! with the markers, and the command fails — a new core under an old `main.zig` would not
//! build. A vendored core that is a symbolic link (a project inside this repository) is
//! already current and left alone.

use std::path::{Path, PathBuf};

use lepton_template_injector::dev_headers::{self, DevHeaders};
use lepton_template_injector::update::{
    Decision, Part, Values, angular_tsconfig, decide, react_tsconfig, schema_url,
};

use lepton_orchestrator::Step;
use lepton_orchestrator::Toolchain;

use super::build::CORE_DIR;
use super::package_manager::{self, PackageManager};
use super::report::{Report, shown};
use super::update_packages::{self as packages, Version};
use super::{CliError, Outcome};

/// Set on the newer CLI this one hands over to: the packages are done, only the core and
/// templates are left.
const HANDED_OVER: &str = "LEPTON_UPDATE_HANDED_OVER";

/// Flags for `lepton update`.
#[derive(Debug, Clone, Default, clap::Args)]
pub struct Flags {
    /// Says what would change and writes nothing.
    #[arg(long)]
    pub dry_run: bool,

    /// The release to update to, instead of the newest on the registry.
    #[arg(long, value_name = "VERSION")]
    pub to: Option<String>,

    /// Leaves package.json and node_modules alone: only the core and templates.
    #[arg(long)]
    pub no_install: bool,
}

/// What the npm side left to do.
enum Next {
    /// This CLI updates the core and templates.
    Continue,
    /// A newer CLI ran and did it.
    HandedOver,
}

/// What happens to the vendored core.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Vendor {
    Current,
    /// A symbolic link: whatever it points at is the core.
    Linked,
    /// `changed` files differ or are missing, `stale` are no longer part of the core.
    Replace {
        changed: usize,
        stale: usize,
    },
}

fn invalid(what: &str, path: &Path, error: impl std::fmt::Display) -> CliError {
    CliError::Invalid(format!("could not {what} {}: {error}", path.display()))
}

/// The template's values from `lepton.config.json`, as `lepton new` derived them.
fn values(root: &Path) -> Result<Values, CliError> {
    let path = root.join("lepton.config.json");
    let text = std::fs::read_to_string(&path).map_err(|error| {
        CliError::Invalid(format!(
            "{} is not a Lepton project: {error}",
            root.display()
        ))
    })?;
    let config: serde_json::Value =
        serde_json::from_str(&text).map_err(|error| invalid("parse", &path, error))?;
    let text_at = |pointer: &str| {
        config
            .pointer(pointer)
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned)
    };
    let number_at = |pointer: &str, fallback: u32| {
        config
            .pointer(pointer)
            .and_then(serde_json::Value::as_u64)
            .and_then(|value| u32::try_from(value).ok())
            .unwrap_or(fallback)
    };
    let product = text_at("/productName")
        .ok_or_else(|| CliError::Invalid(format!("{} has no productName", path.display())))?;
    let identifier = text_at("/identifier")
        .unwrap_or_else(|| lepton_template_injector::manifest::identifier_for(&product));
    let title = text_at("/window/title").unwrap_or_else(|| product.clone());
    // `lepton update` writes these into `main.zig`; a config that only a pull request
    // changed must not put code there (audit, 2026-10-20).
    use lepton_template_injector::manifest::{check_identifier, check_name, check_title};
    let refused = |error: lepton_template_injector::manifest::ManifestError| {
        CliError::Invalid(format!("{}: {}", path.display(), error.reason))
    };
    check_name("productName", &product).map_err(refused)?;
    check_title(&title).map_err(refused)?;
    check_identifier(&identifier).map_err(refused)?;
    Ok(Values {
        channel: text_at("/channel/name").unwrap_or_else(|| format!("/lepton-{identifier}")),
        title,
        width: number_at("/window/width", 1024),
        height: number_at("/window/height", 640),
        product,
        identifier,
    })
}

/// Every regular file under `dir`, relative to it.
fn walk(dir: &Path, base: &Path, out: &mut Vec<PathBuf>) -> Result<(), CliError> {
    let entries = std::fs::read_dir(dir).map_err(|error| invalid("read", dir, error))?;
    for entry in entries {
        let entry = entry.map_err(|error| invalid("read", dir, error))?;
        let path = entry.path();
        let kind = entry
            .file_type()
            .map_err(|error| invalid("read", &path, error))?;
        if kind.is_dir() {
            walk(&path, base, out)?;
        } else if let Ok(relative) = path.strip_prefix(base) {
            out.push(relative.to_path_buf());
        }
    }
    Ok(())
}

fn vendor_decision(vendor: &Path) -> Result<Vendor, CliError> {
    if std::fs::symlink_metadata(vendor).is_ok_and(|meta| meta.file_type().is_symlink()) {
        return Ok(Vendor::Linked);
    }
    let carried = lepton_core_vendoring::files();
    let changed = carried
        .iter()
        .filter(|(relative, contents)| {
            std::fs::read(vendor.join(relative)).ok().as_deref() != Some(*contents)
        })
        .count();
    let mut present = Vec::new();
    if vendor.is_dir() {
        walk(vendor, vendor, &mut present)?;
    }
    let stale = present
        .iter()
        .filter(|path| {
            !carried
                .iter()
                .any(|(relative, _)| Path::new(relative) == *path)
        })
        .count();
    Ok(if changed == 0 && stale == 0 {
        Vendor::Current
    } else {
        Vendor::Replace { changed, stale }
    })
}

/// Whether the project's package.json depends on React.
fn uses(root: &Path, package: &str) -> bool {
    std::fs::read_to_string(root.join("package.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .is_some_and(|json| {
            ["dependencies", "devDependencies"].iter().any(|section| {
                json.get(section)
                    .and_then(|deps| deps.get(package))
                    .is_some()
            })
        })
}

/// The project's manager installs what package.json now says, updating its lockfile.
fn install(root: &Path, manager: PackageManager, report: &Report) -> Result<(), CliError> {
    let step = Step::new("update", manager.program())
        .arg("install")
        .in_dir(root.to_path_buf());
    report.run(&step).map_err(CliError::from)
}

fn write(path: &Path, text: &str) -> Result<(), CliError> {
    std::fs::write(path, text).map_err(|error| invalid("write", path, error))
}

impl Flags {
    pub fn run(self) -> Outcome {
        let root = std::env::current_dir().map_err(|error| {
            CliError::Invalid(format!("could not read the working directory: {error}"))
        })?;
        // Once, before the packages: a CLI handed over to prints its own, with its version.
        Report::new().header("update");
        match self.packages(&root)? {
            Next::HandedOver => Ok(()),
            Next::Continue => self.run_in(&root),
        }
    }

    /// The npm side: dependencies moved to the target release and installed, then the
    /// installed CLI run when it is newer than this one.
    fn packages(&self, root: &Path) -> Result<Next, CliError> {
        if self.no_install || std::env::var_os(HANDED_OVER).is_some() {
            return Ok(Next::Continue);
        }
        let manifest_path = root.join("package.json");
        let Ok(manifest) = std::fs::read_to_string(&manifest_path) else {
            return Ok(Next::Continue);
        };
        let own = Version::parse(env!("CARGO_PKG_VERSION"))
            .ok_or_else(|| CliError::Invalid("this CLI's own version does not parse".to_owned()))?;
        let pnpm = Toolchain::probe_program("pnpm").is_usable();
        let agent = std::env::var("npm_config_user_agent").ok();
        let (manager, _) = package_manager::detect(root, agent.as_deref(), pnpm);
        let report = Report::new();
        let scope = packages::scope(root);

        let target = match &self.to {
            Some(text) => {
                let wanted = Version::parse(text.trim_start_matches('v'))
                    .ok_or_else(|| CliError::Invalid(format!("--to {text} is not a version")))?;
                if wanted < own {
                    return Err(CliError::Invalid(format!(
                        "--to {wanted} is older than this CLI ({own}); install {scope}/cli@{wanted} to go back"
                    )));
                }
                wanted
            }
            None => match [own.dist_tag(), "latest"]
                .into_iter()
                .take(if own.dist_tag() == "latest" { 1 } else { 2 })
                .filter_map(|tag| packages::latest(root, manager, tag, &scope))
                .max()
            {
                Some(latest) => {
                    report.fact("latest", &format!("{latest} (this CLI is {own})"));
                    latest.max(own.clone())
                }
                None => {
                    report.warn(
                        "latest",
                        &format!("the registry did not answer; updating to {own}"),
                    );
                    own.clone()
                }
            },
        };

        let (bumped, changes) =
            packages::bump(&manifest, &target, &scope).map_err(CliError::Invalid)?;
        if changes.is_empty() {
            report.fact("packages", &format!("{scope}/* already at {target}"));
        }
        for change in &changes {
            report.fact(
                "package",
                &format!("{}  {} → {}", change.name, change.from, change.to),
            );
        }
        if self.dry_run {
            if target > own {
                report.fact(
                    "then",
                    &format!("the {target} CLI would update the core and templates"),
                );
            }
            return Ok(Next::Continue);
        }
        if !changes.is_empty() {
            write(&manifest_path, &bumped)?;
            install(root, manager, &report)?;
        }
        if target <= own {
            return Ok(Next::Continue);
        }
        self.hand_over(root, &target, &report)?;
        Ok(Next::HandedOver)
    }

    /// Runs the project's newly installed CLI to update the core and templates it carries.
    fn hand_over(&self, root: &Path, target: &Version, report: &Report) -> Result<(), CliError> {
        let local = root.join("node_modules/.bin/lepton");
        let reported = std::process::Command::new(&local)
            .arg("--version")
            .output()
            .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
            .unwrap_or_default();
        if reported != format!("lepton {target}") {
            return Err(CliError::Invalid(format!(
                "after the install, {} is \"{reported}\", not lepton {target}. With pnpm, a release \
                 younger than `minimumReleaseAge` (a day by default) is held back when \
                 `minimumReleaseAgeStrict` is on; run `lepton update` again later, or with --to",
                shown(&local)
            )));
        }
        let step = Step::new("update", local.display().to_string())
            .arg("update")
            .env(HANDED_OVER, "1")
            .in_dir(root.to_path_buf());
        report.run(&step).map_err(CliError::from)
    }

    pub fn run_in(&self, root: &Path) -> Outcome {
        let values = values(root)?;
        if !root.join(CORE_DIR).is_dir() {
            return Err(CliError::Invalid(format!(
                "{} has no {CORE_DIR}/ to update",
                root.display()
            )));
        }
        let report = Report::new();

        let mut decisions = Vec::new();
        for part in Part::ALL {
            let path = root.join(part.path());
            let existing = std::fs::read_to_string(&path).ok();
            decisions.push((part, path, decide(part, &values, existing.as_deref())));
        }
        let vendor_dir = root
            .join(CORE_DIR)
            .join(lepton_core_vendoring::VENDORED_CORE);
        let vendor = vendor_decision(&vendor_dir)?;
        let tsconfig_path = root.join("tsconfig.json");
        let tsconfig = std::fs::read_to_string(&tsconfig_path)
            .ok()
            .and_then(|text| {
                react_tsconfig(&text, uses(root, "react"))
                    .map(|fixed| (fixed, "\"jsx\": \"react-jsx\" added (tsc failed without it)"))
                    .or_else(|| {
                        angular_tsconfig(&text, uses(root, "@angular/core")).map(|fixed| {
                            (
                                fixed,
                                "rewriteRelativeImportExtensions replaces allowImportingTsExtensions (Angular 22.3 refuses it)",
                            )
                        })
                    })
            });
        let config_path = root.join("lepton.config.json");
        let config_text = std::fs::read_to_string(&config_path).ok();
        let moved = config_text.as_deref().and_then(schema_url);
        let isolation = moved
            .as_deref()
            .or(config_text.as_deref())
            .and_then(dev_headers::angular_dev_args);
        let config = isolation.clone().or_else(|| moved.clone());
        let dev = dev_headers::decide(|file| std::fs::read_to_string(root.join(file)).ok());

        for (part, _, decision) in &decisions {
            let label = match part {
                Part::Entry => "main.zig",
                Part::Build => "build.zig",
                Part::Native => "native.zig",
                Part::Commands => "command list",
            };
            match decision {
                Decision::Current => report.fact(label, "current"),
                Decision::Added(_) => report.fact(label, "added"),
                Decision::Replaced { from, .. } => {
                    report.fact(label, &format!("replaced (untouched since {from})"));
                }
                Decision::Merged { from, .. } => {
                    report.fact(label, &format!("merged: your changes kept (since {from})"));
                }
                Decision::Conflict { from, .. } => {
                    report.warn(
                        label,
                        &format!("conflicts with your changes (since {from})"),
                    );
                }
            }
        }
        match vendor {
            Vendor::Current => report.fact("core", "current"),
            Vendor::Linked => report.fact("core", "a link, left as it is"),
            Vendor::Replace { changed, stale } => report.fact(
                "core",
                &format!(
                    "replaced: {changed} file{} new or changed, {stale} removed",
                    if changed == 1 { "" } else { "s" }
                ),
            ),
        }

        if let Some((_, what)) = &tsconfig {
            report.fact("tsconfig.json", what);
        }
        if moved.is_some() {
            report.fact(
                "lepton.config.json",
                "$schema moved to lepton-desk.vercel.app (the old address never resolved)",
            );
        }
        if isolation.is_some() {
            report.fact(
                "lepton.config.json",
                "\"{isolation}\" added to frontend.devArgs (wasm.threads under ng serve)",
            );
        }

        match &dev {
            DevHeaders::Current => {}
            DevHeaders::Write { file, .. } => {
                report.fact(file, "reads wasm.threads (the dev server's COOP/COEP)");
            }
            DevHeaders::Show { file, lines } => {
                report.warn(
                    file,
                    "edited, left as it is; for wasm.threads under `lepton dev`, add:",
                );
                eprintln!("{lines}");
            }
        }

        let conflicts: Vec<_> = decisions
            .iter()
            .filter_map(|(_, path, decision)| match decision {
                Decision::Conflict { text, .. } => Some((path, text)),
                _ => None,
            })
            .collect();
        if !conflicts.is_empty() {
            let mut written = Vec::new();
            for (path, text) in &conflicts {
                let merge = path.with_extension("zig.merge");
                if !self.dry_run {
                    write(&merge, text)?;
                }
                written.push(shown(&merge));
            }
            // A dry run wrote no .merge, so it says what the update would write rather than
            // pointing at a file that is not there (it did, measured on 2026-10-19).
            if self.dry_run {
                return Err(CliError::Invalid(format!(
                    "an update would stop here: your edits overlap the template's. It would write \
                     {} with markers (`ours` is yours, `theirs` the new template) and change \
                     nothing else; this dry run wrote nothing",
                    written.join(", ")
                )));
            }
            return Err(CliError::Invalid(format!(
                "nothing was updated: your edits overlap the template's. {} {} the merge with \
                 markers (`ours` is yours, `theirs` the new template); resolve it into the file, \
                 delete the .merge and run `lepton update` again",
                written.join(", "),
                if written.len() == 1 { "holds" } else { "hold" }
            )));
        }

        let changes = decisions
            .iter()
            .any(|(_, _, decision)| *decision != Decision::Current)
            || matches!(vendor, Vendor::Replace { .. })
            || tsconfig.is_some()
            || config.is_some()
            || matches!(dev, DevHeaders::Write { .. });
        if !changes {
            return Ok(());
        }
        if self.dry_run {
            report.fact("dry run", "nothing written");
            return Ok(());
        }
        for (_, path, decision) in &decisions {
            match decision {
                Decision::Added(text)
                | Decision::Replaced { text, .. }
                | Decision::Merged { text, .. } => write(path, text)?,
                Decision::Current | Decision::Conflict { .. } => {}
            }
        }
        if let Some((text, _)) = &tsconfig {
            write(&tsconfig_path, text)?;
        }
        if let Some(text) = &config {
            write(&config_path, text)?;
        }
        if let DevHeaders::Write { file, text } = &dev {
            write(&root.join(file), text)?;
        }
        if let Vendor::Replace { .. } = vendor {
            if vendor_dir.exists() {
                std::fs::remove_dir_all(&vendor_dir)
                    .map_err(|error| invalid("remove", &vendor_dir, error))?;
            }
            lepton_core_vendoring::write_into(&vendor_dir)?;
        }
        report.fact("next", "lepton build");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{Flags, Vendor, vendor_decision};
    use lepton_orchestrator::testing::{Failure, Scratch};
    use lepton_orchestrator::{assert_contains, assert_eq, ensure};
    use lepton_template_injector::update::{Part, RELEASES, Values};

    const CONFIG: &str = r#"{"productName":"Ledger","identifier":"com.example.ledger",
        "channel":{"name":"/lepton-com.example.ledger"},
        "window":{"title":"Ledger","width":1024,"height":640}}"#;

    fn values() -> Values {
        Values {
            product: "Ledger".to_owned(),
            channel: "/lepton-com.example.ledger".to_owned(),
            title: "Ledger".to_owned(),
            identifier: "com.example.ledger".to_owned(),
            width: 1024,
            height: 640,
        }
    }

    /// A project as 0.1.6's `lepton new` left it, with an old file in its core.
    fn old_project(tag: &str) -> Result<Scratch, Failure> {
        let scratch = Scratch::new(tag)?;
        scratch.write("lepton.config.json", CONFIG)?;
        let release = RELEASES
            .iter()
            .find(|release| release.version == "0.1.6")
            .ok_or_else(|| lepton_orchestrator::testing::fail("0.1.6", "missing"))?;
        let entry = lepton_template_injector::assets::fill(
            release.entry,
            &[
                ("{product}", "Ledger"),
                ("{channel}", "/lepton-com.example.ledger"),
                ("{title}", "Ledger"),
                ("{identifier}", "com.example.ledger"),
                ("{width}", "1024"),
                ("{height}", "640"),
            ],
        );
        scratch.write("src-lepton/main.zig", &entry)?;
        scratch.write("src-lepton/build.zig", release.build)?;
        scratch.write(
            "src-lepton/lepton-commands.zig",
            &Part::Commands.current(&values()),
        )?;
        scratch.write(
            "src-lepton/vendor/lepton-core/src/gone.zig",
            "// removed since",
        )?;
        Ok(scratch)
    }

    fn decided(vendor: &std::path::Path) -> Result<Vendor, Failure> {
        vendor_decision(vendor)
            .map_err(|error| lepton_orchestrator::testing::fail("a decision", error))
    }

    #[test]
    fn an_old_project_gets_todays_core_and_template() -> Result<(), Failure> {
        let scratch = old_project("update-old")?;
        let vendor = scratch.path().join("src-lepton/vendor/lepton-core");
        ensure!(
            matches!(decided(&vendor)?, Vendor::Replace { stale: 1, .. }),
            "the old core is replaced"
        );
        Flags {
            dry_run: false,
            ..Flags::default()
        }
        .run_in(scratch.path())
        .map_err(|error| lepton_orchestrator::testing::fail("an update", error))?;
        assert_eq!(
            scratch.read("src-lepton/main.zig")?,
            Part::Entry.current(&values())
        );
        assert_eq!(decided(&vendor)?, Vendor::Current);
        ensure!(
            !scratch.exists("src-lepton/vendor/lepton-core/src/gone.zig"),
            "a file the core no longer has is gone"
        );
        Ok(())
    }

    #[test]
    fn a_conflict_writes_only_the_merge_file() -> Result<(), Failure> {
        let scratch = old_project("update-conflict")?;
        let entry = scratch.read("src-lepton/main.zig")?;
        let edited = entry.replacen(
            "while (!view.bridge.close_requested and !view.closed) {",
            "while (!view.bridge.close_requested and !view.closed and !quit) {",
            1,
        );
        scratch.write("src-lepton/main.zig", &edited)?;
        let outcome = Flags {
            dry_run: false,
            ..Flags::default()
        }
        .run_in(scratch.path());
        let Err(error) = outcome else {
            return Err(lepton_orchestrator::testing::fail("a refusal", "success"));
        };
        assert_contains!(&error.to_string(), "main.zig.merge");
        assert_eq!(scratch.read("src-lepton/main.zig")?, edited);
        assert_contains!(&scratch.read("src-lepton/main.zig.merge")?, "<<<<<<< ours");
        ensure!(
            scratch.exists("src-lepton/vendor/lepton-core/src/gone.zig"),
            "the core is untouched when a file conflicts"
        );
        Ok(())
    }

    #[test]
    fn a_dry_run_writes_nothing() -> Result<(), Failure> {
        let scratch = old_project("update-dry")?;
        let before = scratch.read("src-lepton/main.zig")?;
        Flags {
            dry_run: true,
            ..Flags::default()
        }
        .run_in(scratch.path())
        .map_err(|error| lepton_orchestrator::testing::fail("a dry run", error))?;
        assert_eq!(scratch.read("src-lepton/main.zig")?, before);
        Ok(())
    }

    #[test]
    fn a_dry_run_with_a_conflict_names_no_file_it_did_not_write() -> Result<(), Failure> {
        let scratch = old_project("update-dry-conflict")?;
        let edited = scratch.read("src-lepton/main.zig")?.replacen(
            "while (!view.bridge.close_requested and !view.closed) {",
            "while (!view.bridge.close_requested and !view.closed and !quit) {",
            1,
        );
        scratch.write("src-lepton/main.zig", &edited)?;
        let outcome = Flags {
            dry_run: true,
            ..Flags::default()
        }
        .run_in(scratch.path());
        let Err(error) = outcome else {
            return Err(lepton_orchestrator::testing::fail("a refusal", "success"));
        };
        let text = error.to_string();
        assert_contains!(&text, "would write");
        assert_contains!(&text, "wrote nothing");
        ensure!(
            !text.contains(" holds "),
            "no claim that a .merge holds anything: {text}"
        );
        ensure!(
            !scratch.exists("src-lepton/main.zig.merge"),
            "the dry run wrote no merge file"
        );
        assert_eq!(scratch.read("src-lepton/main.zig")?, edited);
        Ok(())
    }
}
