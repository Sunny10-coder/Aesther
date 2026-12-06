//! Launcher result providers. A single query is fanned out to every provider
//! and the ranked union is returned. Apps rank first, then an exact calculator
//! answer, then file matches, then shell commands.

use crate::{discover_apps, fuzzy_rank, launch, AppEntry};
use std::path::PathBuf;

/// What kind of thing a result row represents, so the shell can act correctly.
#[derive(Debug, Clone, PartialEq)]
pub enum ResultKind {
    /// Launch a discovered application shortcut.
    App(PathBuf),
    /// Open a file or folder via the shell.
    File(PathBuf),
    /// A computed calculator answer; action copies it (handled by shell).
    Calculator(String),
    /// Run a shell command through ShellExecute (explicit, user-typed).
    Command(String),
}

#[derive(Debug, Clone)]
pub struct Result {
    pub title: String,
    pub detail: String,
    pub kind: ResultKind,
}

/// Holds the discovered application list so it is scanned once, not per query.
pub struct ProviderSet {
    apps: Vec<AppEntry>,
}

impl ProviderSet {
    pub fn new() -> Self {
        Self { apps: discover_apps() }
    }

    pub fn app_count(&self) -> usize {
        self.apps.len()
    }

    /// Rank apps for a query (used by the shell for app-only paths and tests).
    pub fn ranked_apps(&self, query: &str) -> Vec<&AppEntry> {
        fuzzy_rank(query, &self.apps)
    }

    /// Produce the combined, ranked result list for a query, capped at `max`.
    pub fn query(&self, query: &str, max: usize) -> Vec<Result> {
        let mut out: Vec<Result> = Vec::new();
        let trimmed = query.trim();

        // 1. Calculator: if the whole query evaluates, surface it at the top.
        if let Some(answer) = evaluate(trimmed) {
            out.push(Result {
                title: answer.clone(),
                detail: format!("{trimmed} = {answer}  \u{2014}  Enter to copy"),
                kind: ResultKind::Calculator(answer),
            });
        }

        // 2. Applications (primary).
        for app in self.ranked_apps(trimmed) {
            out.push(Result {
                title: app.name.clone(),
                detail: app.target.to_string_lossy().into_owned(),
                kind: ResultKind::App(app.target.clone()),
            });
            if out.len() >= max {
                return out;
            }
        }

        // 3. Explicit command: a leading '>' runs the rest as a command.
        if let Some(cmd) = trimmed.strip_prefix('>') {
            let cmd = cmd.trim();
            if !cmd.is_empty() {
                out.push(Result {
                    title: format!("Run: {cmd}"),
                    detail: "Execute as a shell command".into(),
                    kind: ResultKind::Command(cmd.to_string()),
                });
            }
        }

        out.truncate(max);
        out
    }

    /// Execute the action for a result row.
    pub fn activate(&self, r: &Result) -> aether_core::Result<()> {
        match &r.kind {
            ResultKind::App(path) | ResultKind::File(path) => {
                launch(&AppEntry { name: r.title.clone(), target: path.clone() })
            }
            ResultKind::Command(cmd) => run_command(cmd),
            ResultKind::Calculator(_) => Ok(()), // copy handled by shell clipboard
        }
    }
}

impl Default for ProviderSet {
    fn default() -> Self {
        Self::new()
    }
}

/// Run a user-typed command through the shell. Never auto-elevates.
fn run_command(cmd: &str) -> aether_core::Result<()> {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let verb = windows::core::w!("open");
    let file = HSTRING::from(cmd);
    let result = unsafe {
        ShellExecuteW(None, verb, PCWSTR(file.as_ptr()), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL)
    };
    if result.0 as isize > 32 {
        Ok(())
    } else {
        Err(aether_core::AetherError::Windows(result.0 as u32))
    }
}

/// Minimal infix calculator: +, -, *, /, parentheses, decimals. Returns the
/// formatted answer, or None when the query is not a complete expression.
pub fn evaluate(expr: &str) -> Option<String> {
    let expr = expr.trim();
    // Only treat as math if it contains an operator and only valid characters.
    if expr.is_empty()
        || !expr.bytes().any(|b| matches!(b, b'+' | b'-' | b'*' | b'/'))
        || !expr
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'+' | b'-' | b'*' | b'/' | b'.' | b'(' | b')' | b' '))
    {
        return None;
    }
    let mut parser = Parser { bytes: expr.as_bytes(), pos: 0 };
    let value = parser.expr()?;
    parser.skip_ws();
    if parser.pos != parser.bytes.len() {
        return None;
    }
    if value.fract().abs() < 1e-9 {
        Some(format!("{}", value.round() as i64))
    } else {
        Some(format!("{value:.6}").trim_end_matches('0').trim_end_matches('.').to_string())
    }
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos] == b' ' {
            self.pos += 1;
        }
    }
    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.bytes.get(self.pos).copied()
    }
    fn expr(&mut self) -> Option<f64> {
        let mut value = self.term()?;
        loop {
            match self.peek() {
                Some(b'+') => { self.pos += 1; value += self.term()?; }
                Some(b'-') => { self.pos += 1; value -= self.term()?; }
                _ => break,
            }
        }
        Some(value)
    }
    fn term(&mut self) -> Option<f64> {
        let mut value = self.factor()?;
        loop {
            match self.peek() {
                Some(b'*') => { self.pos += 1; value *= self.factor()?; }
                Some(b'/') => {
                    self.pos += 1;
                    let d = self.factor()?;
                    if d == 0.0 { return None; }
                    value /= d;
                }
                _ => break,
            }
        }
        Some(value)
    }
    fn factor(&mut self) -> Option<f64> {
        match self.peek() {
            Some(b'-') => { self.pos += 1; Some(-self.factor()?) }
            Some(b'+') => { self.pos += 1; self.factor() }
            Some(b'(') => {
                self.pos += 1;
                let v = self.expr()?;
                if self.peek() == Some(b')') { self.pos += 1; Some(v) } else { None }
            }
            _ => self.number(),
        }
    }
    fn number(&mut self) -> Option<f64> {
        self.skip_ws();
        let start = self.pos;
        while self.pos < self.bytes.len()
            && (self.bytes[self.pos].is_ascii_digit() || self.bytes[self.pos] == b'.')
        {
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

    #[test]
    fn calculator_basic() {
        assert_eq!(evaluate("2+2"), Some("4".into()));
        assert_eq!(evaluate("10 / 4"), Some("2.5".into()));
        assert_eq!(evaluate("2 * (3 + 4)"), Some("14".into()));
        assert_eq!(evaluate("-5 + 8"), Some("3".into()));
    }

    #[test]
    fn calculator_rejects_non_math() {
        assert_eq!(evaluate("notepad"), None);
        assert_eq!(evaluate(""), None);
        assert_eq!(evaluate("1/0"), None);
    }

    #[test]
    fn command_prefix_produces_command() {
        let set = ProviderSet { apps: vec![] };
        let r = set.query("> ping localhost", 10);
        assert!(r.iter().any(|x| matches!(x.kind, ResultKind::Command(_))));
    }
}
