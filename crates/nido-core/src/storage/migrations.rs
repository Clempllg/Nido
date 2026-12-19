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
        // v4 (M5): chats, messages and per-model defaults (SPEC §7).
        M::up(
            "CREATE TABLE chats (
                id               TEXT PRIMARY KEY,
                title            TEXT NOT NULL,
                model_id         TEXT,
                options_override TEXT,
                created_at       INTEGER NOT NULL,
                updated_at       INTEGER NOT NULL
            );
            CREATE INDEX idx_chats_updated ON chats(updated_at DESC);
            CREATE TABLE messages (
                id                TEXT PRIMARY KEY,
                chat_id           TEXT NOT NULL REFERENCES chats(id) ON DELETE CASCADE,
                role              TEXT NOT NULL CHECK (role IN ('system','user','assistant','event')),
                content           TEXT NOT NULL,
                reasoning         TEXT,
                model_id          TEXT,
                options_snapshot  TEXT,
                tokens_per_second REAL,
                token_count       INTEGER,
                status            TEXT NOT NULL DEFAULT 'complete'
                                  CHECK (status IN ('complete','stopped','error')),
                created_at        INTEGER NOT NULL
            );
            CREATE INDEX idx_messages_chat ON messages(chat_id, created_at);
            CREATE TABLE model_defaults (
                model_id TEXT PRIMARY KEY REFERENCES installed_models(id) ON DELETE CASCADE,
                options  TEXT NOT NULL
            );",
        ),
        // v5 (M6): how long the model reasoned before answering ("Thought for 12s").
        M::up("ALTER TABLE messages ADD COLUMN reasoning_ms INTEGER;"),
        // v6: where an installed model came from. Anything but `nido` was imported in place from
        // another store and its files belong to someone else.
        M::up("ALTER TABLE installed_models ADD COLUMN source TEXT NOT NULL DEFAULT 'nido';"),
        // v7: external model providers (Ollama, OpenAI-compatible servers). API keys are never
        // stored here: only `has_api_key`; the key lives in the macOS Keychain.
        M::up(
            "CREATE TABLE providers (
                id              TEXT PRIMARY KEY,
                kind            TEXT NOT NULL,
                name            TEXT NOT NULL,
                base_url        TEXT NOT NULL,
                enabled         INTEGER NOT NULL DEFAULT 1,
                has_api_key     INTEGER NOT NULL DEFAULT 0,
                last_status     TEXT,
                last_error      TEXT,
                last_checked_at INTEGER,
                created_at      INTEGER NOT NULL
            );
            ALTER TABLE chats ADD COLUMN provider_id TEXT;",
        ),
        // v8: server-reported token counts for completed generations.
        M::up("ALTER TABLE messages ADD COLUMN prompt_token_count INTEGER;
               ALTER TABLE messages ADD COLUMN generated_token_count INTEGER;"),
        // Local image attachments share the lifetime of their message.
        M::up("ALTER TABLE messages ADD COLUMN images TEXT;"),
        M::up("ALTER TABLE messages ADD COLUMN documents TEXT;"),
        // A local folder attached to a chat as extra context (absolute path).
        M::up("ALTER TABLE chats ADD COLUMN context_folder TEXT;"),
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
