use crate::{tokens::GlassParams, AetherError, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config { pub hotkey_alt_space: bool, pub telemetry: bool, pub glass: GlassParams }
impl Default for Config { fn default() -> Self { Self { hotkey_alt_space: true, telemetry: false, glass: GlassParams::default() } } }
impl Config {
 pub fn directory() -> PathBuf { PathBuf::from(std::env::var("APPDATA").unwrap_or_else(|_| ".".into())).join(crate::PRODUCT) }
 pub fn load() -> Self { std::fs::read_to_string(Self::directory().join("config.toml")).ok().and_then(|s| toml::from_str(&s).ok()).unwrap_or_default() }
 pub fn save(&self) -> Result<()> { std::fs::create_dir_all(Self::directory())?; let data = toml::to_string_pretty(self).map_err(|e| AetherError::Config(e.to_string()))?; std::fs::write(Self::directory().join("config.toml"), data)?; Ok(()) }
}
