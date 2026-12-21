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

/// Makes the database private to the user: its folder `0700`, the file and its `-wal` / `-shm`
/// companions `0600`. The file is created empty first when missing so that SQLite never
/// creates it with the default umask. No-op outside unix.
#[cfg(unix)]
fn restrict_permissions(path: &Path) -> Result<(), StorageError> {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};

    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700))?;
    }
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(path)?;
    for suffix in ["", "-wal", "-shm"] {
        let mut name = path.as_os_str().to_os_string();
        name.push(suffix);
        let file = std::path::PathBuf::from(name);
        if file.exists() {
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600))?;
        }
    }
    Ok(())
}

/// Platforms without Unix permissions (Windows) use inherited ACLs from the app data directory in the user profile. Nido does not
/// replace those ACLs; a custom NIDO_DATA_DIR inherits its parent permissions, which the user
/// or administrator must configure appropriately.
#[cfg(not(unix))]
fn restrict_permissions(_path: &Path) -> Result<(), StorageError> {
    Ok(())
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
        restrict_permissions(path)?;
        let conn = Connection::open(path)?;
        let db = Self::init(conn, true)?;
        // SQLite creates `-wal` / `-shm` with the permissions of the main file; tighten any
        // that already exist (older installs) as well.
        restrict_permissions(path)?;
        Ok(db)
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

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    fn mode(p: &Path) -> u32 {
        std::fs::metadata(p).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn database_files_are_private_and_old_installs_are_tightened() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("data");
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("nido.db");
        // An existing install created with the default umask.
        {
            let db = Database::open(&path).unwrap();
            drop(db);
        }
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();

        let db = Database::open(&path).unwrap();
        assert_eq!(mode(&dir), 0o700);
        assert_eq!(mode(&path), 0o600);
        db.lock()
            .unwrap()
            .execute_batch("CREATE TABLE t(x); INSERT INTO t VALUES (1);")
            .unwrap();
        for suffix in ["-wal", "-shm"] {
            let p = dir.join(format!("nido.db{suffix}"));
            if p.exists() {
                assert_eq!(mode(&p), 0o600, "{suffix}");
            }
        }
    }

    #[test]
    fn a_new_database_is_created_private() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("fresh").join("nido.db");
        let _db = Database::open(&path).unwrap();
        assert_eq!(mode(path.parent().unwrap()), 0o700);
        assert_eq!(mode(&path), 0o600);
    }
}
