use crate::{tokens::GlassParams, AetherError, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

fn default_true() -> bool { true }
fn default_fallback_hotkey() -> String { "Win+Alt+A".into() }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    #[serde(default = "default_true")]
    pub hotkey_alt_space: bool,
    #[serde(default)]
    pub telemetry: bool,
    #[serde(default)]
    pub glass: GlassParams,
    #[serde(default = "default_true")]
    pub show_welcome: bool,
    #[serde(default = "default_fallback_hotkey")]
    pub fallback_hotkey: String,
    #[serde(default)]
    pub active_hotkey: String,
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
        }
    }
}

impl Config {
    pub fn directory() -> PathBuf {
        PathBuf::from(std::env::var("APPDATA").unwrap_or_else(|_| ".".into())).join(crate::PRODUCT)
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
    pub fn log_directory() -> PathBuf { Self::directory().join("logs") }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_config_gets_safe_defaults() {
        let c: Config = toml::from_str("hotkey_alt_space=true\ntelemetry=false\n").unwrap();
        assert!(c.show_welcome);
        assert_eq!(c.fallback_hotkey, "Win+Alt+A");
    }
}
