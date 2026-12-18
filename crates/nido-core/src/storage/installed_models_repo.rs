//! Repository for the `installed_models` table.

use rusqlite::{params, OptionalExtension, Row};

use super::{Database, StorageError};
use crate::estimate::Quant;
use crate::models::{InstalledRecord, ModelSource};

const COLUMNS: &str = "id, repo_id, quant, display_name, files, total_bytes, metadata, available, \
                       installed_at, last_used_at, source";

fn from_row(r: &Row<'_>) -> Result<InstalledRecord, rusqlite::Error> {
    let json_err = |i: usize, e: serde_json::Error| {
        rusqlite::Error::FromSqlConversionFailure(i, rusqlite::types::Type::Text, Box::new(e))
    };
    let files: String = r.get(4)?;
    let metadata: String = r.get(6)?;
    Ok(InstalledRecord {
        id: r.get(0)?,
        repo_id: r.get(1)?,
        quant: Quant::new(&r.get::<_, String>(2)?),
        display_name: r.get(3)?,
        files: serde_json::from_str(&files).map_err(|e| json_err(4, e))?,
        total_bytes: u64::try_from(r.get::<_, i64>(5)?).unwrap_or(0),
        metadata: serde_json::from_str(&metadata).map_err(|e| json_err(6, e))?,
        available: r.get::<_, i64>(7)? != 0,
        installed_at: r.get(8)?,
        last_used_at: r.get(9)?,
        source: ModelSource::parse(&r.get::<_, String>(10)?),
    })
}

/// Inserts a model, replacing a previous install of the same `<repo_id>:<quant>`.
pub fn upsert(db: &Database, m: &InstalledRecord) -> Result<(), StorageError> {
    db.lock()?.execute(
        "INSERT INTO installed_models
           (id, repo_id, quant, display_name, files, total_bytes, metadata, available,
            installed_at, last_used_at, source)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
         ON CONFLICT(id) DO UPDATE SET
           display_name = excluded.display_name, files = excluded.files,
           total_bytes = excluded.total_bytes, metadata = excluded.metadata,
           available = excluded.available, installed_at = excluded.installed_at,
           source = excluded.source",
        params![
            m.id,
            m.repo_id,
            m.quant.as_str(),
            m.display_name,
            serde_json::to_string(&m.files)?,
            i64::try_from(m.total_bytes).unwrap_or(i64::MAX),
            serde_json::to_string(&m.metadata)?,
            i64::from(m.available),
            m.installed_at,
            m.last_used_at,
            m.source.as_str(),
        ],
    )?;
    Ok(())
}

/// Lists models, most recently installed first.
pub fn list(db: &Database) -> Result<Vec<InstalledRecord>, StorageError> {
    let conn = db.lock()?;
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM installed_models ORDER BY installed_at DESC, id"
    ))?;
    let rows = stmt
        .query_map([], from_row)?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// Reads one model.
pub fn get(db: &Database, id: &str) -> Result<Option<InstalledRecord>, StorageError> {
    Ok(db
        .lock()?
        .query_row(
            &format!("SELECT {COLUMNS} FROM installed_models WHERE id = ?1"),
            [id],
            from_row,
        )
        .optional()?)
}

/// Deletes one model; returns whether a row existed.
pub fn delete(db: &Database, id: &str) -> Result<bool, StorageError> {
    Ok(db
        .lock()?
        .execute("DELETE FROM installed_models WHERE id = ?1", [id])?
        > 0)
}

/// Flags a model as available or missing on disk.
pub fn set_available(db: &Database, id: &str, available: bool) -> Result<(), StorageError> {
    db.lock()?.execute(
        "UPDATE installed_models SET available = ?2 WHERE id = ?1",
        params![id, i64::from(available)],
    )?;
    Ok(())
}

/// Records that a model was used.
pub fn touch_last_used(db: &Database, id: &str, now_ms: i64) -> Result<(), StorageError> {
    db.lock()?.execute(
        "UPDATE installed_models SET last_used_at = ?2 WHERE id = ?1",
        params![id, now_ms],
    )?;
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::gguf::GgufMetadata;
    use crate::models::InstalledFile;

    pub(crate) fn metadata() -> GgufMetadata {
        GgufMetadata {
            architecture: "llama".into(),
            name: Some("t".into()),
            size_label: Some("1B".into()),
            file_type: None,
            context_length: Some(4096),
            block_count: 2,
            embedding_length: 64,
            head_count: 4,
            head_count_kv: 2,
            key_length: None,
            value_length: None,
            sliding_window: None,
            has_chat_template: false,
        }
    }

    pub(crate) fn record(id: &str, installed_at: i64) -> InstalledRecord {
        InstalledRecord {
            id: id.into(),
            repo_id: "a/b".into(),
            quant: Quant::new("Q4_K_M"),
            display_name: "B".into(),
            files: vec![InstalledFile {
                path: "/m/a/b/x.gguf".into(),
                size: 5,
                sha256: None,
            }],
            total_bytes: 5,
            metadata: metadata(),
            available: true,
            installed_at,
            last_used_at: None,
            source: ModelSource::Nido,
        }
    }

    #[test]
    fn crud() {
        let db = Database::open_in_memory().unwrap();
        upsert(&db, &record("a/b:Q4_K_M", 1)).unwrap();
        upsert(&db, &record("a/c:Q4_K_M", 2)).unwrap();
        let all = list(&db).unwrap();
        assert_eq!(all[0].id, "a/c:Q4_K_M", "most recent first");
        assert_eq!(get(&db, "a/b:Q4_K_M").unwrap().unwrap(), all[1]);
        set_available(&db, "a/b:Q4_K_M", false).unwrap();
        assert!(!get(&db, "a/b:Q4_K_M").unwrap().unwrap().available);
        touch_last_used(&db, "a/b:Q4_K_M", 99).unwrap();
        assert_eq!(
            get(&db, "a/b:Q4_K_M").unwrap().unwrap().last_used_at,
            Some(99)
        );
        // Re-installing keeps `last_used_at`.
        upsert(&db, &record("a/b:Q4_K_M", 50)).unwrap();
        let again = get(&db, "a/b:Q4_K_M").unwrap().unwrap();
        assert_eq!(again.last_used_at, Some(99));
        assert!(again.available);
        assert!(delete(&db, "a/b:Q4_K_M").unwrap());
        assert!(!delete(&db, "a/b:Q4_K_M").unwrap());
        assert!(get(&db, "a/b:Q4_K_M").unwrap().is_none());
    }
}
