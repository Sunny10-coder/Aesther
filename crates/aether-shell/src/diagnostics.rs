use aether_core::config::Config;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

pub fn initialize() -> Option<PathBuf> {
    let dir = Config::log_directory();
    if std::fs::create_dir_all(&dir).is_err() { return None; }
    let path = dir.join("aether.log");
    let mut file = OpenOptions::new().create(true).append(true).open(&path).ok()?;
    let _ = writeln!(file, "\n=== AETHER {} startup {:?} ===", aether_core::VERSION, std::time::SystemTime::now());
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .with_ansi(false)
        .with_writer(Mutex::new(file))
        .init();
    Some(path)
}
