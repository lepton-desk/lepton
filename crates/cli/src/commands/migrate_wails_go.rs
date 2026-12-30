//! What `lepton migrate wails` reads of Go code: the version in `go.mod`, the options a
//! window is made with, and the methods bound to the page. Searched as text, not parsed:
//! what could not be followed is said.

use super::migrate::Effort;
use super::migrate_source::is_word;

pub const MODULE: &str = "github.com/wailsapp/wails";

/// Methods Wails 3 calls itself.
const LIFECYCLE: [&str; 4] = [
    "ServiceName",
    "ServiceStartup",
    "ServiceShutdown",
    "ServeHTTP",
];

/// Wails 3's own services, by the package under `pkg/services`.
pub const SERVICES: &[(&str, Effort, &str)] = &[
    (
        "notifications",
        Effort::Changes,
        "the web's Notification; allow it in webPermissions",
    ),
    (
        "kvstore",
        Effort::Changes,
        "a JSON file with @lepton-desk/plugin-fs",
    ),
    (
        "sqlite",
        Effort::ByHand,
        "a database opened from the Zig core",
    ),
    (
        "log",
        Effort::Changes,
        "console in the page, std.log in Zig",
    ),
    (
        "fileserver",
        Effort::Missing,
        "files are read with @lepton-desk/plugin-fs",
    ),
    (
        "dock",
        Effort::Missing,
        "no macOS, and no badge on the taskbar",
    ),
];

/// What only the Go code shows: a name, what to look for, and what it is in Lepton.
pub const BACKEND: &[(&str, &[&str], Effort, &str)] = &[
    (
        "tray icon",
        &[".SystemTray.New", "NewSystemTray(", "systray."],
        Effort::Missing,
        "no tray icon yet",
    ),
    (
        "menu bar",
        &[
            "menu.NewMenu(",
            "menu.NewMenuFromItems(",
            ".Menu.Set(",
            ".Menu.SetApplicationMenu(",
            ".SetMenu(",
        ],
        Effort::Missing,
        "no menu bar; popupMenu in @lepton-desk/api/window is for context menus",
    ),
    (
        "context menus from Go",
        &[".ContextMenu.New(", ".ContextMenu.Add("],
        Effort::Changes,
        "popupMenu in @lepton-desk/api/window",
    ),
    (
        "global shortcuts",
        &[".GlobalShortcut."],
        Effort::Missing,
        "no global shortcuts yet",
    ),
    (
        "starting with the system",
        &[".Autostart."],
        Effort::Missing,
        "not yet",
    ),
    (
        "updater",
        &[".Updater.Init(", ".Updater.CheckAndInstall("],
        Effort::Missing,
        "no updater yet",
    ),
    (
        "one running copy",
        &["SingleInstanceLock:", "SingleInstance:"],
        Effort::Changes,
        "built in; onOpened in @lepton-desk/api/app",
    ),
    (
        "hidden instead of closed",
        &["HideWindowOnClose:"],
        Effort::Missing,
        "no hiding yet",
    ),
    (
        "file dialogs from Go",
        &[
            "runtime.OpenFileDialog(",
            "runtime.OpenMultipleFilesDialog(",
            "runtime.OpenDirectoryDialog(",
            "runtime.SaveFileDialog(",
            ".Dialog.OpenFile(",
            ".Dialog.SaveFile(",
        ],
        Effort::Changes,
        "open and save in @lepton-desk/plugin-dialog, called by the page",
    ),
    (
        "message boxes from Go",
        &[
            "runtime.MessageDialog(",
            ".Dialog.Info(",
            ".Dialog.Question(",
            ".Dialog.Warning(",
            ".Dialog.Error(",
        ],
        Effort::Changes,
        "a <dialog> of the page, or alert()",
    ),
    (
        "events from Go",
        &["runtime.EventsEmit(", ".Event.Emit(", ".Events.Emit("],
        Effort::ByHand,
        "events.emit, named in core.events.Declared",
    ),
    (
        "events to Go",
        &["runtime.EventsOn(", ".Event.On("],
        Effort::ByHand,
        "a command: the page sends the core no events",
    ),
];

/// The major version and the version `go.mod` requires.
pub fn wails(module: &str) -> Option<(u64, String)> {
    module.lines().find_map(|line| {
        let line = line.trim();
        let line = line.strip_prefix("require").unwrap_or(line).trim();
        let mut words = line.strip_prefix(MODULE)?.split_whitespace();
        // Wails 1 has no `/v1`: the version comes at once.
        let first = words.next()?;
        let (path, version) = match first.strip_prefix("/v") {
            Some(major) => (major, words.next()?),
            None => ("1", first),
        };
        let major = path.parse().ok()?;
        version
            .starts_with('v')
            .then(|| (major, version[1..].to_owned()))
    })
}

/// How many modules the project itself requires, Wails left out.
pub fn direct(module: &str) -> usize {
    let mut block = false;
    module
        .lines()
        .map(str::trim)
        .filter(|line| {
            if *line == "require (" {
                block = true;
                return false;
            }
            if *line == ")" {
                block = false;
            }
            (block || line.starts_with("require "))
                && line.contains(" v")
                && !line.starts_with("//")
                && !line.ends_with("// indirect")
                && !line.contains(MODULE)
        })
        .count()
}

/// The text between the braces `start` opens.
pub fn constructed<'a>(code: &'a str, start: &str) -> Option<&'a str> {
    let from = code.find(start)? + start.len();
    let rest = &code[from..];
    closed(rest, '{', '}').map(|end| &rest[..end])
}

/// Where the bracket opened before `text` closes. Strings and comments are passed over.
fn closed(text: &str, open: char, close: char) -> Option<usize> {
    let mut depth = 0_usize;
    let mut quote = None;
    let mut before = ' ';
    let mut comment = false;
    for (at, c) in text.char_indices() {
        if comment {
            comment = c != '\n';
        } else if let Some(end) = quote {
            if c == end && (before != '\\' || end == '`') {
                quote = None;
            }
            // `\\` is one character: it does not escape what follows.
            before = if before == '\\' && c == '\\' { ' ' } else { c };
            continue;
        } else if c == '/' && before == '/' {
            comment = true;
        } else if matches!(c, '"' | '`' | '\'') {
            quote = Some(c);
        } else if c == open {
            depth += 1;
        } else if c == close {
            if depth == 0 {
                return Some(at);
            }
            depth -= 1;
        }
        before = c;
    }
    None
}

/// The value of `key:` among a literal's own lines.
pub fn value<'a>(options: &'a str, key: &str) -> Option<&'a str> {
    options.lines().find_map(|line| {
        let rest = line.trim().strip_prefix(key)?.trim_start();
        Some(
            rest.strip_prefix(':')?
                .split("//")
                .next()?
                .trim()
                .trim_end_matches(','),
        )
    })
}

/// A value written as a string.
pub fn text(options: &str, key: &str) -> Option<String> {
    let (_, rest) = value(options, key)?.split_once('"')?;
    rest.split_once('"')
        .filter(|(_, after)| after.is_empty())
        .map(|(text, _)| text.to_owned())
}

/// A value written as a whole number.
pub fn number(options: &str, key: &str) -> Option<u32> {
    value(options, key)?.parse().ok()
}

/// The first window, where the Go code writes it as plain values.
#[derive(Debug, Default)]
pub struct Shape {
    pub title: Option<String>,
    pub size: Option<(u32, u32)>,
    pub frameless: bool,
}

pub fn window(go: &[(String, String)]) -> Shape {
    let options = ["options.App{", "WebviewWindowOptions{"]
        .iter()
        .find_map(|start| go.iter().find_map(|(_, code)| constructed(code, start)));
    options.map_or_else(Shape::default, |options| Shape {
        title: text(options, "Title"),
        size: number(options, "Width").zip(number(options, "Height")),
        frameless: value(options, "Frameless") == Some("true"),
    })
}

impl Shape {
    /// For the report; `None` when nothing was written plainly.
    pub fn words(&self) -> Option<String> {
        let mut words = Vec::new();
        words.extend(self.title.as_ref().map(|title| format!("\"{title}\"")));
        words.extend(
            self.size
                .map(|(width, height)| format!("{width} × {height}")),
        );
        words.extend(self.frameless.then(|| "decorations: false".to_owned()));
        (!words.is_empty()).then(|| words.join(", "))
    }
}

/// The line `needle` is on, from 1.
pub fn position(code: &str, needle: &str) -> usize {
    code.find(needle)
        .map_or(1, |at| code[..at].matches('\n').count() + 1)
}

#[derive(Debug, PartialEq, Eq)]
pub struct Method {
    /// The Go type.
    pub of: String,
    pub name: String,
    pub signature: String,
    pub place: String,
    /// The page has the name in it.
    pub called: bool,
}

#[derive(Debug, Default)]
pub struct Bound {
    pub methods: Vec<Method>,
    /// Bound, but of a type that was not found.
    pub unknown: Vec<String>,
}

/// The exported methods of what `Bind` (2) and `NewService` (3) are given.
pub fn bound(go: &[(String, String)]) -> Bound {
    let mut out = Bound::default();
    let mut seen: Vec<Type> = Vec::new();
    for (place, code) in go {
        for given in given(code) {
            // Wails 3's own services are listed by their import.
            if own_service(code, &given) {
                continue;
            }
            match type_of(go, place, code, &given, 0) {
                Some(found) if seen.contains(&found) => {}
                Some(found) => {
                    out.methods.extend(methods(go, &found));
                    seen.push(found);
                }
                None => out.unknown.push(format!(
                    "{place}: the type of {given}, which the page can call, was not found"
                )),
            }
        }
    }
    out
}

/// The expressions given to the page.
fn given(code: &str) -> Vec<String> {
    let mut out = Vec::new();
    for start in ["Bind: []interface{}{", "Bind: []any{"] {
        // gofmt aligns the values of a literal.
        let spaced = start.trim_start_matches("Bind: ");
        for (at, _) in code.match_indices(spaced) {
            if !code[..at].trim_end().ends_with("Bind:") {
                continue;
            }
            let rest = &code[at + spaced.len()..];
            if let Some(end) = closed(rest, '{', '}') {
                out.extend(split(&rest[..end]));
            }
        }
    }
    for start in [
        "application.NewService",
        "application.NewServiceWithOptions",
    ] {
        for (at, _) in code.match_indices(start) {
            let line = code[..at].rfind('\n').map_or(0, |line| line + 1);
            if code[line..at].trim_start().starts_with("//") {
                continue;
            }
            let rest = &code[at + start.len()..];
            // `NewService[T](…)`.
            let rest = match rest.strip_prefix('[') {
                Some(inner) => match inner.split_once(']') {
                    Some((_, rest)) => rest,
                    None => continue,
                },
                None => rest,
            };
            if let Some(rest) = rest.strip_prefix('(')
                && let Some(end) = closed(rest, '(', ')')
            {
                out.extend(split(&rest[..end]).into_iter().take(1));
            }
        }
    }
    out
}

/// The parts of a list, at its own commas.
fn split(list: &str) -> Vec<String> {
    let list: String = list
        .lines()
        .map(|line| line.split("//").next().unwrap_or_default().trim())
        .collect();
    let mut out = Vec::new();
    let mut depth = 0_i32;
    let mut part = String::new();
    for c in list.chars() {
        match c {
            '(' | '{' | '[' => depth += 1,
            ')' | '}' | ']' => depth -= 1,
            ',' if depth == 0 => {
                out.push(std::mem::take(&mut part));
                continue;
            }
            _ => {}
        }
        part.push(c);
    }
    out.push(part);
    out.into_iter()
        .map(|part| part.trim().to_owned())
        .filter(|part| !part.is_empty())
        .collect()
}

fn own_service(code: &str, given: &str) -> bool {
    given.split_once('.').is_some_and(|(package, _)| {
        let package = package.trim_start_matches('&');
        code.contains(&format!("{MODULE}/v3/pkg/services/{package}\""))
    })
}

/// A Go type: its package's directory, and its name.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Type {
    directory: String,
    name: String,
}

fn directory(place: &str) -> &str {
    place
        .rsplit_once('/')
        .map_or("", |(directory, _)| directory)
}

/// The files of the package `name` as seen from `place`: its own for a name without one.
fn package<'a>(
    go: &'a [(String, String)],
    place: &'a str,
    name: Option<&'a str>,
) -> impl Iterator<Item = &'a (String, String)> {
    go.iter().filter(move |(file, code)| match name {
        None => directory(file) == directory(place),
        Some(name) => code
            .lines()
            .any(|line| line.trim_end() == format!("package {name}")),
    })
}

/// The type of an expression: `&App{}`, `NewApp()`, `services.New(x)`, or a variable that
/// was given one of them.
fn type_of(
    go: &[(String, String)],
    place: &str,
    code: &str,
    expression: &str,
    depth: u8,
) -> Option<Type> {
    if depth > 3 {
        return None;
    }
    let expression = expression.trim().trim_start_matches('&');
    let end = expression.find(|c: char| !is_word(c) && c != '.');
    let (path, rest) = expression.split_at(end.unwrap_or(expression.len()));
    let (from, name) = match path.split_once('.') {
        Some((package, name)) => (Some(package), name),
        None => (None, path),
    };
    if name.is_empty() || name.contains('.') {
        return None;
    }
    if rest.starts_with('{') {
        return declared(go, place, from, name);
    }
    if rest.starts_with('(') {
        if from.is_none() && name == "new" {
            return type_of(
                go,
                place,
                code,
                &format!("{}{{", &rest[1..rest.len() - 1]),
                depth + 1,
            );
        }
        return package(go, place, from).find_map(|(file, code)| {
            let result = result(code, name)?;
            let (from, name) = match result.split_once('.') {
                Some((package, name)) => (Some(package), name),
                None => (None, result.as_str()),
            };
            declared(go, file, from, name)
        });
    }
    // A variable of this file.
    code.lines().find_map(|line| {
        let line = line.trim().trim_start_matches("var ");
        let (names, value) = line.split_once(":=").or_else(|| line.split_once('='))?;
        let first = names.split([',', ' ']).next()?.trim();
        (first == name && value.trim() != expression)
            .then(|| type_of(go, place, code, value, depth + 1))?
    })
}

fn declared(go: &[(String, String)], place: &str, from: Option<&str>, name: &str) -> Option<Type> {
    package(go, place, from)
        .find(|(_, code)| {
            code.lines().any(|line| {
                line.trim()
                    .strip_prefix("type ")
                    .and_then(|line| line.trim_start().strip_prefix(name))
                    .is_some_and(|rest| rest.starts_with([' ', '[']))
            })
        })
        .map(|(file, _)| Type {
            directory: directory(file).to_owned(),
            name: name.to_owned(),
        })
}

/// The first result of the function `name`, without its `*`.
fn result(code: &str, name: &str) -> Option<String> {
    let start = format!("func {name}(");
    let at = code
        .match_indices(&start)
        .map(|(at, _)| at)
        .find(|at| *at == 0 || code[..*at].ends_with('\n'))?;
    let rest = &code[at + start.len()..];
    let rest = rest[closed(rest, '(', ')')? + 1..].trim_start();
    let result: String = rest
        .trim_start_matches(['(', '*'])
        .chars()
        .take_while(|c| is_word(*c) || *c == '.')
        .collect();
    (!result.is_empty()).then_some(result)
}

/// The function that starts on line `index`, up to its body, on one line.
fn signature(code: &str, index: usize) -> String {
    let mut words = Vec::new();
    // A parameter list longer than this is not worth a comment.
    for line in code.lines().skip(index).take(12) {
        let line = line.trim();
        // `{` ends the line, or opens and closes on it; `interface{}` and `struct{}` do not.
        let body = line.find(" {").map(|at| &line[..at]);
        words.push(body.unwrap_or(line));
        if body.is_some() {
            break;
        }
    }
    words.join(" ")
}

/// The exported methods of a type, in the files of its package.
fn methods(go: &[(String, String)], of: &Type) -> Vec<Method> {
    let mut out: Vec<Method> = Vec::new();
    for (place, code) in go {
        if directory(place) != of.directory {
            continue;
        }
        for (index, line) in code.lines().enumerate() {
            let Some((receiver, rest)) = line
                .strip_prefix("func (")
                .and_then(|rest| rest.split_once(')'))
            else {
                continue;
            };
            let receiver = receiver.rsplit([' ', '*']).next().unwrap_or_default();
            let receiver = receiver.split('[').next().unwrap_or_default();
            let name: String = rest
                .trim_start()
                .chars()
                .take_while(|c| is_word(*c))
                .collect();
            if receiver != of.name
                || !name.starts_with(char::is_uppercase)
                || LIFECYCLE.contains(&name.as_str())
                // One for each system, under build tags, is one method.
                || out.iter().any(|method| method.name == name)
            {
                continue;
            }
            out.push(Method {
                of: of.name.clone(),
                name,
                signature: signature(code, index),
                place: format!("{place}:{}", index + 1),
                called: false,
            });
        }
    }
    out
}
