//! Repository for the `catalog_cache` table: opaque JSON values with a fetch timestamp.

use rusqlite::{params, OptionalExtension};

use super::{Database, StorageError};

/// A cached value and when it was fetched (unix ms).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CacheRow {
    /// JSON payload.
    pub value: String,
    /// Fetch time in unix milliseconds.
    pub fetched_at: i64,
}

/// Reads one entry.
pub fn get(db: &Database, key: &str) -> Result<Option<CacheRow>, StorageError> {
    Ok(db
        .lock()?
        .query_row(
            "SELECT value, fetched_at FROM catalog_cache WHERE key = ?1",
            [key],
            |r| {
                Ok(CacheRow {
                    value: r.get(0)?,
                    fetched_at: r.get(1)?,
                })
            },
        )
        .optional()?)
}

/// Inserts or replaces one entry.
pub fn put(db: &Database, key: &str, value: &str, fetched_at: i64) -> Result<(), StorageError> {
    db.lock()?.execute(
        "INSERT INTO catalog_cache (key, value, fetched_at) VALUES (?1, ?2, ?3)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value, fetched_at = excluded.fetched_at",
        params![key, value, fetched_at],
    )?;
    Ok(())
}

/// Deletes entries whose key starts with `prefix` and that were fetched before `cutoff`.
/// Returns the number of deleted rows.
pub fn delete_older_than(db: &Database, prefix: &str, cutoff: i64) -> Result<usize, StorageError> {
    let pattern = format!("{}%", prefix.replace('%', "\\%").replace('_', "\\_"));
    Ok(db.lock()?.execute(
        "DELETE FROM catalog_cache WHERE key LIKE ?1 ESCAPE '\\' AND fetched_at < ?2",
        params![pattern, cutoff],
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn put_get_overwrite() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(get(&db, "k").unwrap(), None);
        put(&db, "k", "1", 10).unwrap();
        put(&db, "k", "2", 20).unwrap();
        let row = get(&db, "k").unwrap().unwrap();
        assert_eq!(row.value, "2");
        assert_eq!(row.fetched_at, 20);
    }

    #[test]
    fn delete_older_than_respects_prefix() {
        let db = Database::open_in_memory().unwrap();
        put(&db, "search:a", "x", 1).unwrap();
        put(&db, "search:b", "x", 100).unwrap();
        put(&db, "gguf:a", "x", 1).unwrap();
        assert_eq!(delete_older_than(&db, "search:", 50).unwrap(), 1);
        assert!(get(&db, "search:a").unwrap().is_none());
        assert!(get(&db, "search:b").unwrap().is_some());
        assert!(get(&db, "gguf:a").unwrap().is_some());
    }
}
