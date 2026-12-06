//! Persistent diagnostics: every run appends to %APPDATA%\AETHER\logs\aether.log
//! so a failed start on a user's PC leaves evidence behind.

use aether_core::config::Config;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

/// Maximum log size before it is rotated to aether.old.log.
const MAX_LOG_BYTES: u64 = 2 * 1024 * 1024;

pub fn initialize() -> Option<PathBuf> {
    let dir = Config::log_directory();
    std::fs::create_dir_all(&dir).ok()?;
    let path = dir.join("aether.log");
    if std::fs::metadata(&path).map(|m| m.len() > MAX_LOG_BYTES).unwrap_or(false) {
        let _ = std::fs::rename(&path, dir.join("aether.old.log"));
    }
    let mut file = OpenOptions::new().create(true).append(true).open(&path).ok()?;
    let since_epoch = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let _ = writeln!(
        file,
        "\n=== AETHER {} start (unix {}) args={:?} ===",
        aether_core::VERSION,
        since_epoch,
        std::env::args().skip(1).collect::<Vec<_>>()
    );
    tracing_subscriber::fmt()
        .with_env_filter("info")
        .with_ansi(false)
        .with_writer(Mutex::new(file))
        .init();
    Some(path)
}
