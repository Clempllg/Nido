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
