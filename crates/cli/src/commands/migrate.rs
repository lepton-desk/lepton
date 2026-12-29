//! `lepton migrate <framework>` — what moving an application to Lepton takes.
//!
//! Reads the project and reports; writes nothing. What a page calls maps to Lepton name by
//! name, and what has no counterpart is said to have none: a report that promised more
//! would be found out half way through the move. The backend is never translated, only
//! listed, since each command becomes a Zig function somebody has to write.
//!
//! Tauri first (`migrate_tauri.rs`), the closest in shape.

use std::path::{Path, PathBuf};

use super::report::{Report, shown};
use super::{CliError, Outcome, migrate_tauri};

/// The frameworks a project can be read from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Framework {
    Tauri,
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
    const ALL: [Self; 4] = [Self::Same, Self::Changes, Self::ByHand, Self::Missing];

    const fn heading(self) -> &'static str {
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
}

impl Flags {
    pub fn run(self) -> Outcome {
        let here = std::env::current_dir().map_err(|error| {
            CliError::Invalid(format!("could not read the working directory: {error}"))
        })?;
        let root = self.directory.map_or(here.clone(), |path| here.join(path));
        let survey = match self.framework {
            Framework::Tauri => migrate_tauri::survey(&root)?,
        };
        let report = Report::new();
        report.header("migrate");
        for (label, value) in &survey.settings {
            report.fact(label, value);
        }
        if let Some(caution) = &survey.caution {
            report.warn("careful", caution);
        }
        for line in lines(&survey, &report) {
            println!("{line}");
        }
        for problem in &survey.unread {
            report.warn("not read", problem);
        }
        println!("\n  {}", closing(&root));
        Ok(())
    }
}

fn closing(root: &Path) -> String {
    let place = if std::env::current_dir().is_ok_and(|here| here == root) {
        "this project".to_owned()
    } else {
        shown(root)
    };
    format!(
        "Nothing was written: {place} is as it was. Calls are found by reading the text, so \
         one made up at run time is not listed."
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
