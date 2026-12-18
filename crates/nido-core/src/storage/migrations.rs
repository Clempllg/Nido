//! Schema migrations, applied in order with `rusqlite_migration`.

use rusqlite_migration::{Migrations, M};

/// All migrations. Never edit a released migration; append a new one.
pub fn migrations() -> Migrations<'static> {
    Migrations::new(vec![
        // v1 (M2): application settings as one JSON document per key.
        M::up(
            "CREATE TABLE settings (
                key        TEXT PRIMARY KEY,
                value      TEXT NOT NULL,
                updated_at INTEGER NOT NULL
            );",
        ),
        // v2 (M3): Hugging Face catalog cache (SPEC §7).
        M::up(
            "CREATE TABLE catalog_cache (
                key        TEXT PRIMARY KEY,
                value      TEXT NOT NULL,
                fetched_at INTEGER NOT NULL
            );",
        ),
        // v3 (M4): downloads queue and installed models (SPEC §7). `downloads.models_dir` is an
        // addition: it pins the folder holding the `.part` files when the setting changes.
        M::up(
            "CREATE TABLE installed_models (
                id           TEXT PRIMARY KEY,
                repo_id      TEXT NOT NULL,
                quant        TEXT NOT NULL,
                display_name TEXT NOT NULL,
                files        TEXT NOT NULL,
                total_bytes  INTEGER NOT NULL,
                metadata     TEXT NOT NULL,
                available    INTEGER NOT NULL DEFAULT 1,
                installed_at INTEGER NOT NULL,
                last_used_at INTEGER
            );
            CREATE TABLE downloads (
                id         TEXT PRIMARY KEY,
                repo_id    TEXT NOT NULL,
                quant      TEXT NOT NULL,
                files      TEXT NOT NULL,
                state      TEXT NOT NULL,
                models_dir TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );",
        ),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrations_are_valid() {
        migrations().validate().unwrap();
    }
}
