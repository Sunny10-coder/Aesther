//! Launcher result providers. One query fans out to calculator, applications,
//! user files and explicit commands. Apps rank first after an exact calculator
//! answer; file matches follow; a leading '>' produces a command row.

use crate::{discover_apps, fuzzy_rank, open_path, score, AppEntry};
use std::path::{Path, PathBuf};

/// What a result row represents, so the shell performs the correct action.
#[derive(Debug, Clone, PartialEq)]
pub enum ResultKind {
    App(PathBuf),
    File(PathBuf),
    Calculator(String),
    Command(String),
}

#[derive(Debug, Clone)]
pub struct LaunchResult {
    pub title: String,
    pub detail: String,
    pub kind: ResultKind,
}

impl LaunchResult {
    /// Path whose shell icon represents this row, if any.
    pub fn icon_path(&self) -> Option<&Path> {
        match &self.kind {
            ResultKind::App(p) | ResultKind::File(p) => Some(p.as_path()),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
struct FileEntry {
    name_lower: String,
    name: String,
    path: PathBuf,
}

/// Maximum user files kept in the in-memory index.
const FILE_INDEX_LIMIT: usize = 20_000;
/// Directory depth scanned below each user root.
const FILE_INDEX_DEPTH: usize = 3;

pub struct ProviderSet {
    apps: Vec<AppEntry>,
    files: Vec<FileEntry>,
}

impl ProviderSet {
    /// Discover Start Menu apps and index Desktop, Documents and Downloads.
    pub fn new() -> Self {
        let mut files = Vec::new();
        if let Ok(home) = std::env::var("USERPROFILE") {
            for sub in ["Desktop", "Documents", "Downloads"] {
                index_dir(&PathBuf::from(&home).join(sub), 0, &mut files);
            }
        }
        Self { apps: discover_apps(), files }
    }

    pub fn app_count(&self) -> usize {
        self.apps.len()
    }

    pub fn file_count(&self) -> usize {
        self.files.len()
    }

    /// Combined ranked results, capped at `max`.
    pub fn query(&self, query: &str, max: usize) -> Vec<LaunchResult> {
        let trimmed = query.trim();
        let mut out: Vec<LaunchResult> = Vec::new();

        if let Some(cmd) = trimmed.strip_prefix('>') {
            let cmd = cmd.trim();
            if !cmd.is_empty() {
                out.push(LaunchResult {
                    title: format!("Run {cmd}"),
                    detail: "Run as a command (standard user, no elevation)".into(),
                    kind: ResultKind::Command(cmd.to_string()),
                });
            }
            return out;
        }

        if let Some(answer) = evaluate(trimmed) {
            out.push(LaunchResult {
                title: answer.clone(),
                detail: format!("{trimmed} = {answer}    Enter copies the result"),
                kind: ResultKind::Calculator(answer),
            });
        }

        for app in fuzzy_rank(trimmed, &self.apps) {
            if out.len() >= max {
                return out;
            }
            out.push(LaunchResult {
                title: app.name.clone(),
                detail: "Application".into(),
                kind: ResultKind::App(app.target.clone()),
            });
        }

        // Files only for real queries; an empty query shows applications.
        if trimmed.chars().count() >= 2 {
            let q = trimmed.to_lowercase();
            let mut hits: Vec<(i32, &FileEntry)> = self
                .files
                .iter()
                .filter_map(|f| score(&q, &f.name_lower).map(|s| (s, f)))
                .collect();
            hits.sort_by(|a, b| b.0.cmp(&a.0));
            for (_, f) in hits.into_iter().take(max.saturating_sub(out.len())) {
                out.push(LaunchResult {
                    title: f.name.clone(),
                    detail: f.path.to_string_lossy().into_owned(),
                    kind: ResultKind::File(f.path.clone()),
                });
            }
        }
        out.truncate(max);
        out
    }

    /// Perform a row's action. Calculator copy is handled by the shell, which
    /// owns the window required by the Windows clipboard API.
    pub fn activate(&self, r: &LaunchResult) -> aether_core::Result<()> {
        match &r.kind {
            ResultKind::App(p) | ResultKind::File(p) => open_path(p),
            ResultKind::Command(cmd) => run_command(cmd),
            ResultKind::Calculator(_) => Ok(()),
        }
    }
}

impl Default for ProviderSet {
    fn default() -> Self {
        Self::new()
    }
}

fn index_dir(dir: &Path, depth: usize, out: &mut Vec<FileEntry>) {
    if depth > FILE_INDEX_DEPTH || out.len() >= FILE_INDEX_LIMIT {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        if out.len() >= FILE_INDEX_LIMIT {
            return;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || name.eq_ignore_ascii_case("desktop.ini") {
            continue;
        }
        let path = entry.path();
        let Ok(ft) = entry.file_type() else { continue };
        out.push(FileEntry { name_lower: name.to_lowercase(), name, path: path.clone() });
        // Do not follow symlinks/junctions (e.g. legacy "My Music" junctions).
        if ft.is_dir() && !ft.is_symlink() {
            index_dir(&path, depth + 1, out);
        }
    }
}

/// Split a typed command into program and arguments, then ShellExecute it.
/// Arguments are passed separately, never concatenated into a cmd.exe string.
fn run_command(cmd: &str) -> aether_core::Result<()> {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let (program, args) = match cmd.split_once(' ') {
        Some((p, a)) => (p, a.trim()),
        None => (cmd, ""),
    };
    let file = HSTRING::from(program);
    let params = HSTRING::from(args);
    let result = unsafe {
        ShellExecuteW(
            None,
            windows::core::w!("open"),
            PCWSTR(file.as_ptr()),
            if args.is_empty() { PCWSTR::null() } else { PCWSTR(params.as_ptr()) },
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if result.0 as isize > 32 {
        Ok(())
    } else {
        Err(aether_core::AetherError::Windows(result.0 as u32))
    }
}

/// Infix calculator: + - * / ^ %, parentheses, decimals, unary minus.
/// Returns None unless the entire query is a valid expression with an operator.
pub fn evaluate(expr: &str) -> Option<String> {
    let expr = expr.trim();
    let has_op = expr.bytes().skip(1).any(|b| matches!(b, b'+' | b'-' | b'*' | b'/' | b'^' | b'%'));
    let valid = expr.bytes().all(|b| {
        b.is_ascii_digit() || matches!(b, b'+' | b'-' | b'*' | b'/' | b'^' | b'%' | b'.' | b'(' | b')' | b' ')
    });
    if expr.is_empty() || !has_op || !valid {
        return None;
    }
    let mut p = Parser { bytes: expr.as_bytes(), pos: 0 };
    let v = p.expr()?;
    p.skip_ws();
    if p.pos != p.bytes.len() || !v.is_finite() {
        return None;
    }
    Some(format_number(v))
}

fn format_number(v: f64) -> String {
    if v.fract().abs() < 1e-9 && v.abs() < 1e15 {
        format!("{}", v.round() as i64)
    } else {
        let s = format!("{v:.8}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl Parser<'_> {
    fn skip_ws(&mut self) {
        while self.bytes.get(self.pos) == Some(&b' ') {
            self.pos += 1;
        }
    }
    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.bytes.get(self.pos).copied()
    }
    fn expr(&mut self) -> Option<f64> {
        let mut v = self.term()?;
        loop {
            match self.peek() {
                Some(b'+') => {
                    self.pos += 1;
                    v += self.term()?;
                }
                Some(b'-') => {
                    self.pos += 1;
                    v -= self.term()?;
                }
                _ => return Some(v),
            }
        }
    }
    fn term(&mut self) -> Option<f64> {
        let mut v = self.power()?;
        loop {
            match self.peek() {
                Some(b'*') => {
                    self.pos += 1;
                    v *= self.power()?;
                }
                Some(b'/') => {
                    self.pos += 1;
                    let d = self.power()?;
                    if d == 0.0 {
                        return None;
                    }
                    v /= d;
                }
                Some(b'%') => {
                    self.pos += 1;
                    let d = self.power()?;
                    if d == 0.0 {
                        return None;
                    }
                    v %= d;
                }
                _ => return Some(v),
            }
        }
    }
    fn power(&mut self) -> Option<f64> {
        let base = self.factor()?;
        if self.peek() == Some(b'^') {
            self.pos += 1;
            let exp = self.power()?;
            return Some(base.powf(exp));
        }
        Some(base)
    }
    fn factor(&mut self) -> Option<f64> {
        match self.peek() {
            Some(b'-') => {
                self.pos += 1;
                Some(-self.factor()?)
            }
            Some(b'(') => {
                self.pos += 1;
                let v = self.expr()?;
                if self.peek() == Some(b')') {
                    self.pos += 1;
                    Some(v)
                } else {
                    None
                }
            }
            _ => self.number(),
        }
    }
    fn number(&mut self) -> Option<f64> {
        self.skip_ws();
        let start = self.pos;
        while self.bytes.get(self.pos).is_some_and(|b| b.is_ascii_digit() || *b == b'.') {
            self.pos += 1;
        }
        if self.pos == start {
            return None;
        }
        std::str::from_utf8(&self.bytes[start..self.pos]).ok()?.parse().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty() -> ProviderSet {
        ProviderSet { apps: vec![], files: vec![] }
    }

    #[test]
    fn calculator_basic() {
        assert_eq!(evaluate("2+2"), Some("4".into()));
        assert_eq!(evaluate("10 / 4"), Some("2.5".into()));
        assert_eq!(evaluate("2 * (3 + 4)"), Some("14".into()));
        assert_eq!(evaluate("2^10"), Some("1024".into()));
        assert_eq!(evaluate("-5 + 8"), Some("3".into()));
        assert_eq!(evaluate("17 % 5"), Some("2".into()));
    }

    #[test]
    fn calculator_rejects_non_math() {
        assert_eq!(evaluate("notepad"), None);
        assert_eq!(evaluate("42"), None);
        assert_eq!(evaluate("1/0"), None);
        assert_eq!(evaluate("(1+2"), None);
    }

    #[test]
    fn command_prefix() {
        let r = empty().query("> ping localhost", 8);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].kind, ResultKind::Command("ping localhost".into()));
    }

    #[test]
    fn calculator_row_first() {
        let r = empty().query("3*3", 8);
        assert_eq!(r[0].kind, ResultKind::Calculator("9".into()));
    }

    #[test]
    fn files_indexed_from_real_directory() {
        let root = std::env::temp_dir().join("aether_launcher_index_test");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("sub")).unwrap();
        std::fs::write(root.join("sub").join("quarterly-report.txt"), b"x").unwrap();
        let mut files = Vec::new();
        index_dir(&root, 0, &mut files);
        let set = ProviderSet { apps: vec![], files };
        let r = set.query("quarterly", 8);
        assert!(r.iter().any(|x| x.title == "quarterly-report.txt"));
        let _ = std::fs::remove_dir_all(&root);
    }
}
