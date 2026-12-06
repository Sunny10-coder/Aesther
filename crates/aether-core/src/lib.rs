pub mod capability;
pub mod config;
pub mod error;
pub mod event;
pub mod storage;
pub mod tokens;

pub use capability::{Capability, CapabilityReport, Feature};
pub use error::{AetherError, Result};
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const PRODUCT: &str = "AETHER";
pub const WINDOW_CLASS: &str = "AetherNativeGlassWindow";
