//! Copies a page's project without its backend, its build output and its packages.

use std::path::{Path, PathBuf};

use super::CliError;
use super::migrate_move::{create, failed};

/// Installed or built again, or another project's history.
const NEVER: [&str; 2] = ["node_modules", ".git"];

/// Left at the top: the backend's workspace, and workflows that build and release the old
/// application.
const NOT_AT_THE_TOP: [&str; 3] = ["Cargo.toml", "Cargo.lock", ".github"];

#[derive(Debug, Default)]
pub struct Copied {
    pub files: usize,
    /// What stayed, relative to the project, in the order found.
    pub left: Vec<String>,
}

/// Copies `from` to `to`, without the directories in `left`.
pub fn copy(from: &Path, to: &Path, left: &[PathBuf]) -> Result<Copied, CliError> {
    let left: Vec<PathBuf> = left
        .iter()
        .filter_map(|path| std::fs::canonicalize(path).ok())
        .collect();
    let mut copied = Copied::default();
    let mut waiting = vec![PathBuf::new()];
    while let Some(relative) = waiting.pop() {
        let here = from.join(&relative);
        create(&to.join(&relative))?;
        let entries = std::fs::read_dir(&here).map_err(|error| failed("read", &here, &error))?;
        for entry in entries {
            let entry = entry.map_err(|error| failed("read", &here, &error))?;
            let name = entry.file_name();
            let word = name.to_string_lossy();
            let path = relative.join(&name);
            let kind = entry
                .file_type()
                .map_err(|error| failed("read", &entry.path(), &error))?;
            let stays = NEVER.contains(&word.as_ref())
                || (relative.as_os_str().is_empty() && NOT_AT_THE_TOP.contains(&word.as_ref()))
                // Not followed: a link out of the project would bring what is not its own.
                || kind.is_symlink()
                || (kind.is_dir() && is_backend(&entry.path(), &left));
            if stays {
                if !NEVER.contains(&word.as_ref()) {
                    copied.left.push(path.to_string_lossy().replace('\\', "/"));
                }
            } else if kind.is_dir() {
                waiting.push(path);
            } else if kind.is_file() {
                let target = to.join(&path);
                std::fs::copy(entry.path(), &target)
                    .map_err(|error| failed("copy", &entry.path(), &error))?;
                copied.files += 1;
            }
        }
    }
    copied.left.sort();
    Ok(copied)
}

/// One of `left`, a Rust crate, or Cargo's build directory (it carries `CACHEDIR.TAG`).
fn is_backend(directory: &Path, left: &[PathBuf]) -> bool {
    directory.join("Cargo.toml").is_file()
        || directory.join("CACHEDIR.TAG").is_file()
        || std::fs::canonicalize(directory).is_ok_and(|path| left.contains(&path))
}
