//! `lepton migrate <framework> --into <DIR>` — the new project, beside the old one.
//!
//! The page is copied as it is, Lepton's own files are written around it, and every backend
//! command becomes an empty Zig function that answers `Failed`. No source file is rewritten:
//! what is left to do is a list, `MIGRATION.md`. The old project is only read.

use std::path::{Path, PathBuf};

use lepton_template_injector::Manifest;

use super::CliError;
use super::migrate::{Effort, Survey};
use super::migrate_copy::{Copied, copy};
use super::migrate_package::{self, Scripts};

/// The list of what is left, at the top of the new project.
pub const LIST: &str = "MIGRATION.md";

/// What the new project is made from, whatever framework it was read from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    pub manifest: Manifest,
    pub decorated: bool,
    /// What is copied: the whole old project, or the directory of its page.
    pub from: PathBuf,
    /// The bundler's output, relative to `from`; `None` when the page has no bundler.
    pub dist: Option<String>,
    /// The page's own directory when it has no bundler.
    pub page: String,
    pub scripts: Scripts,
    /// The dev server's flags, where Lepton's own do not fit it.
    pub dev_args: Option<Vec<String>>,
    /// The backend's directory: read, never copied.
    pub backend: PathBuf,
    /// What the backend is written in.
    pub language: &'static str,
    /// A picture Lepton's icons can be drawn from.
    pub icon: Option<PathBuf>,
    /// The old framework's own command: its package and its script leave `package.json`.
    pub tool: (&'static str, &'static str),
    pub commands: Vec<Command>,
    /// What to look at first.
    pub notes: Vec<String>,
}

/// One backend command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    /// As the report names it.
    pub name: String,
    /// The name its function has in Zig, and Lepton's own is made from.
    pub function: String,
    pub signature: String,
    pub place: String,
}

/// What was made.
#[derive(Debug)]
pub struct Made {
    pub copied: Copied,
    pub commands: usize,
    pub notes: Vec<String>,
}

/// Writes the project at `into`, whole or not at all.
pub fn write(
    root: &Path,
    into: &Path,
    survey: &Survey,
    project: &Project,
) -> Result<Made, CliError> {
    super::new::refuse_existing(into)?;
    refuse_inside(root, into)?;
    // Before anything is written: a name or an identifier Lepton does not take.
    let planned = lepton_template_injector::plan(&project.manifest).map_err(CliError::from)?;

    let name = into.file_name().map_or_else(
        || "app".to_owned(),
        |name| name.to_string_lossy().into_owned(),
    );
    let staging = into.with_file_name(format!(".lepton-migrate-{name}"));
    if staging.exists() {
        return Err(CliError::Invalid(format!(
            "{} is left from a move that was cut short; remove it first",
            staging.display()
        )));
    }
    create(&staging)?;
    let made = fill(&staging, survey, project, &planned).and_then(|made| {
        // An empty directory is refused as a rename's target on Windows.
        if into.exists() {
            std::fs::remove_dir(into).map_err(|error| failed("replace", into, &error))?;
        }
        std::fs::rename(&staging, into).map_err(|error| failed("create", into, &error))?;
        Ok(made)
    });
    if made.is_err() {
        let _ = std::fs::remove_dir_all(&staging);
    }
    made
}

fn fill(
    staging: &Path,
    survey: &Survey,
    project: &Project,
    planned: &lepton_template_injector::Plan,
) -> Result<Made, CliError> {
    let mut left = vec![project.backend.clone()];
    left.extend(project.dist.as_ref().map(|dist| project.from.join(dist)));
    let copied = copy(&project.from, staging, &left)?;
    let mut notes = project.notes.clone();
    notes.extend(migrate_package::write(staging, project)?);

    let core = staging.join(super::build::CORE_DIR);
    for file in &planned.files {
        if !file.path.starts_with("src-lepton/") {
            continue;
        }
        let contents = if file.path == "src-lepton/main.zig" {
            entry(&file.contents, &project.commands)?
        } else {
            file.contents.clone()
        };
        save(&staging.join(&file.path), &contents)?;
    }
    if !project.commands.is_empty() {
        save(
            &core.join("commands.zig"),
            &stubs(&project.commands, project.language),
        )?;
    }
    lepton_core_vendoring::write_into(&core.join(lepton_core_vendoring::VENDORED_CORE))
        .map_err(CliError::from)?;
    let mut drawn = false;
    if let Some(icon) = &project.icon {
        match super::icon::write_icons(icon, &core.join(super::icon::ICONS_DIR)) {
            Ok(_) => drawn = true,
            Err(error) => notes.push(format!(
                "The icon is Lepton's: {error}. Draw yours with `lepton icon <SVG or PNG of 512 px or more>`."
            )),
        }
    }
    save(
        &staging.join(lepton_template_injector::CONFIG_PATH),
        &config(project)?,
    )?;
    ignore(staging)?;
    save(
        &staging.join(LIST),
        &list(survey, project, &copied, &notes, drawn),
    )?;
    Ok(Made {
        copied,
        commands: project.commands.len(),
        notes,
    })
}

/// A new project inside the old one would be copied into itself, and change it.
fn refuse_inside(root: &Path, into: &Path) -> Result<(), CliError> {
    let root = std::fs::canonicalize(root).map_err(|error| failed("read", root, &error))?;
    let nearest = into
        .ancestors()
        .find_map(|directory| std::fs::canonicalize(directory).ok());
    if nearest.is_some_and(|nearest| nearest.starts_with(&root)) {
        return Err(CliError::Invalid(format!(
            "{} is inside the project it would be made from; choose a directory beside it",
            into.display()
        )));
    }
    Ok(())
}

/// `lepton.config.json`: the template's, with the commands granted and the page's own build.
fn config(project: &Project) -> Result<String, CliError> {
    let text = lepton_template_injector::render_manifest(&project.manifest);
    let mut config: serde_json::Value = serde_json::from_str(&text)
        .map_err(|error| CliError::Invalid(format!("the configuration: {error}")))?;
    if let Some(permissions) = config
        .get_mut("permissions")
        .and_then(serde_json::Value::as_array_mut)
    {
        permissions.extend(
            project
                .commands
                .iter()
                .map(|command| command_name(&command.function).into()),
        );
    }
    if !project.decorated {
        config["window"]["decorations"] = false.into();
    }
    if let Some(dist) = &project.dist {
        config["frontend"]["dist"] = dist.as_str().into();
    }
    if let Some(args) = &project.dev_args {
        config["frontend"]["devArgs"] = args.clone().into();
    }
    super::migrate_package::pretty(&config)
}

/// A command's name for the page: Lepton's are `<group>.<name>`, lowercase.
pub fn command_name(name: &str) -> String {
    let mut out = String::from("app.");
    let letters: Vec<char> = name.trim_start_matches('_').chars().collect();
    for (index, c) in letters.iter().enumerate() {
        // `getURLText` is `get_url_text`: a run of capitals is one word.
        let before = index.checked_sub(1).and_then(|at| letters.get(at));
        let starts = before.is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
            || before.is_some_and(char::is_ascii_uppercase)
                && letters.get(index + 1).is_some_and(char::is_ascii_lowercase);
        if c.is_ascii_uppercase() && starts {
            out.push('_');
        }
        out.push(c.to_ascii_lowercase());
    }
    // The template's own, and the core's.
    if ["app.name", "app.args"].contains(&out.as_str()) {
        out.push_str("_command");
    }
    out
}

/// The template's `main.zig` with the application's commands in its list.
fn entry(template: &str, commands: &[Command]) -> Result<String, CliError> {
    if commands.is_empty() {
        return Ok(template.to_owned());
    }
    let own = "        .{ .name = \"app.name\", .run = &appName },\n";
    let mut listed = own.to_owned();
    for command in commands {
        listed.push_str(&format!(
            "        .{{ .name = \"{}\", .run = &moved.{} }},\n",
            command_name(&command.function),
            zig_name(&command.function)
        ));
    }
    let import = "const core = @import(\"lepton_core\");\n";
    let mut out = template.to_owned();
    for (from, to) in [
        (own, listed.as_str()),
        (
            import,
            &format!("{import}const moved = @import(\"commands.zig\");\n"),
        ),
        ("\nconst AppState = struct", "\npub const AppState = struct"),
    ] {
        if out.matches(from).count() != 1 {
            return Err(CliError::Invalid(format!(
                "this build's main.zig has no single place for {from:?}"
            )));
        }
        out = out.replace(from, to);
    }
    Ok(out)
}

/// `commands.zig`: every command, answering `Failed` until it is written.
fn stubs(commands: &[Command], language: &str) -> String {
    let mut out = format!(
        "//! The commands this application had in {language}, to be written again in Zig.\n\
         //!\n\
         //! Each is listed in `main.zig` and granted in `lepton.config.json` already. Until it\n\
         //! is written it answers `Failed`, which the page sees as a rejected `invoke`.\n\
         //! A command reads its argument's bytes, writes its result into the front of the last\n\
         //! parameter and returns how many bytes it wrote; what commands share is `AppState`.\n\n\
         const lepton = @import(\"lepton_core\");\n\
         const AppState = @import(\"main.zig\").AppState;\n\
         const Error = lepton.commands.HandlerError;\n",
    );
    for command in commands {
        out.push_str(&format!(
            "\n/// {}\n/// `{}`\npub fn {}(_: *AppState, _: []const u8, _: []u8) Error!usize {{\n    return error.Failed;\n}}\n",
            command.place,
            command.signature,
            zig_name(&command.function)
        ));
    }
    out
}

/// A function's name in Zig: quoted where Zig keeps the word for itself.
fn zig_name(name: &str) -> String {
    const KEPT: [&str; 34] = [
        "addrspace",
        "align",
        "allowzero",
        "and",
        "anyframe",
        "anytype",
        "asm",
        "callconv",
        "catch",
        "comptime",
        "defer",
        "errdefer",
        "error",
        "export",
        "inline",
        "linksection",
        "noalias",
        "noinline",
        "nosuspend",
        "opaque",
        "or",
        "orelse",
        "packed",
        "resume",
        "suspend",
        "switch",
        "test",
        "threadlocal",
        "union",
        "unreachable",
        "var",
        "volatile",
        "lepton",
        "type",
    ];
    if KEPT.contains(&name) {
        format!("@\"{name}\"")
    } else {
        name.to_owned()
    }
}

/// Lepton's build directories, in the project's own `.gitignore`.
fn ignore(staging: &Path) -> Result<(), CliError> {
    let path = staging.join(".gitignore");
    let mut text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            "node_modules\ndist\n".to_owned()
        }
        Err(error) => return Err(failed("read", &path, &error)),
    };
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    for line in ["src-lepton/zig-out", "src-lepton/.zig-cache"] {
        if !text.lines().any(|have| have.trim() == line) {
            text.push_str(line);
            text.push('\n');
        }
    }
    save(&path, &text)
}

/// `MIGRATION.md`.
fn list(
    survey: &Survey,
    project: &Project,
    copied: &Copied,
    notes: &[String],
    drawn: bool,
) -> String {
    let mut out = format!(
        "# Moving {} to Lepton\n\n\
         The page was copied as it was and still imports the old framework's packages: those \
         calls fail in the window until each is changed. Take the old \
         packages out of `package.json` when nothing imports them.\n\n\
         Calls were found by reading the text, so one made up at run time is not here. Places \
         are the old project's.\n",
        project.manifest.product_name
    );
    let mut section = |title: &str, lines: Vec<String>| {
        if !lines.is_empty() {
            out.push_str(&format!("\n## {title}\n\n{}\n", lines.join("\n")));
        }
    };
    let mut first: Vec<String> = survey.caution.iter().cloned().collect();
    first.extend(notes.iter().cloned());
    section(
        "Look at first",
        first.iter().map(|note| format!("- [ ] {note}")).collect(),
    );
    for effort in Effort::ALL {
        let lines = survey
            .findings
            .iter()
            .filter(|finding| finding.effort == effort && !(drawn && finding.name == "icons"))
            .map(|finding| {
                let command = project
                    .commands
                    .iter()
                    .find(|c| effort == Effort::ByHand && c.name == finding.name);
                let mut line = format!("- [ ] `{}`", finding.name);
                if let Some(command) = command {
                    line.push_str(&format!(
                        ": `invoke(\"{}\", bytes)` in the page",
                        command_name(&command.function)
                    ));
                }
                if !finding.note.is_empty() {
                    line.push_str(&format!(
                        "{} {}",
                        if command.is_some() { ";" } else { ":" },
                        finding.note
                    ));
                }
                if !finding.place.is_empty() {
                    line.push_str(&format!(" ({})", finding.place));
                }
                line
            })
            .collect();
        section(effort.heading(), lines);
    }
    section(
        "Settings read",
        survey
            .settings
            .iter()
            .map(|(label, value)| format!("- {label}: {value}"))
            .collect(),
    );
    let mut left: Vec<String> = copied
        .left
        .iter()
        .map(|path| format!("- `{path}`"))
        .collect();
    left.extend(
        survey
            .unread
            .iter()
            .map(|problem| format!("- not read: {problem}")),
    );
    section("Left in the old project", left);
    out
}

pub fn create(directory: &Path) -> Result<(), CliError> {
    std::fs::create_dir_all(directory).map_err(|error| failed("create", directory, &error))
}

pub fn save(path: &Path, contents: &str) -> Result<(), CliError> {
    if let Some(parent) = path.parent() {
        create(parent)?;
    }
    std::fs::write(path, contents).map_err(|error| failed("write", path, &error))
}

pub fn failed(what: &str, path: &Path, error: &std::io::Error) -> CliError {
    CliError::Invalid(format!("could not {what} {}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::{Command, command_name, entry, stubs};
    use lepton_orchestrator::testing::Failure;
    use lepton_orchestrator::{assert_eq, assert_err, ensure};
    use lepton_template_injector::{Manifest, plan};

    fn command(name: &str) -> Command {
        Command {
            name: name.to_owned(),
            function: name.to_owned(),
            signature: format!("fn {name}()"),
            place: "src-tauri/src/lib.rs:1".to_owned(),
        }
    }

    #[test]
    fn a_command_takes_leptons_form_of_name() -> Result<(), Failure> {
        for (rust, lepton) in [
            ("greet", "app.greet"),
            ("getText", "app.get_text"),
            ("getURLText", "app.get_url_text"),
            ("saveLastDB", "app.save_last_db"),
            ("_hidden", "app.hidden"),
            ("name", "app.name_command"),
        ] {
            assert_eq!(command_name(rust), lepton);
        }
        Ok(())
    }

    #[test]
    fn the_templates_entry_lists_every_command() -> Result<(), Failure> {
        let planned = plan(&Manifest::new("Notes")).map_err(|error| Failure {
            claim: "a plain project should plan".to_owned(),
            actual: error.to_string(),
        })?;
        let main = planned
            .files
            .iter()
            .find(|file| file.path == "src-lepton/main.zig")
            .map(|file| file.contents.clone())
            .unwrap_or_default();
        let commands = [command("greet"), command("test")];
        let text = entry(&main, &commands).unwrap_or_default();
        for line in [
            ".{ .name = \"app.greet\", .run = &moved.greet },",
            ".{ .name = \"app.test\", .run = &moved.@\"test\" },",
            "pub const AppState = struct",
        ] {
            ensure!(text.contains(line), "main.zig should have {line}");
        }
        ensure!(
            stubs(&commands, "Rust").contains("pub fn @\"test\"(_: *AppState"),
            "a word Zig keeps is quoted"
        );
        assert_err!(entry("", &commands), "a main.zig with no command list");
        Ok(())
    }
}
