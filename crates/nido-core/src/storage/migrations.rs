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
