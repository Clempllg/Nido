//! External model providers: Ollama and OpenAI-compatible servers running on this Mac or on the
//! local network (LM Studio, llama.cpp server, vLLM...).
//!
//! Nido's own runtime (the bundled llama-server) is the implicit first provider: it has no row
//! here and chats that use it have `provider_id = None`. Cloud APIs are out of scope.
//!
//! Providers do not use Nido's load options (context length, GPU layers...): the server decides.
//! API keys live in the macOS Keychain only (see [`crate::secrets::ProviderSecrets`]).

mod client;
mod types;

use std::sync::Arc;
use std::time::Duration;

use crate::error::{AppError, ErrorCode};
use crate::ids::{now_ms, uuid_v7};
use crate::runtime::{ChatRequest, ChatStream, Endpoint};
use crate::secrets::{ProviderSecrets, SecretError};
use crate::storage::{providers_repo, Database, StorageError};

pub use client::{
    is_loopback, normalize_base_url, parse_ollama_tags, parse_openai_models, probe, ProviderError,
};
pub use types::{
    ConnectionStatus, ConnectionTest, DetectedProvider, NewProvider, ProviderConfig, ProviderKind,
    ProviderModel, ProviderPatch, ProviderRecord,
};

/// Longest accepted display name.
pub const NAME_MAX_CHARS: usize = 60;

/// How long auto-detection waits for each well-known port.
const DETECT_TIMEOUT: Duration = Duration::from_millis(1500);

struct Inner {
    db: Arc<Database>,
    secrets: Arc<dyn ProviderSecrets>,
    http: reqwest::Client,
}

/// Provider configuration, connection tests and model lists. Cheap to clone.
#[derive(Clone)]
pub struct ProviderService {
    inner: Arc<Inner>,
}

fn task_error(e: impl std::fmt::Display) -> AppError {
    AppError::new(ErrorCode::Unknown, "Background task failed").with_details(e.to_string())
}

fn secret_error(e: SecretError) -> AppError {
    AppError::from(e)
}

fn to_config(r: ProviderRecord) -> ProviderConfig {
    ProviderConfig {
        is_loopback: is_loopback(&r.base_url),
        id: r.id,
        kind: r.kind,
        name: r.name,
        base_url: r.base_url,
        enabled: r.enabled,
        has_api_key: r.has_api_key,
        status: r.last_status,
        last_error: r.last_error,
        last_checked_at: r.last_checked_at,
    }
}

fn clean_name(name: Option<&str>, kind: ProviderKind) -> Result<String, AppError> {
    let name = name.map(str::trim).filter(|n| !n.is_empty());
    match name {
        Some(n) if n.chars().count() > NAME_MAX_CHARS => Err(AppError::new(
            ErrorCode::InvalidInput,
            "Provider name too long",
        )),
        Some(n) => Ok(n.to_string()),
        None => Ok(kind.default_name().to_string()),
    }
}

impl ProviderService {
    /// Creates the service. API keys are read and written through `secrets`.
    pub fn new(db: Arc<Database>, secrets: Arc<dyn ProviderSecrets>) -> Self {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(5))
            // Servers are on this Mac or the local network: never route them through a system
            // proxy, and never follow a redirect (it would resend the conversation and the
            // API key elsewhere).
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap_or_default();
        Self {
            inner: Arc::new(Inner { db, secrets, http }),
        }
    }

    async fn db<T, F>(&self, f: F) -> Result<T, AppError>
    where
        T: Send + 'static,
        F: FnOnce(&Database) -> Result<T, StorageError> + Send + 'static,
    {
        let db = Arc::clone(&self.inner.db);
        tokio::task::spawn_blocking(move || f(&db))
            .await
            .map_err(task_error)?
            .map_err(AppError::from)
    }

    async fn secret<T, F>(&self, f: F) -> Result<T, AppError>
    where
        T: Send + 'static,
        F: FnOnce(&dyn ProviderSecrets) -> Result<T, SecretError> + Send + 'static,
    {
        let secrets = Arc::clone(&self.inner.secrets);
        tokio::task::spawn_blocking(move || f(secrets.as_ref()))
            .await
            .map_err(task_error)?
            .map_err(secret_error)
    }

    /// Configured providers in creation order.
    pub async fn list(&self) -> Result<Vec<ProviderConfig>, AppError> {
        Ok(self
            .db(providers_repo::list)
            .await?
            .into_iter()
            .map(to_config)
            .collect())
    }

    /// One configured provider.
    pub async fn get(&self, id: &str) -> Result<ProviderRecord, AppError> {
        let key = id.to_string();
        self.db(move |db| providers_repo::get(db, &key))
            .await?
            .ok_or_else(|| AppError::new(ErrorCode::NotFound, "Provider not found"))
    }

    /// Adds a provider (without contacting it).
    pub async fn add(&self, new: NewProvider) -> Result<ProviderConfig, AppError> {
        let base_url = normalize_base_url(
            new.base_url
                .as_deref()
                .unwrap_or_else(|| new.kind.default_base_url()),
        )?;
        let api_key = crate::secrets::normalize_token(new.api_key.as_deref());
        let record = ProviderRecord {
            id: uuid_v7(),
            kind: new.kind,
            name: clean_name(new.name.as_deref(), new.kind)?,
            base_url,
            enabled: new.enabled.unwrap_or(true),
            has_api_key: api_key.is_some(),
            last_status: ConnectionStatus::Unknown,
            last_error: None,
            last_checked_at: None,
            created_at: now_ms(),
        };
        if let Some(key) = api_key {
            let id = record.id.clone();
            self.secret(move |s| s.set(&id, &key)).await?;
        }
        let stored = record.clone();
        if let Err(e) = self.db(move |db| providers_repo::insert(db, &stored)).await {
            let id = record.id.clone();
            let _ = self.secret(move |s| s.delete(&id)).await;
            return Err(e);
        }
        Ok(to_config(record))
    }

    /// Applies a patch. Changing the address resets the connection status.
    pub async fn update(&self, id: &str, patch: ProviderPatch) -> Result<ProviderConfig, AppError> {
        let mut record = self.get(id).await?;
        if let Some(name) = patch.name.as_deref() {
            record.name = clean_name(Some(name), record.kind)?;
        }
        if let Some(url) = patch.base_url.as_deref() {
            let url = normalize_base_url(url)?;
            if url != record.base_url {
                record.base_url = url;
                record.last_status = ConnectionStatus::Unknown;
                record.last_error = None;
                record.last_checked_at = None;
            }
        }
        if let Some(enabled) = patch.enabled {
            record.enabled = enabled;
        }
        let new_key = crate::secrets::normalize_token(patch.api_key.as_deref());
        let pid = record.id.clone();
        if let Some(key) = new_key {
            self.secret(move |s| s.set(&pid, &key)).await?;
            record.has_api_key = true;
        } else if patch.clear_api_key {
            self.secret(move |s| s.delete(&pid)).await?;
            record.has_api_key = false;
        }
        let stored = record.clone();
        self.db(move |db| providers_repo::update(db, &stored))
            .await?;
        Ok(to_config(record))
    }

    /// Removes a provider and its Keychain entry. Chats that used it keep their history; sending
    /// to them fails until another model is picked.
    pub async fn remove(&self, id: &str) -> Result<(), AppError> {
        let key = id.to_string();
        let existed = self.db(move |db| providers_repo::delete(db, &key)).await?;
        if !existed {
            return Err(AppError::new(ErrorCode::NotFound, "Provider not found"));
        }
        let key = id.to_string();
        self.secret(move |s| s.delete(&key)).await
    }

    async fn api_key(&self, record: &ProviderRecord) -> Result<Option<String>, AppError> {
        if !record.has_api_key {
            return Ok(None);
        }
        let id = record.id.clone();
        self.secret(move |s| s.get(&id)).await
    }

    /// Checks a configured provider and records the outcome.
    pub async fn test(&self, id: &str) -> Result<ConnectionTest, AppError> {
        let record = self.get(id).await?;
        let key = self.api_key(&record).await?;
        let result = client::probe(
            &self.inner.http,
            record.kind,
            &record.base_url,
            key.as_deref(),
        )
        .await;
        let (status, message) = (result.status, result.message.clone());
        let pid = record.id.clone();
        self.db(move |db| {
            providers_repo::set_status(db, &pid, status, message.as_deref(), now_ms())
        })
        .await?;
        Ok(result)
    }

    /// Checks an address before it is saved. When editing, `existing_id` lets an unchanged API
    /// key (not shown in the UI) be reused.
    pub async fn test_draft(
        &self,
        kind: ProviderKind,
        base_url: &str,
        api_key: Option<String>,
        existing_id: Option<String>,
    ) -> Result<ConnectionTest, AppError> {
        let base_url = normalize_base_url(base_url)?;
        let mut key = crate::secrets::normalize_token(api_key.as_deref());
        if key.is_none() {
            if let Some(id) = existing_id {
                let record = self.get(&id).await?;
                key = self.api_key(&record).await?;
            }
        }
        Ok(client::probe(&self.inner.http, kind, &base_url, key.as_deref()).await)
    }

    /// Models served by a provider.
    pub async fn list_models(&self, id: &str) -> Result<Vec<ProviderModel>, AppError> {
        let record = self.get(id).await?;
        if !record.enabled {
            return Err(AppError::new(
                ErrorCode::InvalidInput,
                "The provider is disabled",
            ));
        }
        let key = self.api_key(&record).await?;
        let models = client::list_models(
            &self.inner.http,
            record.kind,
            &record.base_url,
            key.as_deref(),
        )
        .await;
        // Keep the picker's connection dot honest without a separate check.
        let (status, message) = match &models {
            Ok(_) => (ConnectionStatus::Connected, None),
            Err(ProviderError::Unreachable(m)) => (ConnectionStatus::Unreachable, Some(m.clone())),
            Err(ProviderError::Unauthorized) => (ConnectionStatus::Unauthorized, None),
            Err(e) => (ConnectionStatus::Error, Some(e.to_string())),
        };
        let pid = record.id.clone();
        let _ = self
            .db(move |db| {
                providers_repo::set_status(db, &pid, status, message.as_deref(), now_ms())
            })
            .await;
        Ok(models?)
    }

    /// Looks for Ollama (port 11434) and LM Studio (port 1234) on this Mac.
    pub async fn detect(&self) -> Result<Vec<DetectedProvider>, AppError> {
        let configured = self.db(providers_repo::list).await?;
        let candidates = [
            (ProviderKind::Ollama, "Ollama", "http://127.0.0.1:11434"),
            (
                ProviderKind::OpenaiCompatible,
                "LM Studio",
                "http://127.0.0.1:1234",
            ),
        ];
        let probe_one = |kind: ProviderKind, url: &'static str| async move {
            tokio::time::timeout(
                DETECT_TIMEOUT,
                client::probe(&self.inner.http, kind, url, None),
            )
            .await
            .ok()
        };
        let (a, b) = tokio::join!(
            probe_one(candidates[0].0, candidates[0].2),
            probe_one(candidates[1].0, candidates[1].2)
        );
        Ok([a, b]
            .into_iter()
            .zip(candidates)
            .map(|(result, (kind, name, url))| {
                let (status, version, model_count) = match result {
                    Some(t) => (t.status, t.version, t.model_count),
                    None => (ConnectionStatus::Unreachable, None, None),
                };
                DetectedProvider {
                    kind,
                    name: name.to_string(),
                    base_url: url.to_string(),
                    status,
                    version,
                    model_count,
                    already_added: configured
                        .iter()
                        .any(|p| p.kind == kind && same_server(&p.base_url, url)),
                }
            })
            .collect())
    }

    /// Opens a streaming chat on a provider. The stream ends (and the HTTP connection closes)
    /// when it is dropped, which is how a generation is stopped.
    pub async fn open_chat(&self, id: &str, request: &ChatRequest) -> Result<ChatStream, AppError> {
        let record = self.get(id).await?;
        if !record.enabled {
            return Err(AppError::new(
                ErrorCode::InvalidInput,
                "The provider is disabled",
            ));
        }
        let api_key = self.api_key(&record).await?.unwrap_or_default();
        let endpoint = Endpoint {
            base_url: record.base_url,
            api_key,
        };
        ChatStream::open(&self.inner.http, &endpoint, request)
            .await
            .map_err(AppError::from)
    }
}

/// Whether two addresses name the same local server (`localhost` and `127.0.0.1` are alike).
fn same_server(a: &str, b: &str) -> bool {
    let norm = |s: &str| s.replace("localhost", "127.0.0.1");
    norm(a) == norm(b)
}

#[cfg(test)]
mod tests;
