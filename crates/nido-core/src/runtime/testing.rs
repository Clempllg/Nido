//! A fake llama-server for tests: an in-process HTTP server speaking just enough of the
//! llama-server API (`/health`, `/v1/chat/completions` with SSE) plus failure injection.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, watch, Notify};
use tokio::task::JoinSet;

use super::server::{BoxFuture, Endpoint, LaunchSpec, ServerHandle, ServerLauncher, StderrRing};
use super::RuntimeError;

/// Behaviour shared by every server the launcher starts.
pub struct FakeScript {
    /// Tokens streamed as answer content.
    pub tokens: Mutex<Vec<String>>,
    /// Reasoning tokens streamed first.
    pub reasoning: Mutex<Vec<String>>,
    /// Delay between tokens.
    pub token_delay: Mutex<Duration>,
    /// After streaming all tokens, keep the connection open forever.
    pub hang_after_tokens: Mutex<bool>,
    /// Delay before `/health` answers 200.
    pub health_delay: Mutex<Duration>,
    /// Number of upcoming launches that exit immediately with an error on stderr.
    pub fail_next_launches: AtomicUsize,
    /// Stderr line printed by failing launches.
    pub fail_stderr: Mutex<String>,
    /// Whether the local model accepts images.
    pub vision: AtomicBool,
    /// JSON bodies of received completion requests.
    pub requests: Mutex<Vec<Value>>,
    /// Number of streams the client abandoned.
    pub disconnects: AtomicUsize,
    /// Specs of every launch, in order.
    pub launches: Mutex<Vec<LaunchSpec>>,
    /// Signals the current server to die abruptly.
    pub crash: Notify,
    /// Number of servers currently running.
    pub alive: AtomicUsize,
}

impl Default for FakeScript {
    fn default() -> Self {
        Self {
            tokens: Mutex::new(vec!["Hello".into(), " world".into()]),
            reasoning: Mutex::new(vec![]),
            token_delay: Mutex::new(Duration::from_millis(1)),
            hang_after_tokens: Mutex::new(false),
            health_delay: Mutex::new(Duration::ZERO),
            fail_next_launches: AtomicUsize::new(0),
            fail_stderr: Mutex::new("fatal: model load failed".into()),
            vision: AtomicBool::new(false),
            requests: Mutex::new(vec![]),
            disconnects: AtomicUsize::new(0),
            launches: Mutex::new(vec![]),
            crash: Notify::new(),
            alive: AtomicUsize::new(0),
        }
    }
}

/// Launcher starting in-process fake servers.
#[derive(Clone, Default)]
pub struct FakeLauncher {
    /// Script and recorded traffic.
    pub script: Arc<FakeScript>,
}

impl ServerLauncher for FakeLauncher {
    fn launch(&self, spec: LaunchSpec) -> BoxFuture<'_, Result<ServerHandle, RuntimeError>> {
        let script = Arc::clone(&self.script);
        Box::pin(async move {
            script.launches.lock().unwrap().push(spec);
            let stderr = StderrRing::default();
            let (stop_tx, mut stop_rx) = mpsc::unbounded_channel::<Duration>();
            let (exit_tx, exit_rx) = watch::channel(None);
            let api_key = "test-key".to_string();
            let failing = loop {
                let n = script.fail_next_launches.load(Ordering::SeqCst);
                if n == 0 {
                    break false;
                }
                if script
                    .fail_next_launches
                    .compare_exchange(n, n - 1, Ordering::SeqCst, Ordering::SeqCst)
                    .is_ok()
                {
                    break true;
                }
            };
            if failing {
                stderr.push(script.fail_stderr.lock().unwrap().clone());
                let _ = exit_tx.send(Some(Some(1)));
                return Ok(ServerHandle::new(
                    Endpoint {
                        base_url: "http://127.0.0.1:1".into(),
                        api_key,
                    },
                    None,
                    stderr,
                    stop_tx,
                    exit_rx,
                ));
            }
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            script.alive.fetch_add(1, Ordering::SeqCst);
            let started = tokio::time::Instant::now();
            let key = api_key.clone();
            let s = Arc::clone(&script);
            tokio::spawn(async move {
                let mut conns = JoinSet::new();
                let code = loop {
                    tokio::select! {
                        accepted = listener.accept() => {
                            if let Ok((sock, _)) = accepted {
                                conns.spawn(serve(sock, Arc::clone(&s), key.clone(), started));
                            }
                        }
                        _ = stop_rx.recv() => break Some(0),
                        _ = s.crash.notified() => break Some(139),
                    }
                };
                drop(conns);
                drop(listener);
                s.alive.fetch_sub(1, Ordering::SeqCst);
                let _ = exit_tx.send(Some(code));
            });
            Ok(ServerHandle::new(
                Endpoint {
                    base_url: format!("http://127.0.0.1:{port}"),
                    api_key,
                },
                None,
                stderr,
                stop_tx,
                exit_rx,
            ))
        })
    }
}

async fn read_request(
    sock: &mut TcpStream,
) -> Option<(String, String, Vec<(String, String)>, Vec<u8>)> {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 4096];
    let header_end = loop {
        let n = sock.read(&mut tmp).await.ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos;
        }
    };
    let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let mut lines = head.lines();
    let mut first = lines.next()?.split_whitespace();
    let method = first.next()?.to_string();
    let path = first.next()?.to_string();
    let headers: Vec<(String, String)> = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string()))
        .collect();
    let len: usize = headers
        .iter()
        .find(|(k, _)| k == "content-length")
        .and_then(|(_, v)| v.parse().ok())
        .unwrap_or(0);
    let mut body = buf[header_end + 4..].to_vec();
    while body.len() < len {
        let n = sock.read(&mut tmp).await.ok()?;
        if n == 0 {
            return None;
        }
        body.extend_from_slice(&tmp[..n]);
    }
    Some((method, path, headers, body))
}

async fn serve(
    mut sock: TcpStream,
    script: Arc<FakeScript>,
    key: String,
    started: tokio::time::Instant,
) {
    let Some((method, path, headers, body)) = read_request(&mut sock).await else {
        return;
    };
    if path == "/health" {
        let delay = *script.health_delay.lock().unwrap();
        if started.elapsed() < delay {
            let _ = sock
                .write_all(b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .await;
        } else {
            let b = r#"{"status":"ok"}"#;
            let _ = sock
                .write_all(
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{b}",
                        b.len()
                    )
                    .as_bytes(),
                )
                .await;
        }
        return;
    }
    let authorized = headers
        .iter()
        .any(|(k, v)| k == "authorization" && *v == format!("Bearer {key}"));
    if !authorized {
        let _ = sock
            .write_all(
                b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            )
            .await;
        return;
    }
    if method == "GET" && path == "/props" {
        let properties = json!({"modalities": {"vision": script.vision.load(Ordering::SeqCst)}});
        let body = properties.to_string();
        let _ = sock.write_all(format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()
        ).as_bytes()).await;
        return;
    }
    if method != "POST" || path != "/v1/chat/completions" {
        let _ = sock
            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await;
        return;
    }
    let value: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    let timings_per_token = value["timings_per_token"] == true;
    script.requests.lock().unwrap().push(value);
    if sock
        .write_all(
            b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n",
        )
        .await
        .is_err()
    {
        return;
    }
    let delay = *script.token_delay.lock().unwrap();
    let reasoning = script.reasoning.lock().unwrap().clone();
    let tokens = script.tokens.lock().unwrap().clone();
    let mut events: Vec<Value> =
        vec![json!({"choices":[{"index":0,"delta":{"role":"assistant","content":null}}]})];
    for r in &reasoning {
        events.push(json!({"choices":[{"index":0,"delta":{"reasoning_content": r}}]}));
    }
    for t in &tokens {
        events.push(json!({"choices":[{"index":0,"delta":{"content": t}}]}));
    }
    if timings_per_token {
        for (count, event) in events.iter_mut().enumerate().skip(1) {
            event["timings"] = json!({"predicted_n": count});
        }
    }
    let hang = *script.hang_after_tokens.lock().unwrap();
    for ev in events {
        let line = format!("data: {ev}\n\n");
        if sock.write_all(line.as_bytes()).await.is_err() {
            script.disconnects.fetch_add(1, Ordering::SeqCst);
            return;
        }
        tokio::time::sleep(delay).await;
    }
    if hang {
        // Wait until the client goes away (read returns 0 / error).
        let mut tmp = [0u8; 16];
        loop {
            match sock.read(&mut tmp).await {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
        }
        script.disconnects.fetch_add(1, Ordering::SeqCst);
        return;
    }
    let n = (reasoning.len() + tokens.len()) as u32;
    let last = json!({
        "choices":[{"index":0,"finish_reason":"stop","delta":{}}],
        "timings":{"predicted_n": n, "predicted_per_second": 42.5}
    });
    let _ = sock
        .write_all(format!("data: {last}\n\ndata: [DONE]\n\n").as_bytes())
        .await;
}
