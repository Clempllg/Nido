//! llama-server management (SPEC §4.6): spawn, health, load, unload, switch, crash handling.
//!
//! - One model is loaded at a time. A new [`Runtime::load_model`] stops the current server
//!   (SIGTERM, SIGKILL after 5 s), spawns the new one and polls `/health` until it answers.
//! - **Latest wins:** every load/unload takes a token; a superseded load aborts silently
//!   (its server is killed and it returns [`RuntimeError::Superseded`]).
//! - **Fallback:** when a load fails, the previously loaded model is restarted and the error
//!   is returned to the caller.
//! - A monitor task turns an unexpected server exit into [`RuntimeState::Error`] with
//!   `RuntimeCrashed` (or `OutOfMemory` when stderr says so).

mod chat;
mod server;
mod sse;
mod state;
#[cfg(test)]
pub(crate) mod testing;

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tokio::sync::watch;

pub use chat::{ChatMessage, ChatRequest, ChatStream, StreamItem};
pub use server::{
    free_port, kill_stale_server, looks_like_bind_failure, BoxFuture, Endpoint, LaunchSpec,
    ProcessLauncher, ServerHandle, ServerLauncher, StderrRing, STDERR_LINES,
};
pub use sse::{parse_payload, ChunkInfo, Payload, SseParser, Timings};
pub use state::{looks_like_oom, RuntimeError, RuntimeState};

use crate::ids::now_ms;
use crate::options::LoadOptions;

/// Tunables; tests shorten the delays.
#[derive(Debug, Clone)]
pub struct RuntimeConfig {
    /// Interval between `/health` polls.
    pub health_interval: Duration,
    /// Give up waiting for `/health` after this long.
    pub health_timeout: Duration,
    /// SIGTERM to SIGKILL delay.
    pub stop_grace: Duration,
    /// Assumed disk read speed (bytes/s) until a load has been measured.
    pub default_read_bytes_per_second: u64,
}

impl Default for RuntimeConfig {
    fn default() -> Self {
        Self {
            health_interval: Duration::from_millis(250),
            health_timeout: Duration::from_secs(120),
            stop_grace: Duration::from_secs(5),
            default_read_bytes_per_second: 1_500_000_000,
        }
    }
}

/// Launch attempts after a port bind failure.
const MAX_BIND_RETRIES: u32 = 3;

/// A model to load.
#[derive(Debug, Clone)]
pub struct LoadRequest {
    /// `<repo_id>:<quant>`.
    pub model_id: String,
    /// First GGUF part.
    pub model_path: PathBuf,
    /// Optional local multimodal projector.
    pub mmproj_path: Option<PathBuf>,
    /// Total weight bytes (used for the load-time estimate).
    pub weights_bytes: u64,
    /// Load options.
    pub options: LoadOptions,
    /// Effective offload for this launch, while retaining the requested options.
    pub resolved_gpu_layers: Option<crate::options::GpuLayers>,
}

struct Running {
    instance: u64,
    request: LoadRequest,
    handle: Arc<ServerHandle>,
}

struct Inner {
    launcher: Arc<dyn ServerLauncher>,
    config: RuntimeConfig,
    http: reqwest::Client,
    state_tx: watch::Sender<RuntimeState>,
    /// Bumped whenever a server stops or a new load starts: ends in-flight generations.
    epoch_tx: watch::Sender<u64>,
    /// Latest-wins token.
    token: AtomicU64,
    instances: AtomicU64,
    read_rate: AtomicU64,
    running: Mutex<Option<Running>>,
    /// Serializes server start/stop.
    op: tokio::sync::Mutex<()>,
}

/// Manages the llama-server child process. Cheap to clone.
#[derive(Clone)]
pub struct Runtime {
    inner: Arc<Inner>,
}

impl Runtime {
    /// Creates a runtime that starts servers with `launcher`.
    pub fn new(launcher: Arc<dyn ServerLauncher>, config: RuntimeConfig) -> Self {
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
            inner: Arc::new(Inner {
                launcher,
                read_rate: AtomicU64::new(config.default_read_bytes_per_second),
                config,
                http,
                state_tx: watch::channel(RuntimeState::Idle).0,
                epoch_tx: watch::channel(0).0,
                token: AtomicU64::new(0),
                instances: AtomicU64::new(0),
                running: Mutex::new(None),
                op: tokio::sync::Mutex::new(()),
            }),
        }
    }

    /// Current state.
    pub fn state(&self) -> RuntimeState {
        self.inner.state_tx.borrow().clone()
    }

    /// Receiver notified on every state change.
    pub fn subscribe(&self) -> watch::Receiver<RuntimeState> {
        self.inner.state_tx.subscribe()
    }

    /// Receiver whose value changes when the server stops (or a new load begins).
    pub fn epoch(&self) -> watch::Receiver<u64> {
        self.inner.epoch_tx.subscribe()
    }

    /// The model currently loaded or loading.
    pub fn current_model_id(&self) -> Option<String> {
        self.state().model_id().map(str::to_string)
    }

    /// Endpoint of the server when a model is ready.
    pub fn ready_endpoint(&self) -> Option<(String, Endpoint)> {
        let RuntimeState::Ready { model_id, .. } = self.state() else {
            return None;
        };
        let running = self.inner.running.lock().ok()?;
        let r = running
            .as_ref()
            .filter(|r| r.request.model_id == model_id)?;
        Some((model_id, r.handle.endpoint.clone()))
    }

    /// Checks the loaded server's actual vision capability for this model.
    pub(crate) async fn supports_vision(&self, model: &str) -> bool {
        let Some((id, endpoint)) = self.ready_endpoint().filter(|(id, _)| id == model) else {
            return false;
        };
        let request = self
            .inner
            .http
            .get(format!("{}/props", endpoint.base_url))
            .timeout(std::time::Duration::from_secs(3));
        let Ok(response) = request.bearer_auth(&endpoint.api_key).send().await else {
            return false;
        };
        let Ok(response) = response.error_for_status() else {
            return false;
        };
        let Ok(props) = response.json::<serde_json::Value>().await else {
            return false;
        };
        props["modalities"]["vision"].as_bool() == Some(true)
            && self.ready_endpoint().is_some_and(|(current, active)| {
                current == id
                    && active.base_url == endpoint.base_url
                    && active.api_key == endpoint.api_key
            })
    }

    /// Opens a streaming chat completion on the ready server.
    pub async fn chat_stream(&self, request: &ChatRequest) -> Result<ChatStream, RuntimeError> {
        let (_, endpoint) = self.ready_endpoint().ok_or(RuntimeError::NotReady)?;
        ChatStream::open(&self.inner.http, &endpoint, request).await
    }

    /// Opens a chat only if the expected model is still the ready server.
    pub(crate) async fn chat_stream_for_model(
        &self,
        model_id: &str,
        request: &ChatRequest,
    ) -> Result<ChatStream, RuntimeError> {
        let (_, endpoint) = self
            .ready_endpoint()
            .filter(|(loaded, _)| loaded == model_id)
            .ok_or(RuntimeError::NotReady)?;
        ChatStream::open(&self.inner.http, &endpoint, request).await
    }

    /// OS process id of the current server, if any.
    pub fn server_pid(&self) -> Option<u32> {
        self.inner
            .running
            .lock()
            .ok()
            .and_then(|r| r.as_ref().and_then(|r| r.handle.pid))
    }

    /// Last stderr lines of the current server (diagnostics).
    pub fn stderr_tail(&self, lines: usize) -> String {
        self.inner
            .running
            .lock()
            .ok()
            .and_then(|r| r.as_ref().map(|r| r.handle.stderr.tail(lines)))
            .unwrap_or_default()
    }

    fn set_state(&self, state: RuntimeState) {
        self.inner.state_tx.send_replace(state);
    }

    fn bump_epoch(&self) {
        self.inner.epoch_tx.send_modify(|e| *e += 1);
    }

    fn is_current(&self, token: u64) -> bool {
        self.inner.token.load(Ordering::SeqCst) == token
    }

    fn take_running(&self) -> Option<Running> {
        self.inner.running.lock().ok().and_then(|mut r| r.take())
    }

    async fn stop_running(&self) {
        if let Some(running) = self.take_running() {
            running.handle.stop(self.inner.config.stop_grace).await;
        }
    }

    /// Stops the server and goes back to `Idle`.
    pub async fn unload(&self) {
        self.inner.token.fetch_add(1, Ordering::SeqCst);
        self.bump_epoch();
        let _op = self.inner.op.lock().await;
        self.stop_running().await;
        self.set_state(RuntimeState::Idle);
    }

    /// Kills the server without changing state (application exit).
    pub async fn shutdown(&self) {
        self.inner.token.fetch_add(1, Ordering::SeqCst);
        self.bump_epoch();
        self.stop_running().await;
    }

    /// Loads a model, replacing whatever is loaded. See the module docs for semantics.
    pub async fn load_model(&self, request: LoadRequest) -> Result<(), RuntimeError> {
        let token = self.inner.token.fetch_add(1, Ordering::SeqCst) + 1;
        // Cancel in-flight generations right away; the lock below may wait for a stale load.
        self.bump_epoch();
        let _op = self.inner.op.lock().await;
        if !self.is_current(token) {
            return Err(RuntimeError::Superseded);
        }
        let previous = self.take_running().map(|r| (r.request.clone(), r.handle));
        if let Some((_, handle)) = &previous {
            handle.stop(self.inner.config.stop_grace).await;
        }
        let previous = previous.map(|(req, _)| req);
        match self.start(&request, token).await {
            Ok(()) => Ok(()),
            Err(RuntimeError::Superseded) => Err(RuntimeError::Superseded),
            Err(err) => {
                tracing::warn!(model = %request.model_id, error = %err, "model failed to load");
                // Fallback: bring the previous model back and surface the error.
                if let Some(prev) = previous
                    .filter(|p| p.options != request.options || p.model_id != request.model_id)
                {
                    if self.start(&prev, token).await.is_err() && self.is_current(token) {
                        self.set_state(RuntimeState::Error {
                            model_id: Some(request.model_id.clone()),
                            error: err.clone_as_app_error(),
                        });
                    }
                } else if self.is_current(token) {
                    self.set_state(RuntimeState::Error {
                        model_id: Some(request.model_id.clone()),
                        error: err.clone_as_app_error(),
                    });
                }
                Err(err)
            }
        }
    }

    /// Starts one server and waits for it to be healthy. The caller holds the op lock.
    async fn start(&self, request: &LoadRequest, token: u64) -> Result<(), RuntimeError> {
        let started = Instant::now();
        tracing::info!(model = %request.model_id, "loading model");
        let rate = self.inner.read_rate.load(Ordering::Relaxed).max(1);
        let estimated_ms = (request.weights_bytes.saturating_mul(1000) / rate).max(1500);
        self.set_state(RuntimeState::Loading {
            model_id: request.model_id.clone(),
            started_at_ms: u64::try_from(now_ms()).unwrap_or(0),
            estimated_ms,
        });
        let mut attempt = 0;
        let (handle, instance) = 'launch: loop {
            let handle = Arc::new(
                self.inner
                    .launcher
                    .launch(LaunchSpec {
                        model_path: request.model_path.clone(),
                        mmproj_path: request.mmproj_path.clone(),
                        load_options: {
                            let mut options = request.options.clone();
                            if let Some(layers) = request.resolved_gpu_layers {
                                options.gpu_layers = layers;
                            }
                            options
                        },
                    })
                    .await?,
            );
            let instance = self.inner.instances.fetch_add(1, Ordering::SeqCst) + 1;
            if let Ok(mut running) = self.inner.running.lock() {
                *running = Some(Running {
                    instance,
                    request: request.clone(),
                    handle: Arc::clone(&handle),
                });
            }
            let health = format!("{}/health", handle.endpoint.base_url);
            let deadline = Instant::now() + self.inner.config.health_timeout;
            loop {
                if !self.is_current(token) {
                    self.stop_running().await;
                    return Err(RuntimeError::Superseded);
                }
                if handle.has_exited() {
                    let tail = handle.stderr.tail(40);
                    self.take_running();
                    // The port picked by the launcher was taken meanwhile: try another one.
                    if looks_like_bind_failure(&tail) && attempt < MAX_BIND_RETRIES {
                        attempt += 1;
                        tracing::warn!(attempt, "llama-server could not bind its port, retrying");
                        continue 'launch;
                    }
                    return Err(if looks_like_oom(&tail) {
                        RuntimeError::OutOfMemory(last_lines(&tail, 6))
                    } else {
                        RuntimeError::LoadFailed(format!(
                            "llama-server exited during load: {}",
                            last_lines(&tail, 6)
                        ))
                    });
                }
                let healthy = self
                    .inner
                    .http
                    .get(&health)
                    .timeout(Duration::from_secs(2))
                    .send()
                    .await
                    .map(|r| r.status().as_u16() == 200)
                    .unwrap_or(false);
                if healthy {
                    break 'launch (handle, instance);
                }
                if Instant::now() >= deadline {
                    self.stop_running().await;
                    return Err(RuntimeError::LoadFailed(
                        "timed out waiting for llama-server to become healthy".into(),
                    ));
                }
                tokio::time::sleep(self.inner.config.health_interval).await;
            }
        };
        if !self.is_current(token) {
            self.stop_running().await;
            return Err(RuntimeError::Superseded);
        }
        let elapsed = started.elapsed().as_secs_f64().max(0.05);
        // Remember the measured speed (bytes/s) for the next estimate; ignore tiny test models.
        if request.weights_bytes > 50_000_000 {
            self.inner.read_rate.store(
                (request.weights_bytes as f64 / elapsed) as u64,
                Ordering::Relaxed,
            );
        }
        tracing::info!(
            model = %request.model_id,
            elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
            "model ready"
        );
        self.set_state(RuntimeState::Ready {
            model_id: request.model_id.clone(),
            load_options: request.options.clone(),
        });
        self.monitor(instance, request.model_id.clone(), handle);
        Ok(())
    }

    /// Watches a ready server and reports an unexpected exit as a crash.
    fn monitor(&self, instance: u64, model_id: String, handle: Arc<ServerHandle>) {
        let this = self.clone();
        tokio::spawn(async move {
            let code = handle.wait_exit().await;
            let still_current = this
                .inner
                .running
                .lock()
                .map(|r| r.as_ref().is_some_and(|r| r.instance == instance))
                .unwrap_or(false);
            if !still_current {
                return; // stopped on purpose
            }
            this.take_running();
            this.bump_epoch();
            let tail = handle.stderr.tail(40);
            let err = if looks_like_oom(&tail) {
                RuntimeError::OutOfMemory(last_lines(&tail, 6))
            } else {
                RuntimeError::Crashed(format!("exit code {code:?}: {}", last_lines(&tail, 6)))
            };
            tracing::error!(model = %model_id, error = %err, "llama-server stopped unexpectedly");
            this.set_state(RuntimeState::Error {
                model_id: Some(model_id),
                error: err.clone_as_app_error(),
            });
        });
    }
}

fn last_lines(text: &str, n: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

impl RuntimeError {
    fn clone_as_app_error(&self) -> crate::error::AppError {
        crate::error::AppError::from(match self {
            Self::Spawn(s) => Self::Spawn(s.clone()),
            Self::LoadFailed(s) => Self::LoadFailed(s.clone()),
            Self::OutOfMemory(s) => Self::OutOfMemory(s.clone()),
            Self::Crashed(s) => Self::Crashed(s.clone()),
            Self::Superseded => Self::Superseded,
            Self::NotReady => Self::NotReady,
            Self::Generation(s) => Self::Generation(s.clone()),
            Self::ProviderUnreachable(s) => Self::ProviderUnreachable(s.clone()),
            Self::ProviderUnauthorized(s) => Self::ProviderUnauthorized(s.clone()),
        })
    }
}

#[cfg(test)]
mod tests;
