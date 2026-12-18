//! Server-sent events parsing for `POST /v1/chat/completions` (SPEC §4.6).
//!
//! Field names verified against llama.cpp b13263: deltas carry `content` (null in the first
//! chunk) and/or `reasoning_content`; the final chunk carries `finish_reason` and `timings`.

use serde::Deserialize;

/// Most bytes kept while waiting for the end of an event. A token delta is a few bytes, so a
/// server that exceeds this without ever ending an event is broken or hostile.
pub const MAX_PENDING_BYTES: usize = 8 * 1024 * 1024;

/// Incremental SSE decoder: feed bytes, get complete `data:` payloads.
#[derive(Debug, Default)]
pub struct SseParser {
    buf: Vec<u8>,
    /// Bytes of `buf` already searched for an event end (avoids rescanning on every push).
    scanned: usize,
}

impl SseParser {
    /// Bytes received but not yet part of a complete event.
    pub fn pending_bytes(&self) -> usize {
        self.buf.len()
    }

    /// Appends bytes and returns the payloads of every completed event.
    pub fn push(&mut self, bytes: &[u8]) -> Vec<String> {
        self.buf.extend_from_slice(bytes);
        let mut events = Vec::new();
        while let Some((end, sep)) = find_event_end(&self.buf, self.scanned) {
            self.scanned = 0;
            let raw: Vec<u8> = self.buf.drain(..end + sep).collect();
            let text = String::from_utf8_lossy(&raw[..end]);
            let data: Vec<&str> = text
                .lines()
                .filter_map(|l| l.strip_prefix("data:"))
                .map(|d| d.strip_prefix(' ').unwrap_or(d))
                .collect();
            if !data.is_empty() {
                events.push(data.join("\n"));
            }
        }
        // A separator is at most 4 bytes long: it may straddle the next push.
        self.scanned = self.buf.len().saturating_sub(3);
        events
    }
}

/// Position of the first blank line (`\n\n` or `\r\n\r\n`) at or after `from`, and the
/// separator length.
fn find_event_end(buf: &[u8], from: usize) -> Option<(usize, usize)> {
    (from..buf.len()).find_map(|i| {
        if buf[i..].starts_with(b"\n\n") {
            Some((i, 2))
        } else if buf[i..].starts_with(b"\r\n\r\n") {
            Some((i, 4))
        } else {
            None
        }
    })
}

/// Timings reported by the server, optionally on each chunk.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct Timings {
    /// Server-measured generation speed.
    pub predicted_per_second: Option<f64>,
    /// Number of generated tokens.
    pub predicted_n: Option<u32>,
}

/// What one SSE payload contains.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ChunkInfo {
    /// Answer text delta.
    pub content: Option<String>,
    /// Reasoning text delta.
    pub reasoning: Option<String>,
    /// Set on the last content chunk.
    pub finish_reason: Option<String>,
    /// Present on the last chunk or on intermediate chunks when requested.
    pub timings: Option<Timings>,
    /// `usage.completion_tokens`, sent by OpenAI-compatible servers (Ollama, LM Studio, ...).
    pub completion_tokens: Option<u32>,
    /// Full tokenized prompt, including cached tokens.
    pub prompt_tokens: Option<u32>,
}

#[derive(Deserialize)]
struct RawChunk {
    #[serde(default)]
    choices: Vec<RawChoice>,
    timings: Option<Timings>,
    usage: Option<RawUsage>,
}

#[derive(Deserialize, Default)]
struct RawUsage {
    prompt_tokens: Option<u32>,
    completion_tokens: Option<u32>,
}

#[derive(Deserialize)]
struct RawChoice {
    #[serde(default)]
    delta: RawDelta,
    finish_reason: Option<String>,
}

#[derive(Deserialize, Default)]
struct RawDelta {
    content: Option<String>,
    reasoning_content: Option<String>,
    /// Ollama's OpenAI endpoint names the thinking text `reasoning`.
    reasoning: Option<String>,
}

/// Result of parsing one payload.
#[derive(Debug, Clone, PartialEq)]
pub enum Payload {
    /// The `[DONE]` sentinel.
    Done,
    /// A completion chunk.
    Chunk(ChunkInfo),
    /// An error object (`{"error": {...}}`) sent in the stream.
    Error(String),
}

/// Parses one `data:` payload.
pub fn parse_payload(data: &str) -> Result<Payload, serde_json::Error> {
    let data = data.trim();
    if data == "[DONE]" {
        return Ok(Payload::Done);
    }
    let value: serde_json::Value = serde_json::from_str(data)?;
    if let Some(err) = value.get("error") {
        let msg = err
            .get("message")
            .and_then(|m| m.as_str())
            .unwrap_or("server error");
        return Ok(Payload::Error(msg.to_string()));
    }
    let raw: RawChunk = serde_json::from_value(value)?;
    let usage = raw.usage.unwrap_or_default();
    let mut info = ChunkInfo {
        timings: raw.timings,
        completion_tokens: usage.completion_tokens,
        prompt_tokens: usage.prompt_tokens,
        ..ChunkInfo::default()
    };
    if let Some(choice) = raw.choices.into_iter().next() {
        info.content = choice.delta.content.filter(|s| !s.is_empty());
        info.reasoning = choice
            .delta
            .reasoning_content
            .or(choice.delta.reasoning)
            .filter(|s| !s.is_empty());
        info.finish_reason = choice.finish_reason;
    }
    Ok(Payload::Chunk(info))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_events_across_arbitrary_chunk_boundaries() {
        let mut p = SseParser::default();
        assert!(p.push(b"data: {\"a\":1}\n").is_empty());
        let out = p.push(b"\ndata: [DO");
        assert_eq!(out, vec!["{\"a\":1}"]);
        assert_eq!(p.push(b"NE]\r\n\r\n"), vec!["[DONE]"]);
    }

    #[test]
    fn reports_pending_bytes_and_finds_separators_split_across_pushes() {
        let mut p = SseParser::default();
        assert!(p.push(b"data: x\r\n\r").is_empty());
        assert_eq!(p.pending_bytes(), 10);
        assert_eq!(p.push(b"\n"), vec!["x"]);
        assert_eq!(p.pending_bytes(), 0);
        assert!(p.push(&vec![b'a'; 1000]).is_empty());
        assert!(p.push(&vec![b'a'; 1000]).is_empty());
        assert_eq!(p.pending_bytes(), 2000);
    }

    #[test]
    fn ignores_comments_and_keeps_multibyte_text() {
        let mut p = SseParser::default();
        let out = p.push(": ping\n\ndata: {\"t\":\"é\"}\n\n".as_bytes());
        assert_eq!(out, vec!["{\"t\":\"é\"}"]);
    }

    #[test]
    fn parses_real_chunks() {
        // Shapes recorded from llama-server b13263 (Qwen3-0.6B).
        let first = r#"{"choices":[{"finish_reason":null,"index":0,"delta":{"role":"assistant","content":null}}],"object":"chat.completion.chunk"}"#;
        assert_eq!(
            parse_payload(first).unwrap(),
            Payload::Chunk(ChunkInfo::default())
        );
        let think = r#"{"choices":[{"finish_reason":null,"index":0,"delta":{"reasoning_content":"Okay"}}]}"#;
        let Payload::Chunk(c) = parse_payload(think).unwrap() else {
            panic!()
        };
        assert_eq!(c.reasoning.as_deref(), Some("Okay"));
        assert_eq!(c.content, None);
        let last = r#"{"choices":[{"finish_reason":"length","index":0,"delta":{}}],"timings":{"cache_n":0,"prompt_n":18,"predicted_n":120,"predicted_per_second":221.48}}"#;
        let Payload::Chunk(c) = parse_payload(last).unwrap() else {
            panic!()
        };
        assert_eq!(c.finish_reason.as_deref(), Some("length"));
        let t = c.timings.unwrap();
        assert_eq!(t.predicted_n, Some(120));
        assert_eq!(t.predicted_per_second, Some(221.48));
    }

    #[test]
    fn parses_ollama_reasoning_and_usage_chunks() {
        // Shapes of Ollama's OpenAI endpoint: `reasoning` instead of `reasoning_content`, and
        // token usage in a trailing chunk without choices.
        let think = r#"{"choices":[{"index":0,"delta":{"role":"assistant","content":"","reasoning":"Okay"},"finish_reason":null}]}"#;
        let Payload::Chunk(c) = parse_payload(think).unwrap() else {
            panic!()
        };
        assert_eq!(c.reasoning.as_deref(), Some("Okay"));
        assert_eq!(c.content, None, "empty content is dropped");
        let usage = r#"{"choices":[],"usage":{"prompt_tokens":12,"completion_tokens":9,"total_tokens":21}}"#;
        let Payload::Chunk(c) = parse_payload(usage).unwrap() else {
            panic!()
        };
        assert_eq!(c.completion_tokens, Some(9));
    }

    #[test]
    fn parses_done_and_errors() {
        assert_eq!(parse_payload("[DONE]").unwrap(), Payload::Done);
        assert_eq!(
            parse_payload(r#"{"error":{"message":"boom","code":500}}"#).unwrap(),
            Payload::Error("boom".into())
        );
        assert!(parse_payload("not json").is_err());
    }
}
