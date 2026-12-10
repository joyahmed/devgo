//! Editors the user lists, so a new one needs a line and not a rebuild.
//!
//! `extra_editors.json` sits beside targets.json in the app data dir. It is
//! read on every scan, never written: DevGo does not create it, and a file
//! that is missing is the normal case and means no extras. A file that
//! cannot be read or parsed also means no extras, with a line in the log;
//! one bad entry costs only that entry. Detection only proposes, as with
//! the built-in tables: a found extra is offered in the scan list and the
//! user still clicks Add.
//!
//! ```json
//! [
//!   { "name": "Fresh", "exe": "fresh", "terminal": true },
//!   { "id": "lapce", "name": "Lapce", "exe": "lapce", "open_arg": "\"{path}\"" }
//! ]
//! ```
//!
//! A terminal editor is launched like nvim and hx (a Windows Terminal tab
//! in `{path}` running `<exe> <open_arg>`) and is also looked for inside
//! running distros, like the IN_DISTRO table. A GUI one is run as
//! `<exe> <open_arg>` and is looked for on the Windows side only.

use std::path::Path;

use serde::Deserialize;

use crate::services::runtime_log::log_line;

pub const FILE_NAME: &str = "extra_editors.json";

/// One entry of the file, already checked (see `check`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ExtraEditor {
    /// the row's id; empty means the exe. A terminal editor's id is its exe,
    /// as nvim's is, so its Windows row and its distro row are one row
    #[serde(default)]
    pub id: String,
    /// empty means the exe
    #[serde(default)]
    pub name: String,
    /// the command as it is on PATH, a bare name: `fresh`, not a path
    pub exe: String,
    /// a console editor (nvim-like) rather than a windowed one
    #[serde(default)]
    pub terminal: bool,
    /// a terminal editor: what follows the exe, default `.` (it starts in
    /// the project folder). A GUI editor: the whole args line, default
    /// `"{path}"`
    #[serde(default)]
    pub open_arg: Option<String>,
}

impl ExtraEditor {
    /// The args the row is written with, the default filled in.
    pub fn open_arg(&self) -> &str {
        match &self.open_arg {
            Some(a) if !a.trim().is_empty() => a.trim(),
            _ if self.terminal => ".",
            _ => "\"{path}\"",
        }
    }
}

/// The extras in `dir`, each problem logged. Never fails.
pub fn load(dir: &Path) -> Vec<ExtraEditor> {
    let (extras, warnings) = read(&dir.join(FILE_NAME));
    for w in warnings {
        log_line!("[DevGo] {FILE_NAME}: {w}");
    }
    extras
}

/// The file's extras and what was wrong with it. A missing file is no
/// extras and no warning.
pub(crate) fn read(path: &Path) -> (Vec<ExtraEditor>, Vec<String>) {
    match std::fs::read_to_string(path) {
        Ok(data) => parse(&data),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            (Vec::new(), Vec::new())
        }
        Err(e) => (
            Vec::new(),
            vec![format!("could not read it, no extra editors: {e}")],
        ),
    }
}

/// A JSON list of entries. Not a list at all is no extras; a bad entry, or
/// a second entry with an id already used, is skipped on its own.
pub(crate) fn parse(data: &str) -> (Vec<ExtraEditor>, Vec<String>) {
    let mut warnings = Vec::new();
    let raw: Vec<serde_json::Value> = match serde_json::from_str(data) {
        Ok(v) => v,
        Err(e) => {
            warnings.push(format!(
                "not a JSON list of editors, no extra editors: {e}"
            ));
            return (Vec::new(), warnings);
        }
    };
    let mut out: Vec<ExtraEditor> = Vec::new();
    for (i, value) in raw.into_iter().enumerate() {
        let entry = serde_json::from_value::<ExtraEditor>(value)
            .map_err(|e| e.to_string())
            .and_then(check);
        match entry {
            Ok(e) if out.iter().any(|o| o.id.eq_ignore_ascii_case(&e.id)) => {
                warnings.push(format!(
                    "entry {i} skipped: the id \"{}\" is used twice",
                    e.id
                ));
            }
            Ok(e) => out.push(e),
            Err(why) => warnings.push(format!("entry {i} skipped: {why}")),
        }
    }
    (out, warnings)
}

// a name that is safe in a where.exe argument and in the bash loop that
// asks a distro (present_in_distro): no space, quote or shell character
fn plain_name(s: &str) -> bool {
    !s.is_empty()
        && s.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '+')
        })
}

fn check(mut e: ExtraEditor) -> Result<ExtraEditor, String> {
    e.exe = e.exe.trim().to_string();
    e.id = e.id.trim().to_string();
    e.name = e.name.trim().to_string();
    if !plain_name(&e.exe) {
        return Err(format!(
            "exe \"{}\" must be a bare command name (letters, digits, . _ - +)",
            e.exe
        ));
    }
    if e.id.is_empty() {
        e.id = e.exe.clone();
    }
    if !plain_name(&e.id) {
        return Err(format!("id \"{}\" has characters an id cannot", e.id));
    }
    if e.terminal && e.id != e.exe {
        return Err(format!(
            "a terminal editor's id is its exe (\"{}\"), not \"{}\"",
            e.exe, e.id
        ));
    }
    if e.name.is_empty() {
        e.name = e.exe.clone();
    }
    Ok(e)
}

/// The extras whose id no built-in row has, and a line for each one that
/// does. A built-in is never shadowed: its row knows things a line in a
/// file cannot (Program Files, App Paths, the VS Code remote form).
pub(crate) fn without_builtins<'a>(
    extras: &'a [ExtraEditor],
    builtin: &[&str],
) -> (Vec<&'a ExtraEditor>, Vec<String>) {
    let mut kept = Vec::new();
    let mut warnings = Vec::new();
    for e in extras {
        if builtin.iter().any(|b| b.eq_ignore_ascii_case(&e.id)) {
            warnings.push(format!(
                "\"{}\" is ignored: DevGo already looks for that id",
                e.id
            ));
        } else {
            kept.push(e);
        }
    }
    (kept, warnings)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir()
            .join(format!("devgo-extra-editors-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_good_file_is_read_with_its_defaults_filled() {
        let dir = scratch("good");
        std::fs::write(
            dir.join(FILE_NAME),
            r#"[
                {"name": "Fresh", "exe": "fresh", "terminal": true},
                {"id": "lapce", "name": "Lapce", "exe": "lapce"},
                {"exe": "kak", "terminal": true, "open_arg": "-n ."}
            ]"#,
        )
        .unwrap();
        let (extras, warnings) = read(&dir.join(FILE_NAME));
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(extras.len(), 3);
        assert_eq!(extras[0].id, "fresh");
        assert_eq!(extras[0].open_arg(), ".");
        assert!(!extras[1].terminal);
        assert_eq!(extras[1].open_arg(), "\"{path}\"");
        assert_eq!(extras[2].name, "kak", "no name reads as the exe");
        assert_eq!(extras[2].open_arg(), "-n .");
        assert_eq!(load(&dir), extras);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_missing_file_is_no_extras_and_no_warning() {
        let dir = scratch("missing");
        let (extras, warnings) = read(&dir.join(FILE_NAME));
        assert!(extras.is_empty());
        assert!(warnings.is_empty());
        assert!(load(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bad_json_is_no_extras_and_a_warning() {
        for bad in ["", "{", "{\"exe\": \"fresh\"}", "[{\"exe\": \"fresh\""] {
            let (extras, warnings) = parse(bad);
            assert!(extras.is_empty(), "{bad:?}");
            assert_eq!(warnings.len(), 1, "{bad:?}");
        }
        // and load does not panic on it
        let dir = scratch("bad");
        std::fs::write(dir.join(FILE_NAME), "not json").unwrap();
        assert!(load(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_bad_entry_costs_only_itself() {
        let (extras, warnings) = parse(
            r#"[
                {"name": "no exe"},
                {"exe": "rm -rf ~", "terminal": true},
                {"exe": "x;reboot"},
                {"id": "my-fresh", "exe": "fresh", "terminal": true},
                {"exe": "lapce", "terminal": "yes"},
                {"exe": "zed"},
                {"id": "ZED", "exe": "zeditor"},
                {"exe": "kak", "terminal": true}
            ]"#,
        );
        let ids: Vec<&str> = extras.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, ["zed", "kak"]);
        assert_eq!(warnings.len(), 6, "{warnings:?}");
        assert!(warnings[5].contains("used twice"), "{warnings:?}");
    }

    #[test]
    fn an_extra_with_a_builtin_id_is_dropped() {
        let (extras, _) = parse(
            r#"[{"exe": "nvim", "terminal": true}, {"exe": "kak", "terminal": true}]"#,
        );
        let (kept, warnings) = without_builtins(&extras, &["vscode", "NVIM"]);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].id, "kak");
        assert_eq!(warnings.len(), 1);
    }
}
