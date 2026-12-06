use thiserror::Error;

#[derive(Debug, Error)]
pub enum AetherError {
    #[error("I/O error: {0}")] Io(#[from] std::io::Error),
    #[error("database error: {0}")] Database(#[from] rusqlite::Error),
    #[error("configuration error: {0}")] Config(String),
    #[error("Windows error: 0x{0:08x}")] Windows(u32),
    #[error("operation unavailable: {0}")] Unavailable(String),
}
pub type Result<T> = std::result::Result<T, AetherError>;
