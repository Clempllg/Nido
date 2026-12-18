//! Repository for the `model_defaults` table.

use rusqlite::{params, OptionalExtension};

use super::{Database, StorageError};
use crate::options::ModelDefaults;

/// Reads the stored defaults of a model.
pub fn get(db: &Database, model_id: &str) -> Result<Option<ModelDefaults>, StorageError> {
    let json: Option<String> = db
        .lock()?
        .query_row(
            "SELECT options FROM model_defaults WHERE model_id = ?1",
            [model_id],
            |r| r.get(0),
        )
        .optional()?;
    Ok(json.map(|s| serde_json::from_str(&s)).transpose()?)
}

/// Stores the defaults of an installed model.
pub fn set(db: &Database, model_id: &str, defaults: &ModelDefaults) -> Result<(), StorageError> {
    db.lock()?.execute(
        "INSERT INTO model_defaults (model_id, options) VALUES (?1, ?2)
         ON CONFLICT(model_id) DO UPDATE SET options = excluded.options",
        params![model_id, serde_json::to_string(defaults)?],
    )?;
    Ok(())
}
