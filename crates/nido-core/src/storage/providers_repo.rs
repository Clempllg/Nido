//! Repository for the `providers` table (external model providers).

use rusqlite::{params, OptionalExtension, Row};

use super::{Database, StorageError};
use crate::provider::{ConnectionStatus, ProviderKind, ProviderRecord};

const COLUMNS: &str =
    "id, kind, name, base_url, enabled, has_api_key, last_status, last_error, last_checked_at, \
     created_at";

fn from_row(r: &Row<'_>) -> Result<ProviderRecord, rusqlite::Error> {
    Ok(ProviderRecord {
        id: r.get(0)?,
        kind: ProviderKind::parse(&r.get::<_, String>(1)?),
        name: r.get(2)?,
        base_url: r.get(3)?,
        enabled: r.get::<_, i64>(4)? != 0,
        has_api_key: r.get::<_, i64>(5)? != 0,
        last_status: r
            .get::<_, Option<String>>(6)?
            .map_or(ConnectionStatus::Unknown, |s| ConnectionStatus::parse(&s)),
        last_error: r.get(7)?,
        last_checked_at: r.get(8)?,
        created_at: r.get(9)?,
    })
}

/// Inserts a provider.
pub fn insert(db: &Database, p: &ProviderRecord) -> Result<(), StorageError> {
    db.lock()?.execute(
        "INSERT INTO providers
           (id, kind, name, base_url, enabled, has_api_key, last_status, last_error,
            last_checked_at, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            p.id,
            p.kind.as_str(),
            p.name,
            p.base_url,
            i64::from(p.enabled),
            i64::from(p.has_api_key),
            p.last_status.as_str(),
            p.last_error,
            p.last_checked_at,
            p.created_at,
        ],
    )?;
    Ok(())
}

/// Replaces the mutable fields of a provider; returns whether it existed.
pub fn update(db: &Database, p: &ProviderRecord) -> Result<bool, StorageError> {
    Ok(db.lock()?.execute(
        "UPDATE providers SET name = ?2, base_url = ?3, enabled = ?4, has_api_key = ?5,
                last_status = ?6, last_error = ?7, last_checked_at = ?8
         WHERE id = ?1",
        params![
            p.id,
            p.name,
            p.base_url,
            i64::from(p.enabled),
            i64::from(p.has_api_key),
            p.last_status.as_str(),
            p.last_error,
            p.last_checked_at,
        ],
    )? > 0)
}

/// Records the outcome of a connection check.
pub fn set_status(
    db: &Database,
    id: &str,
    status: ConnectionStatus,
    error: Option<&str>,
    now_ms: i64,
) -> Result<(), StorageError> {
    db.lock()?.execute(
        "UPDATE providers SET last_status = ?2, last_error = ?3, last_checked_at = ?4
         WHERE id = ?1",
        params![id, status.as_str(), error, now_ms],
    )?;
    Ok(())
}

/// Lists providers in creation order.
pub fn list(db: &Database) -> Result<Vec<ProviderRecord>, StorageError> {
    let conn = db.lock()?;
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM providers ORDER BY created_at, id"
    ))?;
    let rows = stmt
        .query_map([], from_row)?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// Reads one provider.
pub fn get(db: &Database, id: &str) -> Result<Option<ProviderRecord>, StorageError> {
    Ok(db
        .lock()?
        .query_row(
            &format!("SELECT {COLUMNS} FROM providers WHERE id = ?1"),
            [id],
            from_row,
        )
        .optional()?)
}

/// Deletes a provider; returns whether it existed.
pub fn delete(db: &Database, id: &str) -> Result<bool, StorageError> {
    Ok(db
        .lock()?
        .execute("DELETE FROM providers WHERE id = ?1", [id])?
        > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(id: &str, at: i64) -> ProviderRecord {
        ProviderRecord {
            id: id.into(),
            kind: ProviderKind::Ollama,
            name: "Ollama".into(),
            base_url: "http://127.0.0.1:11434".into(),
            enabled: true,
            has_api_key: false,
            last_status: ConnectionStatus::Unknown,
            last_error: None,
            last_checked_at: None,
            created_at: at,
        }
    }

    #[test]
    fn crud_and_status() {
        let db = Database::open_in_memory().unwrap();
        insert(&db, &record("b", 2)).unwrap();
        insert(&db, &record("a", 1)).unwrap();
        assert_eq!(list(&db).unwrap()[0].id, "a", "creation order");
        let mut p = get(&db, "a").unwrap().unwrap();
        p.enabled = false;
        p.has_api_key = true;
        p.base_url = "http://10.0.0.5:1234".into();
        assert!(update(&db, &p).unwrap());
        set_status(&db, "a", ConnectionStatus::Unreachable, Some("refused"), 9).unwrap();
        let again = get(&db, "a").unwrap().unwrap();
        assert!(!again.enabled && again.has_api_key);
        assert_eq!(again.last_status, ConnectionStatus::Unreachable);
        assert_eq!(again.last_error.as_deref(), Some("refused"));
        assert_eq!(again.last_checked_at, Some(9));
        assert!(delete(&db, "a").unwrap());
        assert!(!delete(&db, "a").unwrap());
        assert!(get(&db, "a").unwrap().is_none());
    }

    #[test]
    fn the_table_has_no_column_for_secrets() {
        let db = Database::open_in_memory().unwrap();
        let conn = db.lock().unwrap();
        let mut stmt = conn.prepare("PRAGMA table_info(providers)").unwrap();
        let columns: Vec<String> = stmt
            .query_map([], |r| r.get::<_, String>(1))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert!(!columns
            .iter()
            .any(|c| c.contains("key") && c != "has_api_key"));
        assert!(!columns
            .iter()
            .any(|c| c.contains("token") || c.contains("secret")));
    }
}
