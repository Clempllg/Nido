//! SQLite storage (SPEC §4.8). All SQL in the code base lives in this module.

pub mod catalog_cache_repo;
pub mod chats_repo;
pub mod downloads_repo;
pub mod installed_models_repo;
pub mod messages_repo;
mod migrations;
pub mod model_defaults_repo;
pub mod providers_repo;
pub mod settings_repo;

use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use rusqlite::Connection;

/// Errors raised by the storage layer.
#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    /// SQLite failure.
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    /// Migration failure.
    #[error("migration error: {0}")]
    Migration(#[from] rusqlite_migration::Error),
    /// JSON (de)serialization failure.
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    /// File system failure.
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    /// A value was rejected by validation.
    #[error("{0}")]
    Invalid(String),
    /// The connection lock was poisoned by a panic.
    #[error("database lock poisoned")]
    Poisoned,
}

/// A SQLite database with WAL mode, foreign keys and migrations applied.
pub struct Database {
    conn: Mutex<Connection>,
}

impl Database {
    /// Opens (creating if needed) the database at `path` and runs migrations.
    pub fn open(path: &Path) -> Result<Self, StorageError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        Self::init(conn, true)
    }

    /// Opens an in-memory database (tests).
    pub fn open_in_memory() -> Result<Self, StorageError> {
        Self::init(Connection::open_in_memory()?, false)
    }

    fn init(mut conn: Connection, wal: bool) -> Result<Self, StorageError> {
        if wal {
            conn.pragma_update(None, "journal_mode", "WAL")?;
        }
        conn.pragma_update(None, "foreign_keys", "ON")?;
        migrations::migrations().to_latest(&mut conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    /// Locks the connection.
    pub(crate) fn lock(&self) -> Result<MutexGuard<'_, Connection>, StorageError> {
        self.conn.lock().map_err(|_| StorageError::Poisoned)
    }

    /// Current schema version (`PRAGMA user_version`).
    pub fn schema_version(&self) -> Result<i64, StorageError> {
        Ok(self
            .lock()?
            .pragma_query_value(None, "user_version", |r| r.get(0))?)
    }
}
