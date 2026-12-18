//! Repository for the `messages` table.

use rusqlite::{params, Row};

use super::{Database, StorageError};
use crate::chats::{Message, MessageRole, MessageStatus};

fn conv_err(i: usize, msg: &str) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(
        i,
        rusqlite::types::Type::Text,
        Box::<dyn std::error::Error + Send + Sync>::from(msg.to_string()),
    )
}

fn from_row(r: &Row<'_>) -> Result<Message, rusqlite::Error> {
    let role: String = r.get(2)?;
    let status: String = r.get(10)?;
    let snapshot: Option<String> = r.get(6)?;
    Ok(Message {
        id: r.get(0)?,
        chat_id: r.get(1)?,
        role: MessageRole::parse(&role).ok_or_else(|| conv_err(2, "unknown role"))?,
        content: r.get(3)?,
        reasoning: r.get(4)?,
        model_id: r.get(5)?,
        options_snapshot: snapshot
            .map(|s| {
                serde_json::from_str(&s).map_err(|e| {
                    rusqlite::Error::FromSqlConversionFailure(
                        6,
                        rusqlite::types::Type::Text,
                        Box::new(e),
                    )
                })
            })
            .transpose()?,
        tokens_per_second: r.get::<_, Option<f64>>(7)?.map(|v| v as f32),
        token_count: r
            .get::<_, Option<i64>>(8)?
            .and_then(|v| u32::try_from(v).ok()),
        status: MessageStatus::parse(&status).ok_or_else(|| conv_err(10, "unknown status"))?,
        created_at: r.get(9)?,
    })
}

const COLUMNS: &str = "id, chat_id, role, content, reasoning, model_id, options_snapshot, \
                       tokens_per_second, token_count, created_at, status";

/// Inserts a message.
pub fn insert(db: &Database, m: &Message) -> Result<(), StorageError> {
    let snapshot = m
        .options_snapshot
        .as_ref()
        .map(serde_json::to_string)
        .transpose()?;
    db.lock()?.execute(
        &format!(
            "INSERT INTO messages ({COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)"
        ),
        params![
            m.id,
            m.chat_id,
            m.role.as_str(),
            m.content,
            m.reasoning,
            m.model_id,
            snapshot,
            m.tokens_per_second.map(f64::from),
            m.token_count.map(i64::from),
            m.created_at,
            m.status.as_str(),
        ],
    )?;
    Ok(())
}

/// Lists a chat's messages in chronological order.
pub fn list(db: &Database, chat_id: &str) -> Result<Vec<Message>, StorageError> {
    let conn = db.lock()?;
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM messages WHERE chat_id = ?1 ORDER BY created_at, rowid"
    ))?;
    let rows = stmt
        .query_map([chat_id], from_row)?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// Number of messages of a role in a chat.
pub fn count_role(db: &Database, chat_id: &str, role: MessageRole) -> Result<u32, StorageError> {
    let n: i64 = db.lock()?.query_row(
        "SELECT COUNT(*) FROM messages WHERE chat_id = ?1 AND role = ?2",
        params![chat_id, role.as_str()],
        |r| r.get(0),
    )?;
    Ok(u32::try_from(n).unwrap_or(0))
}
