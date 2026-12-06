use crate::{config::Config, Result};
use rusqlite::Connection;
pub struct Store { pub connection: Connection }
impl Store { pub fn open() -> Result<Self> { std::fs::create_dir_all(Config::directory())?; let connection = Connection::open(Config::directory().join("aether.db"))?; connection.execute_batch("PRAGMA journal_mode=WAL; CREATE TABLE IF NOT EXISTS app_index(path TEXT PRIMARY KEY,name TEXT NOT NULL,launches INTEGER NOT NULL DEFAULT 0,last_used INTEGER); CREATE TABLE IF NOT EXISTS search_history(query TEXT NOT NULL,used_at INTEGER NOT NULL);")?; Ok(Self { connection }) } }
