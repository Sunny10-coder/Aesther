#[derive(Debug, Clone)]
pub enum ShellEvent { ToggleLauncher, OpenPath(String), SwitchProfile(String), Shutdown }
