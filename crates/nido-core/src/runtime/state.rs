//! Runtime state and errors (SPEC §4.6).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::error::{AppError, ErrorCode};
use crate::options::LoadOptions;

/// State of the inference server, streamed to the UI.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(
    export,
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum RuntimeState {
    /// No model loaded.
    Idle,
    /// A model is loading.
    Loading {
        /// Model being loaded.
        model_id: String,
        /// Start time (unix ms).
        #[ts(type = "number")]
        started_at_ms: u64,
        /// Estimated load duration, for the progress ring.
        #[ts(type = "number")]
        estimated_ms: u64,
    },
    /// A model is loaded and the server is healthy.
    Ready {
        /// Loaded model.
        model_id: String,
        /// Options the server was started with.
        load_options: LoadOptions,
    },
    /// Loading failed or the server crashed.
    Error {
        /// Model involved, if any.
        model_id: Option<String>,
        /// What happened.
        error: AppError,
    },
}

impl RuntimeState {
    /// The model this state refers to, if any.
    pub fn model_id(&self) -> Option<&str> {
        match self {
            Self::Idle => None,
            Self::Loading { model_id, .. } | Self::Ready { model_id, .. } => Some(model_id),
            Self::Error { model_id, .. } => model_id.as_deref(),
        }
    }
}

/// Errors raised by the runtime.
#[derive(Debug, thiserror::Error)]
pub enum RuntimeError {
    /// The llama-server binary is missing or could not be spawned.
    #[error("cannot start llama-server: {0}")]
    Spawn(String),
    /// The server exited or never became healthy.
    #[error("model failed to load: {0}")]
    LoadFailed(String),
    /// The server reported (or logged) an out-of-memory condition.
    #[error("out of memory: {0}")]
    OutOfMemory(String),
    /// The server process died while serving.
    #[error("llama-server crashed: {0}")]
    Crashed(String),
    /// A newer load request replaced this one.
    #[error("operation superseded")]
    Superseded,
    /// No model is ready.
    #[error("no model is loaded")]
    NotReady,
    /// The generation request failed.
    #[error("generation failed: {0}")]
    Generation(String),
    /// An external provider could not be reached.
    #[error("provider unreachable: {0}")]
    ProviderUnreachable(String),
    /// An external provider rejected the credentials.
    #[error("provider rejected the credentials: {0}")]
    ProviderUnauthorized(String),
}

impl From<RuntimeError> for AppError {
    fn from(err: RuntimeError) -> Self {
        let details = err.to_string();
        let (code, message) = match &err {
            RuntimeError::Spawn(_) | RuntimeError::LoadFailed(_) => {
                (ErrorCode::ModelLoadFailed, "Model failed to load")
            }
            RuntimeError::OutOfMemory(_) => (ErrorCode::OutOfMemory, "Not enough memory"),
            RuntimeError::Crashed(_) => (ErrorCode::RuntimeCrashed, "The inference server crashed"),
            RuntimeError::Superseded => (ErrorCode::Cancelled, "Superseded by a newer request"),
            RuntimeError::NotReady => (ErrorCode::ModelLoadFailed, "No model is loaded"),
            RuntimeError::Generation(_) => (ErrorCode::GenerationFailed, "Generation failed"),
            RuntimeError::ProviderUnreachable(_) => (
                ErrorCode::ProviderUnreachable,
                "The provider is unreachable",
            ),
            RuntimeError::ProviderUnauthorized(_) => (
                ErrorCode::ProviderUnauthorized,
                "The provider rejected the credentials",
            ),
        };
        AppError::new(code, message).with_details(details)
    }
}

/// True when llama-server output indicates an out-of-memory failure.
pub fn looks_like_oom(text: &str) -> bool {
    let t = text.to_ascii_lowercase();
    [
        "out of memory",
        "failed to allocate",
        "insufficient memory",
        "outofmemory",
        "unable to allocate",
        "cannot allocate memory",
        "ggml_backend_metal_buffer_type_alloc_buffer",
    ]
    .iter()
    .any(|p| t.contains(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_oom_lines() {
        assert!(looks_like_oom(
            "ggml_metal_graph_compute: command buffer 0 failed with status 5 (error: Insufficient Memory)"
        ));
        assert!(looks_like_oom(
            "llama_kv_cache: failed to allocate buffer for kv cache"
        ));
        assert!(!looks_like_oom("srv  load_model: loaded"));
    }

    #[test]
    fn state_serializes_with_kind() {
        let json = serde_json::to_value(RuntimeState::Loading {
            model_id: "a/b:Q4".into(),
            started_at_ms: 1,
            estimated_ms: 2,
        })
        .unwrap();
        assert_eq!(json["kind"], "loading");
        assert_eq!(json["modelId"], "a/b:Q4");
    }

    #[test]
    fn errors_map_to_codes() {
        assert_eq!(
            AppError::from(RuntimeError::OutOfMemory("x".into())).code,
            ErrorCode::OutOfMemory
        );
        assert_eq!(
            AppError::from(RuntimeError::Crashed("x".into())).code,
            ErrorCode::RuntimeCrashed
        );
    }
}
