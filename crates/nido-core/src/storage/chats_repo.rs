//! Repository for the `chats` table.

use rusqlite::{params, OptionalExtension, Row};

use super::{Database, StorageError};
use crate::chats::{Chat, ChatSummary};

fn json_err(i: usize, e: serde_json::Error) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(i, rusqlite::types::Type::Text, Box::new(e))
}

fn from_row(r: &Row<'_>) -> Result<Chat, rusqlite::Error> {
    let over: Option<String> = r.get(3)?;
    Ok(Chat {
        id: r.get(0)?,
        title: r.get(1)?,
        model_id: r.get(2)?,
        options_override: over
            .map(|s| serde_json::from_str(&s).map_err(|e| json_err(3, e)))
            .transpose()?,
        created_at: r.get(4)?,
        updated_at: r.get(5)?,
        provider_id: r.get(6)?,
        context_folder: r.get(7)?,
    })
}

const COLUMNS: &str =
    "id, title, model_id, options_override, created_at, updated_at, provider_id, context_folder";

/// Inserts a chat.
pub fn insert(db: &Database, chat: &Chat) -> Result<(), StorageError> {
    let over = chat
        .options_override
        .as_ref()
        .map(serde_json::to_string)
        .transpose()?;
    db.lock()?.execute(
        "INSERT INTO chats
           (id, title, model_id, options_override, created_at, updated_at, provider_id,
            context_folder)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            chat.id,
            chat.title,
            chat.model_id,
            over,
            chat.created_at,
            chat.updated_at,
            chat.provider_id,
            chat.context_folder
        ],
    )?;
    Ok(())
}

/// Lists chats, most recently updated first.
pub fn list(db: &Database) -> Result<Vec<ChatSummary>, StorageError> {
    let conn = db.lock()?;
    let mut stmt = conn.prepare(
        "SELECT id, title, model_id, created_at, updated_at FROM chats
         WHERE EXISTS (SELECT 1 FROM messages m WHERE m.chat_id = chats.id)
         ORDER BY updated_at DESC, id DESC",
    )?;
    let rows = stmt
        .query_map([], |r| {
            Ok(ChatSummary {
                id: r.get(0)?,
                title: r.get(1)?,
                model_id: r.get(2)?,
                created_at: r.get(3)?,
                updated_at: r.get(4)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// Deletes chats that never received a message; returns how many were removed.
pub fn prune_empty(db: &Database) -> Result<usize, StorageError> {
    Ok(db.lock()?.execute(
        "DELETE FROM chats WHERE NOT EXISTS (SELECT 1 FROM messages m WHERE m.chat_id = chats.id)",
        [],
    )?)
}

/// Reads one chat.
pub fn get(db: &Database, id: &str) -> Result<Option<Chat>, StorageError> {
    Ok(db
        .lock()?
        .query_row(
            &format!("SELECT {COLUMNS} FROM chats WHERE id = ?1"),
            [id],
            from_row,
        )
        .optional()?)
}

/// Renames a chat (does not bump `updated_at`); returns whether it existed.
pub fn set_title(db: &Database, id: &str, title: &str) -> Result<bool, StorageError> {
    Ok(db.lock()?.execute(
        "UPDATE chats SET title = ?2 WHERE id = ?1",
        params![id, title],
    )? > 0)
}

/// Sets the chat model and provider (`None` = Nido) and bumps `updated_at`.
pub fn set_model(
    db: &Database,
    id: &str,
    model_id: Option<&str>,
    provider_id: Option<&str>,
    now_ms: i64,
) -> Result<bool, StorageError> {
    Ok(db.lock()?.execute(
        "UPDATE chats SET model_id = ?2, provider_id = ?3, updated_at = ?4 WHERE id = ?1",
        params![id, model_id, provider_id, now_ms],
    )? > 0)
}

/// Replaces the chat's generation override (`None` clears it).
pub fn set_options_override(
    db: &Database,
    id: &str,
    over: Option<&crate::options::OptionsPatch>,
) -> Result<bool, StorageError> {
    let json = over.map(serde_json::to_string).transpose()?;
    Ok(db.lock()?.execute(
        "UPDATE chats SET options_override = ?2 WHERE id = ?1",
        params![id, json],
    )? > 0)
}

/// Attaches (or detaches with `None`) a local context folder. Returns `false` if no such chat.
pub fn set_context_folder(
    db: &Database,
    id: &str,
    folder: Option<&str>,
) -> Result<bool, StorageError> {
    let changed = db.lock()?.execute(
        "UPDATE chats SET context_folder = ?2 WHERE id = ?1",
        params![id, folder],
    )?;
    Ok(changed > 0)
}

/// Bumps `updated_at`.
pub fn touch(db: &Database, id: &str, now_ms: i64) -> Result<(), StorageError> {
    db.lock()?.execute(
        "UPDATE chats SET updated_at = ?2 WHERE id = ?1",
        params![id, now_ms],
    )?;
    Ok(())
}

/// Deletes a chat and (by cascade) its messages; returns whether it existed.
pub fn delete(db: &Database, id: &str) -> Result<bool, StorageError> {
    Ok(db
        .lock()?
        .execute("DELETE FROM chats WHERE id = ?1", [id])?
        > 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chats::{Message, MessageRole, MessageStatus};
    use crate::options::{ModelDefaults, OptionsPatch};
    use crate::storage::{installed_models_repo, messages_repo, model_defaults_repo};

    fn chat(id: &str, updated: i64) -> Chat {
        Chat {
            id: id.into(),
            title: "t".into(),
            model_id: None,
            options_override: Some(OptionsPatch {
                temperature: Some(0.5),
                ..Default::default()
            }),
            created_at: 1,
            updated_at: updated,
            provider_id: None,
            context_folder: None,
        }
    }

    fn message(chat_id: &str, id: &str, at: i64) -> Message {
        Message {
            id: id.into(),
            chat_id: chat_id.into(),
            role: MessageRole::User,
            content: "hi".into(),
            images: None,
            documents: None,
            reasoning: None,
            model_id: None,
            options_snapshot: None,
            tokens_per_second: Some(1.5),
            token_count: Some(3),
            prompt_token_count: None,
            generated_token_count: None,
            status: MessageStatus::Complete,
            created_at: at,
            reasoning_ms: None,
        }
    }

    #[test]
    fn search_treats_like_wildcards_literally() {
        let db = Database::open_in_memory().unwrap();
        insert(&db, &chat("a", 1)).unwrap();
        for (id, text) in [
            ("m1", "100% sure"),
            ("m2", "a_b"),
            ("m3", "axb"),
            ("m4", "c:\\d"),
        ] {
            let mut m = message("a", id, 1);
            m.content = text.into();
            messages_repo::insert(&db, &m).unwrap();
        }
        let hits = |q: &str| -> Vec<String> {
            messages_repo::search(&db, q, 50)
                .unwrap()
                .into_iter()
                .filter_map(|r| r.message_id)
                .collect()
        };
        assert_eq!(hits("%"), ["m1"]);
        assert_eq!(hits("a_b"), ["m2"]);
        assert_eq!(hits("\\"), ["m4"]);
        assert_eq!(hits("sure"), ["m1"]);
    }

    #[test]
    fn crud_listing_and_cascade() {
        let db = Database::open_in_memory().unwrap();
        insert(&db, &chat("a", 1)).unwrap();
        insert(&db, &chat("b", 2)).unwrap();
        assert!(list(&db).unwrap().is_empty(), "empty chats are not listed");
        messages_repo::insert(&db, &message("a", "m2", 20)).unwrap();
        messages_repo::insert(&db, &message("a", "m1", 10)).unwrap();
        messages_repo::insert(&db, &message("b", "m3", 30)).unwrap();
        let ids: Vec<_> = list(&db).unwrap().into_iter().map(|c| c.id).collect();
        assert_eq!(ids, ["b", "a"], "most recently updated first");
        let ordered: Vec<_> = messages_repo::list(&db, "a")
            .unwrap()
            .into_iter()
            .map(|m| m.id)
            .collect();
        assert_eq!(ordered, ["m1", "m2"]);
        assert_eq!(
            get(&db, "a")
                .unwrap()
                .unwrap()
                .options_override
                .unwrap()
                .temperature,
            Some(0.5)
        );
        assert!(set_title(&db, "a", "new").unwrap());
        touch(&db, "a", 99).unwrap();
        assert_eq!(list(&db).unwrap()[0].id, "a");
        assert!(delete(&db, "a").unwrap());
        assert!(
            messages_repo::list(&db, "a").unwrap().is_empty(),
            "messages cascade"
        );
        assert_eq!(prune_empty(&db).unwrap(), 0);
        insert(&db, &chat("c", 3)).unwrap();
        assert_eq!(prune_empty(&db).unwrap(), 1);
    }

    #[test]
    fn model_defaults_cascade_with_the_model() {
        let db = Database::open_in_memory().unwrap();
        installed_models_repo::upsert(&db, &installed_models_repo::tests::record("m:Q4", 1))
            .unwrap();
        let defaults = ModelDefaults {
            generation: OptionsPatch {
                system_prompt: Some("x".into()),
                ..Default::default()
            },
            load: None,
        };
        model_defaults_repo::set(&db, "m:Q4", &defaults).unwrap();
        assert_eq!(
            model_defaults_repo::get(&db, "m:Q4").unwrap().unwrap(),
            defaults
        );
        assert!(model_defaults_repo::set(&db, "ghost", &defaults).is_err());
        installed_models_repo::delete(&db, "m:Q4").unwrap();
        assert!(model_defaults_repo::get(&db, "m:Q4").unwrap().is_none());
    }
}
