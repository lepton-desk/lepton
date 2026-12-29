//! A project's sources as `lepton migrate` reads them: which files, what they import, the
//! commands they declare and call. Searched as text, not parsed.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Larger sources are bundles, not something written by hand.
const LARGEST_SOURCE: u64 = 1024 * 1024;

const PAGE_EXTENSIONS: [&str; 9] = [
    "ts", "tsx", "js", "jsx", "mjs", "vue", "svelte", "astro", "html",
];

/// Directories that hold what tools wrote, or what somebody else did.
const SKIPPED: [&str; 7] = [
    "node_modules",
    "target",
    "dist",
    "build",
    "out",
    "gen",
    "src-tauri",
];

#[derive(Debug, PartialEq, Eq)]
pub struct Import {
    /// `api/core`, `plugin-fs`.
    pub module: String,
    pub names: Vec<String>,
    pub line: usize,
}

/// What a source imports from `@tauri-apps/*`, types left out.
pub fn imports(text: &str) -> Vec<Import> {
    const SCOPE: &str = "@tauri-apps/";
    let mut out = Vec::new();
    for (at, _) in text.match_indices(SCOPE) {
        let before = &text[..at];
        let Some(quote) = before
            .chars()
            .next_back()
            .filter(|c| matches!(c, '"' | '\'' | '`'))
        else {
            continue;
        };
        let rest = &text[at + SCOPE.len()..];
        let Some(module) = rest.find(quote).map(|end| rest[..end].to_owned()) else {
            continue;
        };
        let before = before[..at - 1].trim_end();
        let line = before.matches('\n').count() + 1;
        let names = if let Some(clause) = before.strip_suffix("from") {
            // The statement's own keyword: the last one before `from`.
            let Some(start) = clause.rfind("import") else {
                continue;
            };
            named(clause[start + "import".len()..].trim(), text)
        } else if before
            .strip_suffix('(')
            .is_some_and(|head| head.trim_end().ends_with("import"))
        {
            vec!["import()".to_owned()]
        } else {
            continue;
        };
        if module == "api" {
            // Tauri 1 gives its modules, and `invoke`, from the package's own name.
            out.extend(names.into_iter().map(|name| match name.as_str() {
                "invoke" => Import {
                    module: "api/tauri".to_owned(),
                    names: vec![name],
                    line,
                },
                _ => Import {
                    names: members(text, &name),
                    module: format!("api/{name}"),
                    line,
                },
            }));
        } else if !names.is_empty() {
            out.push(Import {
                module,
                names,
                line,
            });
        }
    }
    out
}

/// The names of `{ a, b as c, type D }`, or what is used of `* as fs`.
fn named(clause: &str, text: &str) -> Vec<String> {
    if clause.starts_with("type ") || clause.starts_with("type{") {
        return Vec::new();
    }
    if let Some(alias) = clause
        .strip_prefix('*')
        .and_then(|rest| rest.trim_start().strip_prefix("as "))
    {
        return members(text, alias.trim());
    }
    let Some((_, list)) = clause.split_once('{') else {
        return Vec::new();
    };
    list.trim_end_matches('}')
        .split(',')
        .map(str::trim)
        .filter(|name| !name.starts_with("type "))
        .filter_map(|name| {
            let mut words = name.split_whitespace();
            let imported = words.next()?;
            let local = words.nth(1).unwrap_or(imported);
            // A capital is a class or an enum when it is made or read, else a type.
            let is_type = imported.starts_with(char::is_uppercase)
                && !text.contains(&format!("new {local}"))
                && members(text, local).is_empty();
            (!is_type).then(|| imported.to_owned())
        })
        .collect()
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

/// Every `x` of `alias.x` in `text`.
fn members(text: &str, alias: &str) -> Vec<String> {
    let found: BTreeSet<String> = text
        .match_indices(&format!("{alias}."))
        .filter(|(at, _)| {
            !text[..*at]
                .chars()
                .next_back()
                .is_some_and(|c| is_word(c) || c == '.')
        })
        .map(|(at, found)| {
            text[at + found.len()..]
                .chars()
                .take_while(|c| is_word(*c))
                .collect()
        })
        .filter(|name: &String| !name.is_empty())
        .collect();
    found.into_iter().collect()
}

/// Whether `text` has `name` as a string of its own. Not only in `invoke("name")`: generated
/// bindings call `invoke` by another name (tauri-specta's `__TAURI_INVOKE`).
pub fn quotes(text: &str, name: &str) -> bool {
    text.match_indices(name).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        before.is_some_and(|c| matches!(c, '"' | '\'' | '`'))
            && text[at + name.len()..].chars().next() == before
    })
}

/// The functions under `#[tauri::command]`, with the line of each.
pub fn commands(text: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut waiting = false;
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.starts_with("//") {
            continue;
        }
        waiting = waiting || line.contains("#[tauri::command") || line.starts_with("#[command");
        if !waiting {
            continue;
        }
        let Some(at) = line
            .find("fn ")
            .filter(|at| *at == 0 || line[..*at].ends_with(' '))
        else {
            continue;
        };
        let name: String = line[at + 3..].chars().take_while(|c| is_word(*c)).collect();
        if !name.is_empty() {
            out.push((index + 1, name));
        }
        waiting = false;
    }
    out
}

/// The function that starts on `line`, up to its body, on one line.
pub fn signature(text: &str, line: usize) -> String {
    let rest: Vec<&str> = text.lines().skip(line.saturating_sub(1)).take(30).collect();
    let rest = rest.join(" ");
    let head = rest.split(['{', ';']).next().unwrap_or_default();
    head.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The path as the report shows it, with `/` on every system.
fn placed(path: &Path, root: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .display()
        .to_string()
        .replace('\\', "/")
}

pub fn read(path: &Path, root: &Path, unread: &mut Vec<String>) -> Option<String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Some(text),
        Err(error) => {
            unread.push(format!("{}: {error}", placed(path, root)));
            None
        }
    }
}

/// The page's sources: under `root`, without what tools wrote.
pub fn page_sources(root: &Path, unread: &mut Vec<String>) -> Vec<(String, String)> {
    sources(root, &PAGE_EXTENSIONS, root, unread)
}

/// Every file under `directory` with one of `extensions`, by path. Links are not followed.
pub fn sources(
    directory: &Path,
    extensions: &[&str],
    root: &Path,
    unread: &mut Vec<String>,
) -> Vec<(String, String)> {
    let mut files: Vec<PathBuf> = Vec::new();
    let mut waiting = vec![directory.to_path_buf()];
    while let Some(current) = waiting.pop() {
        let entries = match std::fs::read_dir(&current) {
            Ok(entries) => entries,
            Err(error) => {
                unread.push(format!("{}: {error}", placed(&current, root)));
                continue;
            }
        };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = entry.path();
            if kind.is_dir() {
                if !name.starts_with('.') && !SKIPPED.contains(&name.as_str()) {
                    waiting.push(path);
                }
            } else if kind.is_file()
                && path
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| extensions.contains(&e))
            {
                if entry
                    .metadata()
                    .is_ok_and(|data| data.len() > LARGEST_SOURCE)
                {
                    unread.push(format!("{}: larger than 1 MiB", placed(&path, root)));
                } else {
                    files.push(path);
                }
            }
        }
    }
    files.sort();
    files
        .into_iter()
        .filter_map(|path| read(&path, root, unread).map(|text| (placed(&path, root), text)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{commands, imports, quotes};
    use lepton_orchestrator::testing::Failure;
    use lepton_orchestrator::{assert_eq, ensure};

    #[test]
    fn imports_are_read_over_lines_and_types_left_out() -> Result<(), Failure> {
        let found = imports(
            "import type { Event } from \"@tauri-apps/api/event\";\nimport {\n  open as pick,\n  type SaveDialogOptions,\n  save,\n} from \"@tauri-apps/plugin-dialog\";\nconst os = await import('@tauri-apps/plugin-os');\nimport { Theme as T, Channel } from '@tauri-apps/api/core';\nnew Channel();\n",
        );
        let read: Vec<(&str, Vec<&str>, usize)> = found
            .iter()
            .map(|import| {
                (
                    import.module.as_str(),
                    import.names.iter().map(String::as_str).collect(),
                    import.line,
                )
            })
            .collect();
        assert_eq!(
            read,
            vec![
                ("plugin-dialog", vec!["open", "save"], 6),
                ("plugin-os", vec!["import()"], 7),
                ("api/core", vec!["Channel"], 8),
            ]
        );
        Ok(())
    }

    #[test]
    fn commands_and_calls_are_found_as_written() -> Result<(), Failure> {
        assert_eq!(
            commands(
                "#[tauri::command(async)]\n#[allow(x)]\npub(crate) fn save_all<R: Runtime>() {}\nfn other() {}\n"
            ),
            vec![(3, "save_all".to_owned())]
        );
        let page = "greet: () => __TAURI_INVOKE<string>('greet'), saveAll: 1";
        ensure!(quotes(page, "greet"), "a generated binding calls it");
        ensure!(!quotes(page, "save"), "part of a word is not a call");
        Ok(())
    }
}
