//! Repository for the `settings` table.

use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, OptionalExtension};
use serde_json::Value;

use super::{Database, StorageError};
use crate::settings::Settings;

const KEY: &str = "app";

/// Loads the settings, validating them against `defaults` (SPEC §8).
/// Unreadable JSON is treated as missing.
pub fn load(db: &Database, defaults: &Settings) -> Result<Settings, StorageError> {
    let raw: Option<String> = db
        .lock()?
        .query_row("SELECT value FROM settings WHERE key = ?1", [KEY], |r| {
            r.get(0)
        })
        .optional()?;
    let value = raw.and_then(|s| serde_json::from_str::<Value>(&s).ok());
    Ok(match value {
        Some(v) => Settings::from_stored(&v, defaults),
        None => defaults.clone(),
    })
}

/// Persists the settings.
pub fn save(db: &Database, settings: &Settings) -> Result<(), StorageError> {
    let json = serde_json::to_string(settings)?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    db.lock()?.execute(
        "INSERT INTO settings (key, value, updated_at) VALUES (?1, ?2, ?3)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
        params![KEY, json, now],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use serde_json::json;

    use super::*;
    use crate::settings::{AccentColor, Theme};

    fn defaults() -> Settings {
        Settings::defaults_for(Path::new("/data"))
    }

    #[test]
    fn empty_database_yields_defaults() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(db.schema_version().unwrap(), 11);
        assert_eq!(load(&db, &defaults()).unwrap(), defaults());
    }

    #[test]
    fn save_then_load_roundtrips() {
        let db = Database::open_in_memory().unwrap();
        let mut s = defaults();
        s.appearance.theme = Theme::Dark;
        s.appearance.accent_color = AccentColor::Pink;
        save(&db, &s).unwrap();
        save(&db, &s).unwrap(); // upsert
        assert_eq!(load(&db, &defaults()).unwrap(), s);
    }

    #[test]
    fn corrupt_json_falls_back_to_defaults() {
        let db = Database::open_in_memory().unwrap();
        db.lock()
            .unwrap()
            .execute(
                "INSERT INTO settings (key, value, updated_at) VALUES ('app', '{nope', 0)",
                [],
            )
            .unwrap();
        assert_eq!(load(&db, &defaults()).unwrap(), defaults());
    }

    #[test]
    fn persists_across_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("nido.db");
        {
            let db = Database::open(&path).unwrap();
            let s = defaults()
                .apply_patch(&json!({"accessibility": {"textSize": "xl"}}), &defaults())
                .unwrap();
            save(&db, &s).unwrap();
        }
        let db = Database::open(&path).unwrap();
        assert_eq!(db.schema_version().unwrap(), 11);
        let s = load(&db, &defaults()).unwrap();
        assert_eq!(s.accessibility.text_size, crate::settings::TextSize::Xl);
    }

    #[tokio::test]
    async fn service_update_persists_and_validates() {
        let db = std::sync::Arc::new(Database::open_in_memory().unwrap());
        let svc = crate::settings::SettingsService::new(db, Path::new("/data"));
        let s = svc
            .update(json!({"appearance": {"theme": "light"}}))
            .await
            .unwrap();
        assert_eq!(s.appearance.theme, Theme::Light);
        assert_eq!(svc.get().await.unwrap().appearance.theme, Theme::Light);
        let err = svc
            .update(json!({"appearance": {"theme": "x"}}))
            .await
            .unwrap_err();
        assert_eq!(err.code, crate::error::ErrorCode::InvalidInput);
        assert_eq!(svc.get().await.unwrap().appearance.theme, Theme::Light);
    }
}
