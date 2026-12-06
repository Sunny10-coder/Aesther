use crate::{tokens::GlassParams, AetherError, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

fn default_true() -> bool {
    true
}
fn default_fallback_hotkey() -> String {
    "Ctrl+Alt+Space".into()
}
fn default_preset() -> String {
    "Liquid Glass".into()
}

/// Persistent user configuration in %APPDATA%\AETHER\config.toml. Every field
/// has a serde default so older config files keep loading after upgrades.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    #[serde(default = "default_true")]
    pub hotkey_alt_space: bool,
    #[serde(default)]
    pub telemetry: bool,
    #[serde(default)]
    pub glass: GlassParams,
    /// Show the welcome dialog on next interactive start.
    #[serde(default = "default_true")]
    pub show_welcome: bool,
    /// Shortcut tried when Alt+Space is taken, e.g. "Ctrl+Alt+Space" or "Win+Alt+A".
    #[serde(default = "default_fallback_hotkey")]
    pub fallback_hotkey: String,
    /// Shortcut registered on the last run (informational).
    #[serde(default)]
    pub active_hotkey: String,
    /// Glass material name, one of the 12 presets.
    #[serde(default = "default_preset")]
    pub glass_preset: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            hotkey_alt_space: true,
            telemetry: false,
            glass: GlassParams::default(),
            show_welcome: true,
            fallback_hotkey: default_fallback_hotkey(),
            active_hotkey: String::new(),
            glass_preset: default_preset(),
        }
    }
}

impl Config {
    pub fn directory() -> PathBuf {
        PathBuf::from(std::env::var("APPDATA").unwrap_or_else(|_| ".".into())).join(crate::PRODUCT)
    }

    pub fn log_directory() -> PathBuf {
        Self::directory().join("logs")
    }

    pub fn load() -> Self {
        std::fs::read_to_string(Self::directory().join("config.toml"))
            .ok()
            .and_then(|s| toml::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> Result<()> {
        std::fs::create_dir_all(Self::directory())?;
        let data = toml::to_string_pretty(self).map_err(|e| AetherError::Config(e.to_string()))?;
        std::fs::write(Self::directory().join("config.toml"), data)?;
        Ok(())
    }

    pub fn glass_preset_name(&self) -> &str {
        &self.glass_preset
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_config_gets_safe_defaults() {
        let c: Config = toml::from_str("hotkey_alt_space = true\ntelemetry = false\n").unwrap();
        assert!(c.show_welcome);
        assert_eq!(c.fallback_hotkey, "Ctrl+Alt+Space");
        assert_eq!(c.glass_preset, "Liquid Glass");
    }

    #[test]
    fn config_round_trips() {
        let mut c = Config::default();
        c.show_welcome = false;
        c.glass_preset = "Aurora".into();
        let s = toml::to_string_pretty(&c).unwrap();
        let back: Config = toml::from_str(&s).unwrap();
        assert!(!back.show_welcome);
        assert_eq!(back.glass_preset, "Aurora");
    }
}
