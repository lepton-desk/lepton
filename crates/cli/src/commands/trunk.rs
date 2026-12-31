//! A page written in Rust (`leptos-rs`), which Trunk builds and serves.
//!
//! `package.json`'s `dev` and `build` run it like any other frontend tool. Two things
//! differ: npm does not install it, so its absence is said here rather than by a shell's
//! "not recognized", and it compiles the whole page before it listens (`ServeSystem::run`
//! in Trunk 0.22.3), which the first time takes minutes.

use std::path::Path;
use std::time::Duration;

use super::CliError;

pub const INSTALL: &str = "cargo install --locked trunk";

/// How long Trunk may take to listen: the first build compiles every crate. A server that
/// ends is noticed at once, whatever the limit (`dev_ready.rs`).
const LIMIT: Duration = Duration::from_secs(30 * 60);

fn builds(root: &Path) -> bool {
    root.join("Trunk.toml").is_file()
}

/// Refuses a Trunk project on a machine without Trunk or Rust's WebAssembly target.
pub fn require(root: &Path) -> Result<(), CliError> {
    if !builds(root) {
        return Ok(());
    }
    super::page_module::require_rust(root)?;
    let found = std::process::Command::new(lepton_orchestrator::program::resolve("trunk"))
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success());
    if found {
        return Ok(());
    }
    Err(CliError::Invalid(format!(
        "this page is built by Trunk, which was not found: run `{INSTALL}`, or download it from https://github.com/trunk-rs/trunk/releases"
    )))
}

/// How long `lepton dev` waits for the project's server.
pub fn listen_limit(root: &Path) -> Duration {
    if builds(root) {
        LIMIT
    } else {
        super::dev_ready::LIMIT
    }
}

#[cfg(test)]
mod tests {
    use super::{LIMIT, listen_limit, require};
    use lepton_orchestrator::testing::{Failure, Scratch};
    use lepton_orchestrator::{assert_eq, assert_ok};

    #[test]
    fn only_a_trunk_project_waits_for_a_whole_compile() -> Result<(), Failure> {
        let scratch = Scratch::new("trunk")?;
        assert_eq!(listen_limit(scratch.path()), super::super::dev_ready::LIMIT);
        assert_ok!(
            require(scratch.path()),
            "a project without Trunk needs none"
        );
        scratch.write("Trunk.toml", "")?;
        assert_eq!(listen_limit(scratch.path()), LIMIT);
        Ok(())
    }
}
