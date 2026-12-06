use std::path::PathBuf;pub fn install_directory()->PathBuf{PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_else(|_|".".into())).join("AETHER")}
