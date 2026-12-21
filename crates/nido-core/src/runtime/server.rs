//! llama-server process management (SPEC §4.6).

use std::collections::VecDeque;
use std::ffi::OsString;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, Signal, System, UpdateKind};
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

// llama.cpp b13263 opens files with _wfopen on Windows. Extended-length paths let it
// open deep paths without requiring a system-wide long-path setting or a sidecar manifest.
fn server_path(path: &std::path::Path) -> String {
    #[cfg(windows)]
    if let Ok(absolute) = path.canonicalize() {
        use std::os::windows::ffi::OsStrExt;
        // Lengths are in UTF-16 units (what Win32 counts), not bytes. The absolute form is
        // checked too, since a relative path may cross the limit once resolved.
        if path.as_os_str().encode_wide().count() >= 260
            || absolute.as_os_str().encode_wide().count() >= 264
        {
            return absolute.to_string_lossy().into_owned();
        }
    }
    path.to_string_lossy().into_owned()
}

#[cfg(all(test, windows))]
#[test]
fn long_server_path_is_verbatim_and_preserves_split_name() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("deep".repeat(40)).join("deep".repeat(40));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("model-00001-of-00002.gguf");
    std::fs::write(&path, b"").unwrap();
    let result = server_path(&path);
    assert!(result.starts_with(r"\\?\"));
    assert!(result.ends_with("model-00001-of-00002.gguf"));
    assert_eq!(server_path(tmp.path()), tmp.path().to_string_lossy());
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
            server_path(&spec.model_path),
            "--host".into(),
            "127.0.0.1".into(),
            "--port".into(),
            port.to_string(),
        ];
        if let Some(path) = &spec.mmproj_path {
            args.extend(["--mmproj".into(), server_path(path)]);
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

/// Requests graceful termination where supported, then forces the child to exit.
async fn terminate(child: &mut tokio::process::Child, pid: u32, grace: Duration) -> Option<i32> {
    if let Ok(Some(status)) = child.try_wait() {
        return status.code();
    }

    let pid = Pid::from_u32(pid);
    if let Ok(mut system) = System::new() {
        system.refresh_processes_specifics(
            ProcessesToUpdate::Some(&[pid]),
            true,
            ProcessRefreshKind::nothing(),
        );
        if let Some(process) = system.process(pid) {
            // Windows only supports a forced kill. Signal the owned child handle in that case.
            if process.kill_with(Signal::Term).is_none() {
                let _ = child.kill().await;
                return None;
            }
        }
    }
    match tokio::time::timeout(grace, child.wait()).await {
        Ok(status) => status.ok().and_then(|s| s.code()),
        Err(_) => {
            let _ = child.kill().await;
            None
        }
    }
}

/// Check the executable and individual arguments without splitting paths containing spaces.
fn is_nido_server_command(command: &[OsString]) -> bool {
    let Some(program) = command.first() else {
        return false;
    };
    let program = program.to_string_lossy();
    let name = program.rsplit(['/', '\\']).next().unwrap_or_default();
    name.to_ascii_lowercase().starts_with("llama-server")
        && ["--host", "--no-webui", "--jinja"]
            .iter()
            .all(|flag| command[1..].iter().any(|arg| arg == flag))
}

/// Kills a server left behind by a previous run, after checking its command line.
pub async fn kill_stale_server(pid_file: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(pid_file) else {
        return false;
    };
    let _ = std::fs::remove_file(pid_file);
    let Ok(pid) = text.trim().parse::<u32>() else {
        return false;
    };
    let pid = Pid::from_u32(pid);
    let Ok(mut system) = System::new() else {
        return false;
    };
    let refresh = ProcessRefreshKind::nothing().with_cmd(UpdateKind::Always);
    system.refresh_processes_specifics(ProcessesToUpdate::Some(&[pid]), true, refresh);
    let Some(process) = system.process(pid) else {
        return false;
    };
    if !is_nido_server_command(process.cmd()) {
        return false;
    }
    let started = process.start_time();
    match process.kill_with(Signal::Term) {
        None => return process.kill(),
        Some(false) => return false,
        Some(true) => {}
    }
    tokio::time::sleep(Duration::from_millis(500)).await;
    system.refresh_processes_specifics(ProcessesToUpdate::Some(&[pid]), true, refresh);
    if let Some(process) = system.process(pid) {
        if process.start_time() == started && is_nido_server_command(process.cmd()) {
            // A process that already exited can remain visible as a zombie until reaped.
            let _ = process.kill();
        }
    }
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
            "-m /m/a.gguf --host 127.0.0.1 --port 5555 -c 8192 -ngl auto -fa auto \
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

    #[cfg(unix)]
    #[tokio::test]
    async fn terminate_forces_a_child_that_ignores_sigterm() {
        let mut child = Command::new("sh")
            .args(["-c", "trap '' TERM; echo ready; exec sleep 30"])
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let pid = child.id().unwrap();
        let mut stdout = BufReader::new(child.stdout.take().unwrap());
        let mut ready = String::new();
        stdout.read_line(&mut ready).await.unwrap();
        assert_eq!(ready.trim(), "ready");

        let grace = Duration::from_millis(50);
        let start = tokio::time::Instant::now();
        assert_eq!(terminate(&mut child, pid, grace).await, None);
        assert!(start.elapsed() >= grace);
        assert!(child.try_wait().unwrap().is_some());
    }

    #[test]
    fn only_nido_started_servers_count_as_stale() {
        let launcher = ProcessLauncher::new(PathBuf::from("/x/llama-server"), None);
        let spec = LaunchSpec {
            model_path: PathBuf::from("/m/a.gguf"),
            mmproj_path: None,
            load_options: LoadOptions::default(),
        };
        let mut ours = vec!["/Applications/Nido.app/Contents/MacOS/llama-server".into()];
        ours.extend(launcher.args(&spec, 5555).into_iter().map(OsString::from));
        assert!(is_nido_server_command(&ours));
        assert!(!is_nido_server_command(&[
            "/opt/homebrew/bin/llama-server".into(),
            "--port".into()
        ]));
        assert!(!is_nido_server_command(&[
            "/usr/bin/vim".into(),
            "--host".into(),
            "--no-webui".into(),
            "--jinja".into()
        ]));
        assert!(!is_nido_server_command(&[]));
        assert!(is_nido_server_command(&[
            r"C:\Program Files\Nido\llama-server.exe".into(),
            "--host".into(),
            "--jinja".into(),
            "--no-webui".into()
        ]));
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
    fn args_use_the_server_path_for_model_and_mmproj() {
        let launcher = ProcessLauncher::new(PathBuf::from("/x/llama-server"), None);
        let spec = LaunchSpec {
            model_path: PathBuf::from("/models/m-00001-of-00002.gguf"),
            mmproj_path: Some(PathBuf::from("/models/mmproj.gguf")),
            load_options: LoadOptions::default(),
        };
        let args = launcher.args(&spec, 8080);
        assert!(args.contains(&server_path(&spec.model_path)));
        assert!(args.contains(&server_path(spec.mmproj_path.as_ref().unwrap())));
    }

    #[test]
    fn free_port_is_usable() {
        assert!(free_port().unwrap() > 0);
    }
}
