//! `wasm.source` in `lepton.config.json`: the page's own WebAssembly module, in Zig.
//!
//! Compiled to `public/page.wasm` before anything reads `public/` — the bundler in
//! `lepton build`, the server in `lepton dev` — with the Zig the core is built with. While
//! the window is open, `lepton dev` compiles it again when a file beside it changes; the
//! page takes the new module at its next load.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use lepton_orchestrator::Step;
use lepton_template_injector::wasm_module::OUTPUT;

use super::CliError;

/// The tool name the step carries in a plan.
pub const TOOL: &str = "wasm";

/// How the module is compiled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// `lepton dev`: a mistake (an index past the end) stops in the module.
    Debug,
    /// `lepton build`: small.
    Release,
}

/// `wasm.source`, checked; `None` when the project has no module.
pub fn source(root: &Path) -> Result<Option<String>, CliError> {
    let path = root.join(lepton_orchestrator::CONFIG_FILE);
    let text = std::fs::read_to_string(&path).map_err(|error| {
        CliError::Invalid(format!("could not read {}: {error}", path.display()))
    })?;
    let config: serde_json::Value = serde_json::from_str(&text)
        .map_err(|error| CliError::Invalid(format!("lepton.config.json: {error}")))?;
    let Some(value) = config.get("wasm").and_then(|wasm| wasm.get("source")) else {
        return Ok(None);
    };
    let Some(source) = value.as_str() else {
        return Err(CliError::Invalid(
            "\"wasm.source\" must be a string, such as \"src-wasm/main.zig\"".to_owned(),
        ));
    };
    let inside = Path::new(source)
        .components()
        .all(|part| matches!(part, std::path::Component::Normal(_)));
    if !inside || !source.ends_with(".zig") {
        return Err(CliError::Invalid(format!(
            "\"wasm.source\" is {source:?}; name a Zig file inside the project, such as \"src-wasm/main.zig\". A module made by another tool needs no setting: put its .wasm in public/"
        )));
    }
    if !root.join(source).is_file() {
        return Err(CliError::Invalid(format!(
            "\"wasm.source\" is {source:?}, and there is no such file"
        )));
    }
    Ok(Some(source.to_owned()))
}

/// The step that compiles the module, when the project has one.
pub fn step(root: &Path, zig: &str, mode: Mode) -> Result<Option<Step>, CliError> {
    Ok(source(root)?.map(|source| compile(root, zig, &source, mode)))
}

fn compile(root: &Path, zig: &str, source: &str, mode: Mode) -> Step {
    Step::new(TOOL, zig)
        .arg("build-exe")
        .arg(source)
        .args(["-target", "wasm32-freestanding"])
        // A library of `export fn`s: no `main`, and every export kept.
        .args(["-fno-entry", "-rdynamic"])
        .arg(match mode {
            Mode::Debug => "-ODebug",
            Mode::Release => "-OReleaseSmall",
        })
        .arg(format!("-femit-bin={OUTPUT}"))
        // The core's cache, which every project already ignores.
        .args(["--cache-dir", "src-lepton/.zig-cache"])
        .in_dir(root.to_path_buf())
}

/// Creates `public/`, which Zig does not.
pub fn prepare(root: &Path) -> Result<(), CliError> {
    let output = root.join(OUTPUT);
    let directory = output.parent().unwrap_or(root);
    std::fs::create_dir_all(directory).map_err(|error| {
        CliError::Invalid(format!("could not create {}: {error}", directory.display()))
    })
}

/// Compiles the module again as it changes while `lepton dev` runs; stopped when dropped.
pub struct Watcher {
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Watcher {
    pub fn start(root: &Path, step: Step, source: &str) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let seen = Arc::clone(&stop);
        let directory = watched(root, source);
        let thread = std::thread::spawn(move || {
            let mut built = changed(&directory);
            while !seen.load(Ordering::Relaxed) {
                std::thread::sleep(super::linked::WATCH_INTERVAL);
                let now = changed(&directory);
                if now == built {
                    continue;
                }
                // Not tried again until the next edit, whether it compiled or not.
                built = now;
                let began = Instant::now();
                let report = super::report::Report::new();
                if lepton_orchestrator::run_streaming(&step).is_ok() {
                    report.fact(
                        "wasm",
                        &format!(
                            "{OUTPUT} rebuilt in {:.1} s; reload the page to use it",
                            began.elapsed().as_secs_f64()
                        ),
                    );
                } else {
                    report.warn("wasm", "failed to build; waiting for the next edit");
                }
            }
        });
        Self {
            stop,
            thread: Some(thread),
        }
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// What is watched: the source's directory, or the file alone when it lies in the root.
fn watched(root: &Path, source: &str) -> PathBuf {
    let file = root.join(source);
    match Path::new(source).parent() {
        Some(parent) if !parent.as_os_str().is_empty() => root.join(parent),
        _ => file,
    }
}

/// The newest change below `path`, or of `path` itself when it is a file.
fn changed(path: &Path) -> Option<std::time::SystemTime> {
    if path.is_file() {
        return path.metadata().and_then(|meta| meta.modified()).ok();
    }
    super::linked::newest(path)
}

#[cfg(test)]
mod tests {
    use super::{Mode, Watcher, source, step};
    use lepton_orchestrator::testing::{Failure, Scratch};
    use lepton_orchestrator::{
        Step, assert_contains, assert_eq, assert_err, assert_ok, display, ensure,
    };
    use std::time::{Duration, Instant};

    #[test]
    fn a_project_without_the_setting_compiles_nothing() -> Result<(), Failure> {
        let scratch = Scratch::new("page-module-none")?;
        for config in ["{}", r#"{"wasm":{"threads":true}}"#] {
            scratch.write("lepton.config.json", config)?;
            assert_eq!(assert_ok!(source(scratch.path()), "read"), None::<String>);
        }
        Ok(())
    }

    #[test]
    fn a_source_outside_the_project_or_not_zig_is_refused() -> Result<(), Failure> {
        let scratch = Scratch::new("page-module-refused")?;
        for (value, reason) in [
            ("1", "must be a string"),
            (r#""../main.zig""#, "inside the project"),
            (r#""/main.zig""#, "inside the project"),
            (r#""src-wasm/lib.rs""#, "put its .wasm in public/"),
            (r#""src-wasm/none.zig""#, "no such file"),
        ] {
            scratch.write(
                "lepton.config.json",
                &format!(r#"{{"wasm":{{"source":{value}}}}}"#),
            )?;
            let error = assert_err!(source(scratch.path()), "{value}");
            assert_contains!(&error.to_string(), reason);
        }
        Ok(())
    }

    #[test]
    fn an_edit_beside_the_source_runs_the_step_again() -> Result<(), Failure> {
        let scratch = Scratch::new("page-module-watch")?;
        scratch.write("src-wasm/main.zig", "")?;
        // Any program that leaves a trace: `git init` makes a directory.
        let step = Step::new("wasm", "git")
            .args(["init", "-q", "again"])
            .in_dir(scratch.path().to_path_buf());
        let watcher = Watcher::start(scratch.path(), step, "src-wasm/main.zig");
        std::thread::sleep(Duration::from_millis(700));
        ensure!(!scratch.exists("again"), "nothing changed yet");
        scratch.write("src-wasm/other.zig", "// new\n")?;
        let began = Instant::now();
        while !scratch.exists("again/.git") && began.elapsed() < Duration::from_secs(20) {
            std::thread::sleep(Duration::from_millis(50));
        }
        ensure!(scratch.exists("again/.git"), "the edit was seen");
        drop(watcher);
        Ok(())
    }

    #[test]
    fn the_module_is_compiled_into_public() -> Result<(), Failure> {
        let scratch = Scratch::new("page-module-step")?;
        scratch.write("src-wasm/main.zig", "")?;
        scratch.write(
            "lepton.config.json",
            r#"{"wasm":{"source":"src-wasm/main.zig"}}"#,
        )?;
        for (mode, flag) in [(Mode::Debug, "-ODebug"), (Mode::Release, "-OReleaseSmall")] {
            let step = assert_ok!(step(scratch.path(), "zig", mode), "a step");
            let line = step.map(|step| display(&step)).unwrap_or_default();
            assert_contains!(&line, "build-exe src-wasm/main.zig");
            assert_contains!(&line, "-femit-bin=public/page.wasm");
            assert_contains!(&line, flag);
        }
        Ok(())
    }
}
