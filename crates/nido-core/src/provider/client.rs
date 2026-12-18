//! HTTP side of providers: address handling, connection tests and model lists.
//!
//! Endpoint shapes: Ollama `GET /api/version`, `GET /api/tags` (verified against Ollama
//! 0.40.22; see `tests/fixtures/ollama_*.json`); OpenAI-compatible `GET /v1/models`.

use std::net::IpAddr;
use std::time::{Duration, Instant};

use reqwest::{Client, StatusCode, Url};
use serde::Deserialize;

use super::types::{ConnectionStatus, ConnectionTest, ProviderKind, ProviderModel};
use crate::error::{AppError, ErrorCode};

/// Time allowed for a probe or a model listing.
pub const PROBE_TIMEOUT: Duration = Duration::from_secs(5);

/// Largest accepted model-list or version response.
pub const MAX_RESPONSE_BYTES: usize = 4 * 1024 * 1024;

/// Errors raised while talking to a provider.
#[derive(Debug, thiserror::Error)]
pub enum ProviderError {
    /// The address is not usable.
    #[error("invalid provider address: {0}")]
    InvalidAddress(String),
    /// Nothing answered.
    #[error("cannot reach the provider: {0}")]
    Unreachable(String),
    /// The server rejected the API key.
    #[error("the provider rejected the API key")]
    Unauthorized,
    /// The server answered something unexpected.
    #[error("unexpected provider response: {0}")]
    Unexpected(String),
}

impl From<ProviderError> for AppError {
    fn from(err: ProviderError) -> Self {
        let details = err.to_string();
        match err {
            ProviderError::InvalidAddress(_) => {
                AppError::new(ErrorCode::InvalidInput, "Invalid provider address")
            }
            ProviderError::Unreachable(_) => AppError::new(
                ErrorCode::ProviderUnreachable,
                "The provider is unreachable",
            ),
            ProviderError::Unauthorized => AppError::new(
                ErrorCode::ProviderUnauthorized,
                "The provider rejected the credentials",
            ),
            ProviderError::Unexpected(_) => AppError::new(
                ErrorCode::GenerationFailed,
                "The provider answered unexpectedly",
            ),
        }
        .with_details(details)
    }
}

/// Normalizes a user-typed address to the server root: adds `http://` when missing, drops the
/// trailing slash, a trailing `/v1`, any query or fragment.
pub fn normalize_base_url(input: &str) -> Result<String, ProviderError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(ProviderError::InvalidAddress("empty address".into()));
    }
    let with_scheme = if trimmed.contains("://") {
        trimmed.to_string()
    } else {
        format!("http://{trimmed}")
    };
    let mut url =
        Url::parse(&with_scheme).map_err(|e| ProviderError::InvalidAddress(e.to_string()))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(ProviderError::InvalidAddress(
            "only http and https addresses are supported".into(),
        ));
    }
    if url.host_str().map_or(true, str::is_empty) {
        return Err(ProviderError::InvalidAddress("missing host".into()));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(ProviderError::InvalidAddress(
            "put the API key in its own field, not in the address".into(),
        ));
    }
    url.set_query(None);
    url.set_fragment(None);
    let mut path = url.path().trim_end_matches('/').to_string();
    if let Some(stripped) = path.strip_suffix("/v1") {
        path = stripped.to_string();
    }
    url.set_path(&path);
    Ok(url.as_str().trim_end_matches('/').to_string())
}

/// True when the address points at this Mac.
pub fn is_loopback(base_url: &str) -> bool {
    let Ok(url) = Url::parse(base_url) else {
        return false;
    };
    let Some(host) = url.host_str() else {
        return false;
    };
    let host = host.trim_start_matches('[').trim_end_matches(']');
    host.eq_ignore_ascii_case("localhost")
        || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

fn request(client: &Client, url: String, api_key: Option<&str>) -> reqwest::RequestBuilder {
    let req = client.get(url).timeout(PROBE_TIMEOUT);
    match api_key.filter(|k| !k.is_empty()) {
        Some(key) => req.bearer_auth(key),
        None => req,
    }
}

async fn get_json(
    client: &Client,
    url: String,
    api_key: Option<&str>,
) -> Result<serde_json::Value, ProviderError> {
    let mut response = request(client, url, api_key).send().await.map_err(|e| {
        if e.is_connect() || e.is_timeout() {
            ProviderError::Unreachable(e.to_string())
        } else {
            ProviderError::Unexpected(e.to_string())
        }
    })?;
    match response.status() {
        s if s.is_success() => {
            let mut body = Vec::new();
            while let Some(chunk) = response
                .chunk()
                .await
                .map_err(|e| ProviderError::Unexpected(e.to_string()))?
            {
                if body.len() + chunk.len() > MAX_RESPONSE_BYTES {
                    return Err(ProviderError::Unexpected(
                        "the response is too large".into(),
                    ));
                }
                body.extend_from_slice(&chunk);
            }
            serde_json::from_slice(&body).map_err(|e| ProviderError::Unexpected(e.to_string()))
        }
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => Err(ProviderError::Unauthorized),
        s => Err(ProviderError::Unexpected(format!("HTTP {s}"))),
    }
}

/// Models offered by a provider. Embedding models are left out: they cannot chat.
pub async fn list_models(
    client: &Client,
    kind: ProviderKind,
    base_url: &str,
    api_key: Option<&str>,
) -> Result<Vec<ProviderModel>, ProviderError> {
    match kind {
        ProviderKind::Ollama => {
            let json = get_json(client, format!("{base_url}/api/tags"), api_key).await?;
            parse_ollama_tags(&json)
        }
        ProviderKind::OpenaiCompatible => {
            let json = get_json(client, format!("{base_url}/v1/models"), api_key).await?;
            parse_openai_models(&json)
        }
    }
}

#[derive(Deserialize)]
struct OllamaTags {
    models: Option<Vec<OllamaModel>>,
}

#[derive(Deserialize)]
struct OllamaModel {
    name: String,
    size: Option<u64>,
    details: Option<OllamaDetails>,
}

#[derive(Deserialize)]
struct OllamaDetails {
    family: Option<String>,
    parameter_size: Option<String>,
    quantization_level: Option<String>,
}

/// Parses `GET /api/tags`.
pub fn parse_ollama_tags(json: &serde_json::Value) -> Result<Vec<ProviderModel>, ProviderError> {
    let tags: OllamaTags = serde_json::from_value(json.clone())
        .map_err(|e| ProviderError::Unexpected(e.to_string()))?;
    let models = tags.models.ok_or_else(|| {
        ProviderError::Unexpected("the response has no `models` list".to_string())
    })?;
    Ok(models
        .into_iter()
        .filter(|m| {
            let family = m.details.as_ref().and_then(|d| d.family.as_deref());
            !matches!(family, Some("bert" | "nomic-bert"))
        })
        .map(|m| {
            let d = m.details;
            ProviderModel {
                display_name: m.name.clone(),
                id: m.name,
                size_bytes: m.size,
                parameter_size: d.as_ref().and_then(|d| d.parameter_size.clone()),
                quantization: d.as_ref().and_then(|d| d.quantization_level.clone()),
                family: d.and_then(|d| d.family),
            }
        })
        .collect())
}

/// Parses `GET /v1/models`.
pub fn parse_openai_models(json: &serde_json::Value) -> Result<Vec<ProviderModel>, ProviderError> {
    let data = json
        .get("data")
        .and_then(|d| d.as_array())
        .ok_or_else(|| ProviderError::Unexpected("the response has no `data` list".into()))?;
    Ok(data
        .iter()
        .filter_map(|m| m.get("id").and_then(|i| i.as_str()))
        .filter(|id| !id.to_ascii_lowercase().contains("embed"))
        .map(|id| ProviderModel {
            id: id.to_string(),
            display_name: id.to_string(),
            size_bytes: None,
            parameter_size: None,
            quantization: None,
            family: None,
        })
        .collect())
}

/// Checks that a server answers, and counts its models.
pub async fn probe(
    client: &Client,
    kind: ProviderKind,
    base_url: &str,
    api_key: Option<&str>,
) -> ConnectionTest {
    let started = Instant::now();
    let version = match kind {
        ProviderKind::Ollama => get_json(client, format!("{base_url}/api/version"), api_key)
            .await
            .map(|j| {
                j.get("version")
                    .and_then(|v| v.as_str())
                    .map(str::to_string)
            }),
        ProviderKind::OpenaiCompatible => Ok(None),
    };
    let result = match version {
        Ok(version) => list_models(client, kind, base_url, api_key)
            .await
            .map(|models| (version, models.len())),
        Err(e) => Err(e),
    };
    let latency_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    match result {
        Ok((version, count)) => ConnectionTest {
            status: ConnectionStatus::Connected,
            version,
            model_count: Some(u32::try_from(count).unwrap_or(u32::MAX)),
            latency_ms,
            message: None,
        },
        Err(e) => ConnectionTest {
            status: match e {
                ProviderError::Unreachable(_) => ConnectionStatus::Unreachable,
                ProviderError::Unauthorized => ConnectionStatus::Unauthorized,
                _ => ConnectionStatus::Error,
            },
            version: None,
            model_count: None,
            latency_ms,
            message: Some(e.to_string()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_addresses() {
        let n = |s: &str| normalize_base_url(s).unwrap();
        assert_eq!(n("127.0.0.1:11434"), "http://127.0.0.1:11434");
        assert_eq!(n(" http://localhost:1234/v1/ "), "http://localhost:1234");
        assert_eq!(n("http://127.0.0.1:1234/v1"), "http://127.0.0.1:1234");
        assert_eq!(n("https://box.lan/llm/v1?x=1#f"), "https://box.lan/llm");
        assert!(normalize_base_url("").is_err());
        assert!(normalize_base_url("ftp://x").is_err());
        assert!(normalize_base_url("http://user:pw@host").is_err());
    }

    #[test]
    fn loopback_detection() {
        assert!(is_loopback("http://127.0.0.1:11434"));
        assert!(is_loopback("http://localhost:1234"));
        assert!(is_loopback("http://[::1]:1234"));
        assert!(!is_loopback("http://192.168.1.20:11434"));
        assert!(!is_loopback("https://api.example.com"));
        assert!(!is_loopback("not a url"));
    }

    #[test]
    fn parses_recorded_ollama_responses() {
        let empty: serde_json::Value =
            serde_json::from_str(include_str!("../../tests/fixtures/ollama_tags_empty.json"))
                .unwrap();
        assert!(parse_ollama_tags(&empty).unwrap().is_empty());
        let tags: serde_json::Value = serde_json::from_str(include_str!(
            "../../tests/fixtures/ollama_tags_docs_shape.json"
        ))
        .unwrap();
        let models = parse_ollama_tags(&tags).unwrap();
        assert_eq!(models.len(), 1, "embedding models are left out");
        assert_eq!(models[0].id, "llama3.2:3b");
        assert_eq!(models[0].quantization.as_deref(), Some("Q4_K_M"));
        assert_eq!(models[0].parameter_size.as_deref(), Some("3.2B"));
        assert_eq!(models[0].size_bytes, Some(2_019_393_189));
        assert!(parse_ollama_tags(&serde_json::json!({"nope": 1})).is_err());
    }

    #[test]
    fn parses_openai_model_lists() {
        let empty: serde_json::Value = serde_json::from_str(include_str!(
            "../../tests/fixtures/ollama_v1_models_empty.json"
        ))
        .unwrap();
        assert!(parse_openai_models(&empty).unwrap().is_empty());
        let lm = serde_json::json!({"object":"list","data":[
            {"id":"qwen2.5-7b-instruct","object":"model","owned_by":"organization_owner"},
            {"id":"text-embedding-nomic-embed-text-v1.5","object":"model"}]});
        let models = parse_openai_models(&lm).unwrap();
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].id, "qwen2.5-7b-instruct");
    }
}
