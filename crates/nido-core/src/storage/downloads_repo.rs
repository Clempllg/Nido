//! Repository for the `downloads` table: the persisted download queue.

use rusqlite::{params, Row};

use super::{Database, StorageError};
use crate::download::{DownloadJob, DownloadState, JobId};
use crate::estimate::Quant;

/// A persisted job and the models folder it downloads into.
#[derive(Debug, Clone, PartialEq)]
pub struct StoredDownload {
    /// The job.
    pub job: DownloadJob,
    /// Models folder at the time the job was created.
    pub models_dir: String,
}

fn from_row(r: &Row<'_>) -> Result<StoredDownload, rusqlite::Error> {
    let json_err = |i: usize, e: serde_json::Error| {
        rusqlite::Error::FromSqlConversionFailure(i, rusqlite::types::Type::Text, Box::new(e))
    };
    let files: String = r.get(3)?;
    let state: String = r.get(4)?;
    Ok(StoredDownload {
        job: DownloadJob {
            id: JobId(r.get(0)?),
            repo_id: r.get(1)?,
            quant: Quant::new(&r.get::<_, String>(2)?),
            files: serde_json::from_str(&files).map_err(|e| json_err(3, e))?,
            state: serde_json::from_str::<DownloadState>(&state).map_err(|e| json_err(4, e))?,
            created_at: r.get(6)?,
        },
        models_dir: r.get(5)?,
    })
}

/// Inserts or updates a job.
pub fn upsert(
    db: &Database,
    job: &DownloadJob,
    models_dir: &str,
    now_ms: i64,
) -> Result<(), StorageError> {
    db.lock()?.execute(
        "INSERT INTO downloads (id, repo_id, quant, files, state, models_dir, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
         ON CONFLICT(id) DO UPDATE SET state = excluded.state, updated_at = excluded.updated_at",
        params![
            job.id.0,
            job.repo_id,
            job.quant.as_str(),
            serde_json::to_string(&job.files)?,
            serde_json::to_string(&job.state)?,
            models_dir,
            job.created_at,
            now_ms,
        ],
    )?;
    Ok(())
}

/// Lists all jobs, oldest first.
pub fn list(db: &Database) -> Result<Vec<StoredDownload>, StorageError> {
    let conn = db.lock()?;
    let mut stmt = conn.prepare(
        "SELECT id, repo_id, quant, files, state, models_dir, created_at FROM downloads
         ORDER BY created_at, id",
    )?;
    let rows = stmt
        .query_map([], from_row)?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// Deletes a job.
pub fn delete(db: &Database, id: &JobId) -> Result<(), StorageError> {
    db.lock()?
        .execute("DELETE FROM downloads WHERE id = ?1", [&id.0])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::GgufFile;

    fn job(id: &str, created: i64) -> DownloadJob {
        DownloadJob {
            id: JobId(id.into()),
            repo_id: "a/b".into(),
            quant: Quant::new("Q4_K_M"),
            files: vec![GgufFile {
                path: "m-Q4_K_M.gguf".into(),
                size: 10,
                sha256: Some("ab".into()),
                split: None,
            }],
            state: DownloadState::Queued,
            created_at: created,
        }
    }

    #[test]
    fn upsert_list_delete() {
        let db = Database::open_in_memory().unwrap();
        upsert(&db, &job("2", 20), "/m", 1).unwrap();
        upsert(&db, &job("1", 10), "/m", 1).unwrap();
        let mut j = job("1", 10);
        j.state = DownloadState::Paused {
            downloaded: 4,
            total: 10,
        };
        upsert(&db, &j, "/other", 2).unwrap();
        let all = list(&db).unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].job, j);
        assert_eq!(all[0].models_dir, "/m", "models_dir is pinned at creation");
        delete(&db, &JobId("1".into())).unwrap();
        assert_eq!(list(&db).unwrap().len(), 1);
    }
}
