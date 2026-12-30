//! `lepton migrate <framework>` — what moving an application to Lepton takes.
//!
//! Reads the project and reports; with `--into` it also writes the new project, in a new
//! directory (`migrate_move.rs`), and never touches the old one. What a page calls maps to Lepton name by
//! name, and what has no counterpart is said to have none: a report that promised more
//! would be found out half way through the move. The backend is never translated, only
//! listed, since each command becomes a Zig function somebody has to write.
//!
//! Tauri (`migrate_tauri.rs`), the closest in shape, and Wails (`migrate_wails.rs`), which
//! is only reported on so far.

use std::path::{Path, PathBuf};

use super::migrate_move::{self, LIST, Made, Project};
use super::report::{Report, shown};
use super::{CliError, Outcome, migrate_tauri, migrate_wails};

/// The frameworks a project can be read from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Framework {
    Tauri,
    Wails,
}

/// Flags for `lepton migrate`.
#[derive(Debug, Clone, clap::Args)]
pub struct Flags {
    /// What the application is built with today.
    #[arg(value_enum)]
    pub framework: Framework,

    /// The project's directory. Default: the current one.
    #[arg(value_name = "DIR")]
    pub directory: Option<PathBuf>,

    /// Also make the Lepton project, in this new directory: the page copied, an empty Zig
    /// function for every command, and what is left to do in MIGRATION.md. Tauri only.
    #[arg(long, value_name = "NEW DIR")]
    pub into: Option<PathBuf>,
}

/// How much of the work one thing leaves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Effort {
    /// The same name in a Lepton package: the import changes.
    Same,
    /// Lepton has it in another form.
    Changes,
    /// Somebody writes it, in Zig.
    ByHand,
    /// Lepton has nothing for it.
    Missing,
}

impl Effort {
    pub const ALL: [Self; 4] = [Self::Same, Self::Changes, Self::ByHand, Self::Missing];

    pub const fn heading(self) -> &'static str {
        match self {
            Self::Same => "Same name, another import",
            Self::Changes => "Changes form",
            Self::ByHand => "Written again in Zig (src-lepton/main.zig)",
            Self::Missing => "Not in Lepton",
        }
    }
}

/// One thing the project uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub effort: Effort,
    /// As the project writes it: `readTextFile`, `greet`, `tauri-plugin-sql`.
    pub name: String,
    /// What it is in Lepton, or why it is not.
    pub note: String,
    /// `src/main.ts:4`; empty when it comes from the configuration.
    pub place: String,
}

/// What was read of a project.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Survey {
    /// Label and value: the settings that carry over.
    pub settings: Vec<(String, String)>,
    /// Why the findings may not be this project's: a version the tables do not know.
    pub caution: Option<String>,
    pub findings: Vec<Finding>,
    /// What could not be read, so that nothing is left out in silence.
    pub unread: Vec<String>,
    /// What `--into` writes from.
    pub project: Option<Project>,
}

impl Flags {
    pub fn run(self) -> Outcome {
        let here = std::env::current_dir().map_err(|error| {
            CliError::Invalid(format!("could not read the working directory: {error}"))
        })?;
        if self.into.is_some() && self.framework == Framework::Wails {
            return Err(CliError::Invalid(
                "--into does not move a Wails project yet; without it, the report says what \
                 moving takes"
                    .to_owned(),
            ));
        }
        let root = self.directory.map_or(here.clone(), |path| here.join(path));
        let survey = match self.framework {
            Framework::Tauri => migrate_tauri::survey(&root)?,
            Framework::Wails => migrate_wails::survey(&root)?,
        };
        let report = Report::new();
        report.header("migrate");
        for (label, value) in &survey.settings {
            report.fact(label, value);
        }
        if let Some(caution) = &survey.caution {
            report.warn("careful", caution);
        }
        if let (Some(into), Some(project)) = (&self.into, &survey.project) {
            let into = here.join(into);
            let made = migrate_move::write(&root, &into, &survey, project)?;
            return moved(&report, &into, &survey, &made);
        }
        for line in lines(&survey, &report) {
            println!("{line}");
        }
        for problem in &survey.unread {
            report.warn("not read", problem);
        }
        println!("\n  {}", closing(&root, self.framework));
        Ok(())
    }
}

/// What was made, and the commands that come next.
fn moved(report: &Report, into: &Path, survey: &Survey, made: &Made) -> Outcome {
    let left = |effort| {
        let findings = survey.findings.iter();
        findings.filter(|finding| finding.effort == effort).count()
    };
    report.fact("copied", &format!("{} files", made.copied.files));
    report.fact(
        "commands",
        &format!("{} empty in src-lepton/commands.zig", made.commands),
    );
    report.fact(
        "left to do",
        &format!(
            "{} change import, {} change form, {} in Zig, {} not in Lepton",
            left(Effort::Same),
            left(Effort::Changes),
            left(Effort::ByHand),
            left(Effort::Missing)
        ),
    );
    for note in &made.notes {
        report.warn("look at", note);
    }
    let agent = std::env::var("npm_config_user_agent").ok();
    let (manager, _) = super::package_manager::detect(into, agent.as_deref(), false);
    super::new_setup::prepare_for(into, manager)?;
    let manager = manager.program();
    let run = if manager == "npm" { "npm run" } else { manager };
    println!(
        "\n  What is left is listed in {}. Then:",
        shown(&into.join(LIST))
    );
    println!(
        "\n    cd \"{}\"\n    {manager} install\n    {run} lepton dev",
        shown(into)
    );
    println!("\n  The old project is as it was.");
    Ok(())
}

fn closing(root: &Path, framework: Framework) -> String {
    let place = if std::env::current_dir().is_ok_and(|here| here == root) {
        "this project".to_owned()
    } else {
        shown(root)
    };
    let next = match framework {
        Framework::Tauri => "\n  --into <NEW DIR> makes the Lepton project there.",
        Framework::Wails => "",
    };
    format!(
        "Nothing was written: {place} is as it was. Calls are found by reading the text, so \
         one made up at run time is not listed.{next}"
    )
}

/// The findings by how much work they are, the least first.
fn lines(survey: &Survey, report: &Report) -> Vec<String> {
    let mut out = Vec::new();
    for effort in Effort::ALL {
        let group: Vec<&Finding> = survey
            .findings
            .iter()
            .filter(|finding| finding.effort == effort)
            .collect();
        if group.is_empty() {
            continue;
        }
        out.push(String::new());
        out.push(report.title(&format!("{} ({})", effort.heading(), group.len())));
        let width = group
            .iter()
            .map(|finding| finding.name.chars().count())
            .max()
            .unwrap_or(0)
            .min(32);
        for finding in group {
            let place = if finding.place.is_empty() {
                String::new()
            } else {
                format!("  ({})", finding.place)
            };
            let line = if finding.note.is_empty() {
                format!("    {:<width$}{place}", finding.name)
            } else {
                format!("    {:<width$}  {}{place}", finding.name, finding.note)
            };
            out.push(line.trim_end().to_owned());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{Effort, Finding, Survey, lines};
    use crate::commands::report::Report;
    use lepton_orchestrator::assert_eq;
    use lepton_orchestrator::testing::Failure;

    #[test]
    fn findings_are_grouped_by_the_work_they_leave() -> Result<(), Failure> {
        let finding = |effort, name: &str, place: &str| Finding {
            effort,
            name: name.to_owned(),
            note: "note".to_owned(),
            place: place.to_owned(),
        };
        let survey = Survey {
            findings: vec![
                finding(Effort::Missing, "tray", ""),
                finding(Effort::Same, "readFile", "src/a.ts:1"),
            ],
            ..Survey::default()
        };
        assert_eq!(
            lines(&survey, &Report::plain()),
            vec![
                String::new(),
                "  ◉ Same name, another import (1)".to_owned(),
                "    readFile  note  (src/a.ts:1)".to_owned(),
                String::new(),
                "  ◉ Not in Lepton (1)".to_owned(),
                "    tray  note".to_owned(),
            ]
        );
        Ok(())
    }
}
