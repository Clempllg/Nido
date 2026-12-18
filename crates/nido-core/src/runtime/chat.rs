//! Streaming chat completions against llama-server (SPEC §4.6).

use std::collections::VecDeque;
use std::time::Instant;

use serde_json::{json, Value};

use super::server::Endpoint;
use super::sse::{parse_payload, ChunkInfo, Payload, SseParser, MAX_PENDING_BYTES};
use super::RuntimeError;
use crate::options::GenerationOptions;

/// A message sent to the model.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatMessage {
    /// `system`, `user` or `assistant`.
    pub role: String,
    /// Text.
    pub content: String,
    /// Local image data URLs.
    pub images: Option<Vec<String>>,
}

/// A chat completion request.
#[derive(Debug, Clone)]
pub struct ChatRequest {
    /// Conversation so far (the system prompt is added from `options`).
    pub messages: Vec<ChatMessage>,
    /// Resolved generation options.
    pub options: GenerationOptions,
    /// Model name for external providers (Ollama, OpenAI-compatible servers). `None` targets
    /// Nido's own llama-server, which serves a single model and needs no name.
    pub model: Option<String>,
}

impl ChatRequest {
    /// JSON body for `POST /v1/chat/completions`.
    pub fn body(&self) -> Value {
        let o = &self.options;
        let mut messages = Vec::new();
        if let Some(sys) = o.system_prompt.as_deref().filter(|s| !s.trim().is_empty()) {
            messages.push(json!({"role": "system", "content": sys}));
        }
        for m in &self.messages {
            let content = match &m.images {
                Some(images) if !images.is_empty() => {
                    let mut parts = Vec::new();
                    if !m.content.is_empty() {
                        parts.push(json!({"type": "text", "text": m.content}));
                    }
                    parts.extend(
                        images
                            .iter()
                            .map(|url| json!({"type": "image_url", "image_url": {"url": url}})),
                    );
                    json!(parts)
                }
                _ => json!(m.content),
            };
            messages.push(json!({"role": m.role, "content": content}));
        }
        let mut body = json!({
            "messages": messages,
            "stream": true,
            "stream_options": { "include_usage": true },
            "temperature": o.temperature,
            "top_p": o.top_p,
            "top_k": o.top_k,
            "min_p": o.min_p,
            "repeat_penalty": o.repeat_penalty,
        });
        if let Some(seed) = o.seed {
            body["seed"] = json!(seed);
        }
        if let Some(max) = o.max_tokens {
            body["max_tokens"] = json!(max);
        }
        match &self.model {
            None => {
                body["timings_per_token"] = json!(true);
                if let Some(thinking) = o.thinking {
                    body["chat_template_kwargs"] = json!({ "enable_thinking": thinking });
                }
            }
            Some(model) => {
                // External servers require the model name.
                // Load-time options and the thinking switch belong to Nido's runtime only.
                body["model"] = json!(model);
            }
        }
        body
    }
}

/// At most this many bytes of an error response are read (only a short excerpt is shown).
const ERROR_BODY_LIMIT: usize = 8 * 1024;

/// Reads the start of an error body without trusting the server to keep it short.
async fn read_error_body(mut response: reqwest::Response) -> String {
    let mut body = Vec::new();
    while body.len() < ERROR_BODY_LIMIT {
        match response.chunk().await {
            Ok(Some(bytes)) => body.extend_from_slice(&bytes),
            _ => break,
        }
    }
    String::from_utf8_lossy(&body).into_owned()
}

/// One step of a streaming answer.
#[derive(Debug, Clone, PartialEq)]
pub enum StreamItem {
    /// Reasoning text.
    Reasoning(String),
    /// Answer text.
    Content(String),
    /// Generated tokens reported so far, including reasoning.
    TokenProgress(u32),
    /// The stream ended normally.
    Done {
        /// Server-reported (or computed) speed.
        tokens_per_second: Option<f32>,
        /// Server-reported (or counted) tokens.
        token_count: Option<u32>,
        /// Full prompt tokens reported by the server.
        prompt_token_count: Option<u32>,
        /// Generated tokens reported by the server.
        generated_token_count: Option<u32>,
    },
}

/// An open streaming response. Dropping it closes the connection, which cancels generation.
pub struct ChatStream {
    response: reqwest::Response,
    parser: SseParser,
    queue: VecDeque<StreamItem>,
    finished: bool,
    has_images: bool,
    deltas: u32,
    first_delta: Option<Instant>,
    last_timings: Option<super::sse::Timings>,
    completion_tokens: Option<u32>,
    reported_progress: u32,
    prompt_tokens: Option<u32>,
    last_delta: Option<Instant>,
}

impl ChatStream {
    /// Sends the request and returns once response headers arrive.
    pub async fn open(
        client: &reqwest::Client,
        endpoint: &Endpoint,
        request: &ChatRequest,
    ) -> Result<Self, RuntimeError> {
        let has_images = request
            .messages
            .iter()
            .any(|message| message.images.is_some());
        let mut post = client
            .post(format!("{}/v1/chat/completions", endpoint.base_url))
            .json(&request.body());
        if !endpoint.api_key.is_empty() {
            post = post.bearer_auth(&endpoint.api_key);
        }
        let response = post.send().await.map_err(|e| {
            if e.is_connect() || e.is_timeout() {
                RuntimeError::ProviderUnreachable(e.to_string())
            } else {
                RuntimeError::Generation(e.to_string())
            }
        })?;
        if matches!(response.status().as_u16(), 401 | 403) {
            return Err(RuntimeError::ProviderUnauthorized(format!(
                "HTTP {}",
                response.status()
            )));
        }
        if !response.status().is_success() {
            let status = response.status();
            if has_images {
                return Err(RuntimeError::Generation(format!(
                    "HTTP {status}: image request rejected"
                )));
            }
            let body = read_error_body(response).await;
            let snippet: String = body.chars().take(300).collect();
            return Err(RuntimeError::Generation(format!(
                "HTTP {status}: {snippet}"
            )));
        }
        Ok(Self {
            response,
            parser: SseParser::default(),
            queue: VecDeque::new(),
            finished: false,
            has_images,
            deltas: 0,
            first_delta: None,
            last_timings: None,
            completion_tokens: None,
            reported_progress: 0,
            prompt_tokens: None,
            last_delta: None,
        })
    }

    /// Next item, or `None` after [`StreamItem::Done`]. Cancel-safe.
    pub async fn next(&mut self) -> Result<Option<StreamItem>, RuntimeError> {
        loop {
            if let Some(item) = self.queue.pop_front() {
                return Ok(Some(item));
            }
            if self.finished {
                return Ok(None);
            }
            match self.response.chunk().await {
                Ok(Some(bytes)) => {
                    for data in self.parser.push(&bytes) {
                        self.handle(&data)?;
                    }
                    if self.parser.pending_bytes() > MAX_PENDING_BYTES {
                        return Err(RuntimeError::Generation(
                            "the server sent an oversized stream event".into(),
                        ));
                    }
                }
                Ok(None) => {
                    // Connection closed without `[DONE]`: treat what we have as complete only
                    // if the server sent a finish reason; otherwise the server went away.
                    if !self.finished {
                        return Err(RuntimeError::Generation(
                            "the server closed the stream unexpectedly".into(),
                        ));
                    }
                }
                Err(e) => return Err(RuntimeError::Generation(e.to_string())),
            }
        }
    }

    fn handle(&mut self, data: &str) -> Result<(), RuntimeError> {
        if self.finished {
            // Anything after `[DONE]` is ignored: `Done` must stay the last item.
            return Ok(());
        }
        match parse_payload(data).map_err(|e| RuntimeError::Generation(e.to_string()))? {
            Payload::Done => {
                self.finish();
            }
            Payload::Error(msg) => {
                let message = if self.has_images {
                    "Image generation failed".into()
                } else {
                    msg
                };
                return Err(RuntimeError::Generation(message));
            }
            Payload::Chunk(ChunkInfo {
                content,
                reasoning,
                timings,
                completion_tokens,
                prompt_tokens,
                ..
            }) => {
                if let Some(t) = timings {
                    self.last_timings = Some(t);
                }
                if completion_tokens.is_some() {
                    self.completion_tokens = completion_tokens;
                }
                self.prompt_tokens = prompt_tokens.or(self.prompt_tokens);
                for (text, is_reasoning) in [(reasoning, true), (content, false)] {
                    if let Some(text) = text {
                        let now = Instant::now();
                        self.first_delta.get_or_insert(now);
                        self.last_delta = Some(now);
                        self.deltas += 1;
                        self.queue.push_back(if is_reasoning {
                            StreamItem::Reasoning(text)
                        } else {
                            StreamItem::Content(text)
                        });
                    }
                }
                if let Some(count) =
                    completion_tokens.or_else(|| timings.and_then(|t| t.predicted_n))
                {
                    if count > self.reported_progress {
                        self.reported_progress = count;
                        self.queue.push_back(StreamItem::TokenProgress(count));
                    }
                }
            }
        }
        Ok(())
    }

    fn finish(&mut self) {
        self.finished = true;
        let timings = self.last_timings;
        let token_count = timings
            .and_then(|t| t.predicted_n)
            .or(self.completion_tokens)
            .or(Some(self.deltas));
        let generated_token_count = self
            .completion_tokens
            .or_else(|| timings.and_then(|t| t.predicted_n));
        let tps = timings
            .and_then(|t| t.predicted_per_second)
            .map(|v| v as f32)
            .or_else(|| {
                // Servers without timings: tokens over the span the text was streamed in.
                let span = self
                    .last_delta?
                    .duration_since(self.first_delta?)
                    .as_secs_f32();
                let tokens = self.completion_tokens.unwrap_or(self.deltas);
                (span > 0.0 && tokens > 1).then(|| (tokens - 1) as f32 / span)
            });
        self.queue.push_back(StreamItem::Done {
            tokens_per_second: tps,
            token_count,
            prompt_token_count: self.prompt_tokens,
            generated_token_count,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn body_contains_sampling_and_optional_fields() {
        let options = GenerationOptions {
            system_prompt: Some("Be brief".into()),
            seed: Some(3),
            max_tokens: Some(64),
            thinking: Some(false),
            ..GenerationOptions::default()
        };
        let req = ChatRequest {
            messages: vec![ChatMessage {
                role: "user".into(),
                content: "hi".into(),
                images: None,
            }],
            options,
            model: None,
        };
        let b = req.body();
        assert_eq!(b["stream"], true);
        assert_eq!(b["stream_options"]["include_usage"], true);
        assert_eq!(b["messages"][0]["role"], "system");
        assert_eq!(b["messages"][1]["content"], "hi");
        assert_eq!(b["top_k"], 40);
        assert_eq!(b["seed"], 3);
        assert_eq!(b["max_tokens"], 64);
        assert_eq!(b["chat_template_kwargs"]["enable_thinking"], false);
    }

    #[test]
    fn external_requests_name_the_model_and_skip_template_kwargs() {
        let req = ChatRequest {
            messages: vec![],
            options: GenerationOptions {
                thinking: Some(true),
                ..GenerationOptions::default()
            },
            model: Some("llama3.2:3b".into()),
        };
        let b = req.body();
        assert_eq!(b["model"], "llama3.2:3b");
        assert_eq!(b["stream_options"]["include_usage"], true);
        assert!(b.get("chat_template_kwargs").is_none());
    }

    #[test]
    fn optional_fields_are_omitted_by_default() {
        let req = ChatRequest {
            messages: vec![],
            options: GenerationOptions::default(),
            model: None,
        };
        let b = req.body();
        assert!(b.get("seed").is_none());
        assert!(b.get("max_tokens").is_none());
        assert!(b.get("chat_template_kwargs").is_none());
    }
}
