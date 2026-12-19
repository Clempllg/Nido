//! Markdown export and search excerpts for chats (SPEC §5.3, §6.5, §6.11).

use super::{Chat, Message, MessageRole};

/// Characters kept on each side of a match in a search excerpt.
const SNIPPET_RADIUS: usize = 60;

/// Renders a chat as Markdown. `model_name` maps a model id to its display name.
pub fn render(
    chat: &Chat,
    messages: &[Message],
    model_name: &dyn Fn(&Option<String>) -> Option<String>,
) -> String {
    // One line only, so a title cannot inject Markdown headings or blocks.
    let flat_title = chat.title.split_whitespace().collect::<Vec<_>>().join(" ");
    let title = if flat_title.is_empty() {
        "Untitled chat"
    } else {
        flat_title.as_str()
    };
    let mut out = format!("# {title}\n");
    for m in messages {
        out.push('\n');
        match m.role {
            MessageRole::User => {
                out.push_str("## You\n\n");
                if let Some(images) = &m.images {
                    for _ in images {
                        out.push_str("*Image attachment*\n\n");
                    }
                }
                for document in m.documents.iter().flatten() {
                    out.push_str(&format!("Document attachment: {}\n\n", document.name));
                }
                out.push_str(m.content.trim_end());
                out.push('\n');
            }
            MessageRole::Assistant => {
                match model_name(&m.model_id) {
                    Some(name) => out.push_str(&format!("## Assistant ({name})\n\n")),
                    None => out.push_str("## Assistant\n\n"),
                }
                if let Some(reasoning) = m.reasoning.as_deref().filter(|r| !r.trim().is_empty()) {
                    let summary = match m.reasoning_ms {
                        Some(ms) => format!("Thought for {}s", (ms.saturating_add(500)) / 1000),
                        None => "Thoughts".to_string(),
                    };
                    out.push_str(&format!(
                        "<details>\n<summary>{summary}</summary>\n\n{}\n\n</details>\n\n",
                        reasoning.trim()
                    ));
                }
                out.push_str(m.content.trim_end());
                out.push('\n');
            }
            MessageRole::Event => {
                out.push_str(&format!("---\n\n*Switched to {}*\n\n---\n", m.content));
            }
            MessageRole::System => {}
        }
    }
    out
}

/// An excerpt of `text` around the first (ASCII case-insensitive) occurrence of `needle`.
pub fn snippet(text: &str, needle: &str) -> String {
    // Markdown punctuation is noise in a one-line excerpt.
    let plain = text.replace(['*', '`', '#', '>'], "");
    let flat: Vec<char> = plain
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .collect();
    let lower = |c: &char| c.to_ascii_lowercase();
    let pat: Vec<char> = needle.chars().map(|c| c.to_ascii_lowercase()).collect();
    let hay: Vec<char> = flat.iter().map(lower).collect();
    let at = (0..hay.len().saturating_sub(pat.len().saturating_sub(1)))
        .find(|&i| !pat.is_empty() && hay[i..].starts_with(&pat))
        .unwrap_or(0);
    let from = at.saturating_sub(SNIPPET_RADIUS);
    let to = (at + pat.len() + SNIPPET_RADIUS).min(flat.len());
    let mut s: String = flat[from..to].iter().collect();
    if from > 0 {
        s.insert(0, '…');
    }
    if to < flat.len() {
        s.push('…');
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chats::MessageStatus;

    fn msg(role: MessageRole, content: &str) -> Message {
        Message {
            id: "m".into(),
            chat_id: "c".into(),
            role,
            content: content.into(),
            images: None,
            documents: None,
            reasoning: None,
            model_id: Some("a/b:Q4_K_M".into()),
            options_snapshot: None,
            tokens_per_second: None,
            token_count: None,
            prompt_token_count: None,
            generated_token_count: None,
            status: MessageStatus::Complete,
            created_at: 0,
            reasoning_ms: None,
        }
    }

    fn chat(title: &str) -> Chat {
        Chat {
            provider_id: None,
            id: "c".into(),
            title: title.into(),
            model_id: None,
            options_override: None,
            created_at: 0,
            updated_at: 0,
            context_folder: None,
        }
    }

    #[test]
    fn exports_every_role() {
        let mut answer = msg(MessageRole::Assistant, "Hi!\n");
        answer.reasoning = Some("thinking".into());
        answer.reasoning_ms = Some(12_400);
        let md = render(
            &chat("Greetings"),
            &[
                msg(MessageRole::User, "Hello"),
                answer,
                msg(MessageRole::Event, "Model D"),
                msg(MessageRole::Assistant, "Again"),
            ],
            &|id| id.as_ref().map(|_| "Model B".to_string()),
        );
        assert!(md.starts_with("# Greetings\n"));
        assert!(md.contains("## You\n\nHello\n"));
        assert!(
            md.contains("## Assistant (Model B)\n\n<details>\n<summary>Thought for 12s</summary>")
        );
        assert!(md.contains("thinking\n\n</details>\n\nHi!\n"));
        assert!(md.contains("*Switched to Model D*"));
        assert!(md.trim_end().ends_with("Again"));
    }

    #[test]
    fn multi_line_titles_stay_on_one_line() {
        let md = render(&chat("a\n## injected"), &[], &|_| None);
        assert!(md.starts_with("# a ## injected\n"));
    }

    #[test]
    fn untitled_chats_get_a_title() {
        assert!(render(&chat(" "), &[], &|_| None).starts_with("# Untitled chat"));
    }

    #[test]
    fn snippets_center_on_the_match() {
        let text = format!("{} needle {}", "a ".repeat(100), "b ".repeat(100));
        let s = snippet(&text, "NEEDLE");
        assert!(s.contains("needle"));
        assert!(s.starts_with('…') && s.ends_with('…'));
        assert!(s.chars().count() < 160);
        assert_eq!(snippet("short text", "zzz"), "short text");
        assert_eq!(snippet("**Bold** `code`", "bold"), "Bold code");
    }
}
