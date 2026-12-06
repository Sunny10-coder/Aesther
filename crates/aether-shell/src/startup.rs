//! Startup-mode parsing and the status messages shown after initialisation.
//! Kept separate from main.rs so the logic is unit-testable without Win32.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StartMode {
    /// Launched by a person: show the launcher window immediately.
    Interactive,
    /// Autostart: stay in the notification area until the shortcut is pressed.
    Background,
    /// CI: initialise everything, render one frame, log, exit with a code.
    SmokeTest,
}

impl StartMode {
    pub fn label(self) -> &'static str {
        match self {
            StartMode::Interactive => "interactive",
            StartMode::Background => "background",
            StartMode::SmokeTest => "smoke-test",
        }
    }
}

pub fn parse_args<I: IntoIterator<Item = String>>(args: I) -> StartMode {
    let args: Vec<String> = args.into_iter().collect();
    if args.iter().any(|a| a == "--smoke-test") {
        StartMode::SmokeTest
    } else if args.iter().any(|a| a == "--background") {
        StartMode::Background
    } else {
        StartMode::Interactive
    }
}

/// Message shown in the launcher footer after startup, or None when the
/// expected Alt+Space shortcut registered normally.
pub fn shortcut_notice(registered: Option<&str>) -> Option<String> {
    match registered {
        None => Some(
            "No launcher shortcut could be registered. Use the tray icon, or set fallback_hotkey in config.toml."
                .to_string(),
        ),
        Some("Alt+Space") => None,
        Some(other) => Some(format!(
            "Alt+Space is in use by another application. Launcher shortcut: {other}"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_arguments_starts_visible() {
        assert_eq!(parse_args(Vec::<String>::new()), StartMode::Interactive);
    }

    #[test]
    fn flags_select_modes() {
        assert_eq!(parse_args(vec!["--background".to_string()]), StartMode::Background);
        assert_eq!(parse_args(vec!["--smoke-test".to_string()]), StartMode::SmokeTest);
    }

    #[test]
    fn smoke_test_wins_over_background() {
        let args = vec!["--background".to_string(), "--smoke-test".to_string()];
        assert_eq!(parse_args(args), StartMode::SmokeTest);
    }

    #[test]
    fn notice_is_silent_only_for_alt_space() {
        assert!(shortcut_notice(Some("Alt+Space")).is_none());
        assert!(shortcut_notice(Some("Ctrl+Alt+Space")).unwrap().contains("Ctrl+Alt+Space"));
        assert!(shortcut_notice(None).unwrap().contains("tray icon"));
    }
}
