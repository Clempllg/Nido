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
        images: r
            .get::<_, Option<String>>(14)?
            .map(|s| serde_json::from_str(&s).map_err(|e| conv_err(14, &e.to_string())))
            .transpose()?,
        documents: r
            .get::<_, Option<String>>(15)?
            .map(|s| serde_json::from_str(&s).map_err(|e| conv_err(15, &e.to_string())))
            .transpose()?,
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
        prompt_token_count: r.get(12)?,
        generated_token_count: r.get(13)?,
        reasoning_ms: r
            .get::<_, Option<i64>>(11)?
            .and_then(|v| u32::try_from(v).ok()),
    })
}

const COLUMNS: &str = "id, chat_id, role, content, reasoning, model_id, options_snapshot, \
                       tokens_per_second, token_count, created_at, status, reasoning_ms, \
                       prompt_token_count, generated_token_count, images, documents";

/// Inserts a message.
pub fn insert(db: &Database, m: &Message) -> Result<(), StorageError> {
    let snapshot = m
        .options_snapshot
        .as_ref()
        .map(serde_json::to_string)
        .transpose()?;
    let images = m.images.as_ref().map(serde_json::to_string).transpose()?;
    let documents = m
        .documents
        .as_ref()
        .map(serde_json::to_string)
        .transpose()?;
    db.lock()?.execute(
        &format!(
            "INSERT INTO messages ({COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)"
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
            m.reasoning_ms.map(i64::from),
            m.prompt_token_count,
            m.generated_token_count,
            images,
            documents,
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

/// Whether the chat history, optionally truncated before a message, contains images.
pub fn has_images_before(
    db: &Database,
    chat_id: &str,
    before: Option<&str>,
) -> Result<bool, StorageError> {
    Ok(db.lock()?.query_row(
        "SELECT EXISTS(SELECT 1 FROM messages WHERE chat_id = ?1 AND images IS NOT NULL
         AND (?2 IS NULL OR rowid < (SELECT rowid FROM messages WHERE id = ?2 AND chat_id = ?1)))",
        params![chat_id, before],
        |r| r.get(0),
    )?)
}

/// Whether a chat contains local documents.
pub fn has_documents(db: &Database, chat_id: &str) -> Result<bool, StorageError> {
    Ok(db.lock()?.query_row(
        "SELECT EXISTS(SELECT 1 FROM messages WHERE chat_id = ?1 AND documents IS NOT NULL)",
        [chat_id],
        |r| r.get(0),
    )?)
}

/// Reads one message.
pub fn get(db: &Database, id: &str) -> Result<Option<Message>, StorageError> {
    use rusqlite::OptionalExtension;
    Ok(db
        .lock()?
        .query_row(
            &format!("SELECT {COLUMNS} FROM messages WHERE id = ?1"),
            [id],
            from_row,
        )
        .optional()?)
}

/// Deletes a message and every message stored after it in the same chat; returns how many.
pub fn delete_from(db: &Database, chat_id: &str, message_id: &str) -> Result<usize, StorageError> {
    Ok(db.lock()?.execute(
        "DELETE FROM messages WHERE chat_id = ?1
         AND rowid >= (SELECT rowid FROM messages WHERE id = ?2 AND chat_id = ?1)",
        params![chat_id, message_id],
    )?)
}

/// A message or chat title matching a search.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchRow {
    /// Chat holding the match.
    pub chat_id: String,
    /// Chat title.
    pub title: String,
    /// Matching message, `None` for a title match.
    pub message_id: Option<String>,
    /// Matching text (the title or the message content).
    pub text: String,
    /// Chat last activity (unix ms).
    pub updated_at: i64,
}

/// Escapes `%`, `_` and `\` for a `LIKE ... ESCAPE '\'` pattern.
fn like_pattern(query: &str) -> String {
    let mut out = String::from("%");
    for c in query.chars() {
        if matches!(c, '%' | '_' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('%');
    out
}

/// Chats whose title, or user/assistant messages, contain `query` (ASCII case-insensitive).
/// Title matches come first; both groups are ordered by chat recency.
pub fn search(db: &Database, query: &str, limit: usize) -> Result<Vec<SearchRow>, StorageError> {
    let conn = db.lock()?;
    let pattern = like_pattern(query);
    let limit = i64::try_from(limit).unwrap_or(i64::MAX);
    let mut stmt = conn.prepare(
        "SELECT chat_id, title, message_id, text, updated_at FROM (
           SELECT c.id AS chat_id, c.title AS title, NULL AS message_id, c.title AS text,
                  c.updated_at AS updated_at, 0 AS kind, 0 AS created_at
             FROM chats c
            WHERE c.title LIKE ?1 ESCAPE '\\'
              AND EXISTS (SELECT 1 FROM messages m WHERE m.chat_id = c.id)
           UNION ALL
           SELECT c.id, c.title, m.id, m.content, c.updated_at, 1, m.created_at
             FROM messages m JOIN chats c ON c.id = m.chat_id
            WHERE m.role IN ('user', 'assistant') AND m.content LIKE ?1 ESCAPE '\\'
         ) ORDER BY kind, updated_at DESC, chat_id, created_at LIMIT ?2",
    )?;
    let rows = stmt
        .query_map(params![pattern, limit], |r| {
            Ok(SearchRow {
                chat_id: r.get(0)?,
                title: r.get(1)?,
                message_id: r.get(2)?,
                text: r.get(3)?,
                updated_at: r.get(4)?,
            })
        })?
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
