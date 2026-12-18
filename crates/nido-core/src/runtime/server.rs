//! llama-server process management (SPEC §4.6).

use std::collections::VecDeque;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::{mpsc, watch};

use super::RuntimeError;
use crate::ids::random_hex;
use crate::options::LoadOptions;

/// Number of stderr lines kept for diagnostics.
pub const STDERR_LINES: usize = 200;

/// A boxed future, so launchers can be trait objects without extra dependencies.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Where a running server listens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoint {
    /// `http://127.0.0.1:<port>`.
    pub base_url: String,
    /// Per-launch API key.
    pub api_key: String,
}

/// What to start.
#[derive(Debug, Clone)]
pub struct LaunchSpec {
    /// First part of the GGUF.
    pub model_path: PathBuf,
    /// Optional local multimodal projector.
    pub mmproj_path: Option<PathBuf>,
    /// Load options.
    pub load_options: LoadOptions,
}

/// Ring buffer of the last stderr lines.
#[derive(Debug, Clone, Default)]
pub struct StderrRing(Arc<Mutex<VecDeque<String>>>);

impl StderrRing {
    /// Appends a line, dropping the oldest beyond [`STDERR_LINES`].
    pub fn push(&self, line: String) {
        if let Ok(mut q) = self.0.lock() {
            if q.len() == STDERR_LINES {
                q.pop_front();
            }
            q.push_back(line);
        }
    }

    /// Snapshot of the kept lines.
    pub fn lines(&self) -> Vec<String> {
        self.0
            .lock()
            .map(|q| q.iter().cloned().collect())
            .unwrap_or_default()
    }

    /// The last `n` lines joined with newlines.
    pub fn tail(&self, n: usize) -> String {
        let lines = self.lines();
        lines[lines.len().saturating_sub(n)..].join("\n")
    }
}

/// Handle of a started server, whatever launched it.
#[derive(Debug)]
pub struct ServerHandle {
    /// Where it listens.
    pub endpoint: Endpoint,
    /// OS process id, when it is a real process.
    pub pid: Option<u32>,
    /// Captured stderr.
    pub stderr: StderrRing,
    stop_tx: mpsc::UnboundedSender<Duration>,
    exited: watch::Receiver<Option<Option<i32>>>,
}

impl ServerHandle {
    /// Builds a handle from its parts. `exited` holds `Some(code)` once the server is gone.
    pub fn new(
        endpoint: Endpoint,
        pid: Option<u32>,
        stderr: StderrRing,
        stop_tx: mpsc::UnboundedSender<Duration>,
        exited: watch::Receiver<Option<Option<i32>>>,
    ) -> Self {
        Self {
            endpoint,
            pid,
            stderr,
            stop_tx,
            exited,
        }
    }

    /// True once the process has exited.
    pub fn has_exited(&self) -> bool {
        self.exited.borrow().is_some()
    }

    /// Resolves when the process exits, with its exit code (if any).
    pub async fn wait_exit(&self) -> Option<i32> {
        let mut rx = self.exited.clone();
        loop {
            if let Some(code) = *rx.borrow_and_update() {
                return code;
            }
            if rx.changed().await.is_err() {
                return None;
            }
        }
    }

    /// Asks the server to stop (SIGTERM), forcing it (SIGKILL) after `grace`.
    pub async fn stop(&self, grace: Duration) {
        let _ = self.stop_tx.send(grace);
        let _ = self.wait_exit().await;
    }
}

/// Starts servers. The real implementation spawns `llama-server`; tests provide a fake.
pub trait ServerLauncher: Send + Sync {
    /// Starts a server for `spec`. Returns before the server is healthy.
    fn launch(&self, spec: LaunchSpec) -> BoxFuture<'_, Result<ServerHandle, RuntimeError>>;
}

/// Launches the bundled `llama-server` binary.
#[derive(Debug, Clone)]
pub struct ProcessLauncher {
    binary: PathBuf,
    performance_cores: Option<u32>,
    pid_file: Option<PathBuf>,
}

impl ProcessLauncher {
    /// `binary` is the sidecar path provided by the Tauri layer.
    pub fn new(binary: PathBuf, performance_cores: Option<u32>) -> Self {
        Self {
            binary,
            performance_cores,
            pid_file: None,
        }
    }

    /// Records the server pid in `path` so a stale server can be killed on the next launch.
    pub fn with_pid_file(mut self, path: PathBuf) -> Self {
        self.pid_file = Some(path);
        self
    }

    /// Command-line arguments (SPEC §4.6; flags verified with `llama-server --help`).
    ///
    /// The API key is not part of the arguments (they are visible in `ps`): it is handed to the
    /// child through the `LLAMA_API_KEY` environment variable.
    pub fn args(&self, spec: &LaunchSpec, port: u16) -> Vec<String> {
        let mut args = vec![
            "-m".to_string(),
            spec.model_path.to_string_lossy().into_owned(),
            "--host".into(),
            "127.0.0.1".into(),
            "--port".into(),
            port.to_string(),
        ];
        if let Some(path) = &spec.mmproj_path {
            args.extend(["--mmproj".into(), path.to_string_lossy().into_owned()]);
        }
        args.extend(spec.load_options.to_args(self.performance_cores));
        args.push("--jinja".into());
        args.push("--no-webui".into());
        args
    }
}

/// True when llama-server's output says it could not bind its port (another process took the
/// port between [`free_port`] and the server start).
pub fn looks_like_bind_failure(text: &str) -> bool {
    let t = text.to_ascii_lowercase();
    ["couldn't bind", "failed to bind", "address already in use"]
        .iter()
        .any(|p| t.contains(p))
}

/// Reserves a free port on the loopback interface.
pub fn free_port() -> std::io::Result<u16> {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0))?;
    Ok(listener.local_addr()?.port())
}

impl ServerLauncher for ProcessLauncher {
    fn launch(&self, spec: LaunchSpec) -> BoxFuture<'_, Result<ServerHandle, RuntimeError>> {
        Box::pin(async move {
            let meta = std::fs::metadata(&self.binary)
                .map_err(|e| RuntimeError::Spawn(format!("{}: {e}", self.binary.display())))?;
            if meta.len() == 0 {
                return Err(RuntimeError::Spawn(
                    "the llama-server sidecar is not built; run scripts/build-llama-server.sh"
                        .into(),
                ));
            }
            let port = free_port().map_err(|e| RuntimeError::Spawn(e.to_string()))?;
            let api_key = random_hex::<16>();
            let mut child = Command::new(&self.binary)
                .args(self.args(&spec, port))
                .env("LLAMA_API_KEY", &api_key)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::piped())
                .kill_on_drop(true)
                .spawn()
                .map_err(|e| RuntimeError::Spawn(e.to_string()))?;
            let pid = child.id();
            if let (Some(file), Some(pid)) = (&self.pid_file, pid) {
                let _ = std::fs::write(file, pid.to_string());
            }
            let stderr = StderrRing::default();
            if let Some(pipe) = child.stderr.take() {
                let ring = stderr.clone();
                tokio::spawn(async move {
                    let mut lines = BufReader::new(pipe).lines();
                    while let Ok(Some(line)) = lines.next_line().await {
                        tracing::debug!(target: "llama_server", "{line}");
                        ring.push(line);
                    }
                });
            }
            let (stop_tx, mut stop_rx) = mpsc::unbounded_channel::<Duration>();
            let (exit_tx, exit_rx) = watch::channel(None);
            let pid_file = self.pid_file.clone();
            tokio::spawn(async move {
                let code = tokio::select! {
                    status = child.wait() => status.ok().and_then(|s| s.code()),
                    grace = stop_rx.recv() => {
                        if let (Some(grace), Some(pid)) = (grace, pid) {
                            terminate(&mut child, pid, grace).await
                        } else {
                            let _ = child.kill().await;
                            None
                        }
                    }
                };
                if let Some(file) = pid_file {
                    let _ = std::fs::remove_file(file);
                }
                let _ = exit_tx.send(Some(code));
            });
            Ok(ServerHandle::new(
                Endpoint {
                    base_url: format!("http://127.0.0.1:{port}"),
                    api_key,
                },
                pid,
                stderr,
                stop_tx,
                exit_rx,
            ))
        })
    }
}

/// SIGTERM, then SIGKILL after `grace`. Uses `/bin/kill` to avoid `unsafe` libc calls.
async fn terminate(child: &mut tokio::process::Child, pid: u32, grace: Duration) -> Option<i32> {
    let _ = Command::new("/bin/kill")
        .args(["-TERM", &pid.to_string()])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .await;
    match tokio::time::timeout(grace, child.wait()).await {
        Ok(status) => status.ok().and_then(|s| s.code()),
        Err(_) => {
            let _ = child.kill().await;
            None
        }
    }
}

/// True when a process command line is a `llama-server` started by [`ProcessLauncher`]. A pid
/// recorded in the pid file may have been reused, possibly by a `llama-server` the user runs
/// themselves, which must be left alone: only Nido's flags identify ours.
fn is_nido_server_command(command: &str) -> bool {
    let mut words = command.split_whitespace();
    let program = words.next().unwrap_or_default();
    let is_llama = program
        .rsplit('/')
        .next()
        .is_some_and(|n| n.starts_with("llama-server"));
    let args: Vec<&str> = words.collect();
    is_llama
        && ["--host", "--no-webui", "--jinja"]
            .iter()
            .all(|flag| args.contains(flag))
}

/// Kills a `llama-server` left behind by a previous run (recorded in `pid_file`).
/// Returns true when a process was killed.
pub async fn kill_stale_server(pid_file: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(pid_file) else {
        return false;
    };
    let _ = std::fs::remove_file(pid_file);
    let Ok(pid) = text.trim().parse::<u32>() else {
        return false;
    };
    // Make sure the pid still belongs to a llama-server before killing it.
    let Ok(out) = Command::new("/bin/ps")
        .args(["-p", &pid.to_string(), "-o", "command="])
        .output()
        .await
    else {
        return false;
    };
    if !is_nido_server_command(&String::from_utf8_lossy(&out.stdout)) {
        return false;
    }
    let _ = Command::new("/bin/kill")
        .args(["-TERM", &pid.to_string()])
        .status()
        .await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let _ = Command::new("/bin/kill")
        .args(["-KILL", &pid.to_string()])
        .stderr(Stdio::null())
        .status()
        .await;
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_the_documented_command_line() {
        let launcher = ProcessLauncher::new(PathBuf::from("/x/llama-server"), Some(6));
        let spec = LaunchSpec {
            model_path: PathBuf::from("/m/a.gguf"),
            mmproj_path: None,
            load_options: LoadOptions::default(),
        };
        let args = launcher.args(&spec, 5555);
        assert_eq!(
            args.join(" "),
            "-m /m/a.gguf --host 127.0.0.1 --port 5555 -c 8192 -ngl all -fa auto \
             -t 6 --jinja --no-webui"
        );
    }

    #[test]
    fn adds_the_projector_as_a_single_path_argument() {
        let launcher = ProcessLauncher::new(PathBuf::from("/x/llama-server"), None);
        let spec = LaunchSpec {
            model_path: "/m/a.gguf".into(),
            mmproj_path: Some("/m/a model.mmproj.gguf".into()),
            load_options: LoadOptions::default(),
        };
        let args = launcher.args(&spec, 5555);
        assert!(args
            .windows(2)
            .any(|pair| pair == ["--mmproj", "/m/a model.mmproj.gguf"]));
    }

    #[test]
    fn stderr_ring_keeps_the_last_lines() {
        let ring = StderrRing::default();
        for i in 0..(STDERR_LINES + 5) {
            ring.push(format!("l{i}"));
        }
        let lines = ring.lines();
        assert_eq!(lines.len(), STDERR_LINES);
        assert_eq!(lines[0], "l5");
        assert_eq!(
            ring.tail(2),
            format!("l{}\nl{}", STDERR_LINES + 3, STDERR_LINES + 4)
        );
    }

    #[tokio::test]
    async fn missing_sidecar_is_a_clear_error() {
        let launcher = ProcessLauncher::new(PathBuf::from("/nonexistent/llama-server"), None);
        let spec = LaunchSpec {
            model_path: PathBuf::from("/m/a.gguf"),
            mmproj_path: None,
            load_options: LoadOptions::default(),
        };
        assert!(matches!(
            launcher.launch(spec).await,
            Err(RuntimeError::Spawn(_))
        ));
    }

    #[test]
    fn only_nido_started_servers_count_as_stale() {
        let launcher = ProcessLauncher::new(PathBuf::from("/x/llama-server"), None);
        let spec = LaunchSpec {
            model_path: PathBuf::from("/m/a.gguf"),
            mmproj_path: None,
            load_options: LoadOptions::default(),
        };
        let ours = format!(
            "/Applications/Nido.app/Contents/MacOS/llama-server {}",
            launcher.args(&spec, 5555).join(" ")
        );
        assert!(is_nido_server_command(&ours));
        assert!(!is_nido_server_command(
            "/opt/homebrew/bin/llama-server -m x.gguf --port 8080"
        ));
        assert!(!is_nido_server_command(
            "/usr/bin/vim --host --no-webui --jinja"
        ));
        assert!(!is_nido_server_command(""));
    }

    #[test]
    fn the_api_key_is_not_in_the_arguments() {
        let launcher = ProcessLauncher::new(PathBuf::from("/x/llama-server"), None);
        let spec = LaunchSpec {
            model_path: PathBuf::from("/m/a.gguf"),
            mmproj_path: None,
            load_options: LoadOptions::default(),
        };
        assert!(!launcher
            .args(&spec, 5555)
            .iter()
            .any(|a| a.contains("api-key")));
    }

    #[test]
    fn detects_bind_failures() {
        assert!(looks_like_bind_failure(
            "srv  main: couldn't bind HTTP server socket"
        ));
        assert!(looks_like_bind_failure("bind: Address already in use"));
        assert!(!looks_like_bind_failure("fatal: model load failed"));
    }

    #[test]
    fn free_port_is_usable() {
        assert!(free_port().unwrap() > 0);
    }
}
