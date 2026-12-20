//! Download manager tests against a tiny local HTTP server that supports `Range`, can drop
//! connections mid-body, ignore `Range`, redirect and throttle.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use super::*;
use crate::catalog::GgufFile;
use crate::error::ErrorCode;
use crate::gguf::test_util::{GgufBuilder, V};
use crate::models::{DiskSpace, ModelsService};

#[derive(Debug, Clone, Default)]
struct Recorded {
    path: String,
    range: Option<String>,
    auth: Option<String>,
    encoding: Option<String>,
}

#[derive(Default)]
struct Behavior {
    ignore_range: bool,
    /// Drop the connection after this many body bytes on the next request that returns a body.
    cut_next_at: Option<usize>,
    chunk_delay: Option<Duration>,
    status: Option<u16>,
    error_code: Option<&'static str>,
    /// Answer the next `/cdn/` request with this status (an expired signed URL), once.
    cdn_status_once: Option<u16>,
    /// Commit announced in `X-Repo-Commit` for `main` and any 40-hex revision.
    commit: Option<String>,
    /// Do not announce `X-Linked-ETag` (non-LFS or unusual server).
    hide_etag: bool,
    /// Announce this size in `X-Linked-Size` instead of the real one.
    announce_size: Option<usize>,
}

const COMMIT: &str = "9217f5db79a29953eb74d5343926648285ec7e67";

struct Server {
    base_url: String,
    behavior: Arc<Mutex<Behavior>>,
    requests: Arc<Mutex<Vec<Recorded>>>,
    files: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    stop: Arc<AtomicBool>,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

impl Server {
    /// `files` maps a repository path (`dir/file.gguf`) to its content.
    async fn start(files: HashMap<String, Vec<u8>>) -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let behavior = Arc::new(Mutex::new(Behavior::default()));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let files = Arc::new(Mutex::new(files));
        let (b, r, s) = (
            Arc::clone(&behavior),
            Arc::clone(&requests),
            Arc::clone(&stop),
        );
        let files_for_loop = Arc::clone(&files);
        let base = format!("http://{addr}");
        // The CDN lives on another host name, hence another origin: no credentials follow.
        let base2 = format!("http://localhost:{}", addr.port());
        tokio::spawn(async move {
            while !s.load(Ordering::SeqCst) {
                let Ok((sock, _)) = listener.accept().await else {
                    break;
                };
                tokio::spawn(handle(
                    sock,
                    Arc::clone(&files_for_loop),
                    Arc::clone(&b),
                    Arc::clone(&r),
                    base2.clone(),
                ));
            }
        });
        Server {
            base_url: base,
            behavior,
            requests,
            files,
            stop,
        }
    }

    /// Replaces the content served for `name` (the repository moved on).
    fn replace_file(&self, name: &str, data: Vec<u8>) {
        self.files.lock().unwrap().insert(name.to_string(), data);
    }

    fn set(&self, f: impl FnOnce(&mut Behavior)) {
        f(&mut self.behavior.lock().unwrap());
    }

    fn requests(&self) -> Vec<Recorded> {
        self.requests.lock().unwrap().clone()
    }

    /// Requests that hit the CDN (the byte transfers), not the resolver.
    fn body_requests(&self) -> Vec<Recorded> {
        self.requests()
            .into_iter()
            .filter(|r| r.path.starts_with("/cdn/"))
            .collect()
    }

    /// Requests that hit the resolver.
    fn resolve_requests(&self) -> Vec<Recorded> {
        self.requests()
            .into_iter()
            .filter(|r| r.path.contains("/resolve/"))
            .collect()
    }
}

async fn handle(
    mut sock: TcpStream,
    files: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    behavior: Arc<Mutex<Behavior>>,
    requests: Arc<Mutex<Vec<Recorded>>>,
    base: String,
) {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 2048];
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
        match sock.read(&mut tmp).await {
            Ok(0) | Err(_) => return,
            Ok(n) => buf.extend_from_slice(&tmp[..n]),
        }
    }
    let text = String::from_utf8_lossy(&buf).into_owned();
    let mut lines = text.lines();
    let path = lines
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .unwrap_or("/")
        .to_string();
    let header = |name: &str| {
        text.lines().find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.eq_ignore_ascii_case(name).then(|| v.trim().to_string())
        })
    };
    let range = header("range");
    requests.lock().unwrap().push(Recorded {
        path: path.clone(),
        range: range.clone(),
        auth: header("authorization"),
        encoding: header("accept-encoding"),
    });

    let (status, error_code, ignore_range, chunk_delay, cdn_once, commit, hide_etag, announce) = {
        let mut b = behavior.lock().unwrap();
        let cdn_once = if path.starts_with("/cdn/") {
            b.cdn_status_once.take()
        } else {
            None
        };
        (
            b.status,
            b.error_code,
            b.ignore_range,
            b.chunk_delay,
            cdn_once,
            b.commit.clone().unwrap_or_else(|| COMMIT.to_string()),
            b.hide_etag,
            b.announce_size,
        )
    };
    if let Some(s) = status.or(cdn_once) {
        let extra = error_code.map_or(String::new(), |code| format!("X-Error-Code: {code}\r\n"));
        let _ = sock
            .write_all(
                format!("HTTP/1.1 {s} X\r\n{extra}Content-Length: 0\r\nConnection: close\r\n\r\n")
                    .as_bytes(),
            )
            .await;
        return;
    }
    // Paths look like `/<author>/<repo>/resolve/<revision>/<file>` or `/cdn/<file>`.
    let key = path
        .split_once("/resolve/")
        .and_then(|(_, rest)| rest.split_once('/'))
        .map(|(_, f)| f.to_string())
        .or_else(|| path.strip_prefix("/cdn/").map(str::to_string));
    let data = key
        .as_ref()
        .and_then(|k| files.lock().unwrap().get(k).cloned());
    let Some(data) = data else {
        let _ = sock
            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await;
        return;
    };
    if path.contains("/resolve/") {
        let loc = format!("{base}/cdn/{}", key.unwrap_or_default());
        let etag = if hide_etag {
            String::new()
        } else {
            format!("X-Linked-ETag: \"{}\"\r\n", sha(&data))
        };
        let _ = sock
            .write_all(
                format!(
                    "HTTP/1.1 302 Found\r\nLocation: {loc}\r\nX-Repo-Commit: {commit}\r\nX-Linked-Size: {}\r\n{etag}ratelimit: \"resolvers\";r=2999;t=147\r\nratelimit-policy: \"fixed window\";\"resolvers\";q=3000;w=300\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    announce.unwrap_or(data.len())
                )
                .as_bytes(),
            )
            .await;
        return;
    }
    let total = data.len();
    let start = if ignore_range {
        None
    } else {
        range
            .as_deref()
            .and_then(|r| r.strip_prefix("bytes="))
            .and_then(|r| r.strip_suffix('-'))
            .and_then(|s| s.parse::<usize>().ok())
    };
    let head = match start {
        Some(s) if s >= total => {
            let _ = sock
                .write_all(
                    format!(
                        "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{total}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    )
                    .as_bytes(),
                )
                .await;
            return;
        }
        Some(s) => format!(
            "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {s}-{}/{total}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            total - 1,
            total - s
        ),
        None => format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {total}\r\nConnection: close\r\n\r\n"
        ),
    };
    if sock.write_all(head.as_bytes()).await.is_err() {
        return;
    }
    let cut = behavior.lock().unwrap().cut_next_at.take();
    let body = &data[start.unwrap_or(0)..];
    let mut sent = 0usize;
    for chunk in body.chunks(8192) {
        if let Some(limit) = cut {
            if sent >= limit {
                return; // drop the connection mid-body
            }
        }
        if sock.write_all(chunk).await.is_err() {
            return;
        }
        sent += chunk.len();
        if let Some(d) = chunk_delay {
            tokio::time::sleep(d).await;
        }
    }
    let _ = sock.flush().await;
}

fn gguf_bytes(payload: usize, seed: u8) -> Vec<u8> {
    let mut out = GgufBuilder::new(3)
        .kv("general.architecture", V::Str("llama".into()))
        .kv("llama.block_count", V::U32(4))
        .kv("llama.embedding_length", V::U32(64))
        .kv("llama.attention.head_count", V::U32(4))
        .build();
    out.extend((0..payload).map(|i| (i as u8).wrapping_mul(31).wrapping_add(seed)));
    out
}

fn sha(data: &[u8]) -> String {
    hex_digest(Sha256::digest(data).as_slice())
}

fn hex_digest(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn gguf_file(path: &str, data: &[u8]) -> GgufFile {
    GgufFile {
        path: path.to_string(),
        size: data.len() as u64,
        sha256: Some(sha(data)),
        split: None,
    }
}

fn quant() -> Quant {
    Quant::new("Q4_K_M")
}

struct Fixture {
    manager: DownloadManager,
    db: Arc<Database>,
    models_dir: PathBuf,
    _tmp: tempfile::TempDir,
}

fn test_config() -> DownloadConfig {
    DownloadConfig {
        max_retries: 3,
        retry_delay: Duration::from_millis(10),
        progress_interval: Duration::from_millis(100),
        disk_margin_bytes: 0,
    }
}

fn plenty_of_space() -> DiskSpaceFn {
    Arc::new(|_| {
        Some(DiskSpace {
            free: u64::MAX / 2,
            total: u64::MAX / 2,
        })
    })
}

fn manager_for(
    server: &Server,
    db: Arc<Database>,
    models_dir: &Path,
    concurrency: usize,
    disk: DiskSpaceFn,
    token: Option<&str>,
) -> DownloadManager {
    let hf = HfClient::with_base_url(&server.base_url, token.map(str::to_string)).unwrap();
    DownloadManager::with_config(
        db,
        hf,
        models_dir.to_path_buf(),
        concurrency,
        test_config(),
        disk,
    )
    .unwrap()
}

fn fixture(server: &Server, concurrency: usize) -> Fixture {
    let tmp = tempfile::tempdir().unwrap();
    let models_dir = tmp
        .path()
        .join("deep".repeat(40))
        .join("deep".repeat(40))
        .join("models");
    let db = Arc::new(Database::open(&tmp.path().join("nido.db")).unwrap());
    let manager = manager_for(
        server,
        Arc::clone(&db),
        &models_dir,
        concurrency,
        plenty_of_space(),
        None,
    );
    Fixture {
        manager,
        db,
        models_dir,
        _tmp: tmp,
    }
}

async fn wait_for(
    m: &DownloadManager,
    id: &JobId,
    what: &str,
    pred: impl Fn(&DownloadJob) -> bool,
) -> DownloadJob {
    for _ in 0..2000 {
        if let Some(j) = m.list().into_iter().find(|j| &j.id == id) {
            if pred(&j) {
                return j;
            }
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("timed out waiting for {what}; jobs: {:?}", m.list());
}

async fn wait_state(m: &DownloadManager, id: &JobId, f: fn(&DownloadState) -> bool) -> DownloadJob {
    wait_for(m, id, "state", |j| f(&j.state)).await
}

fn is_completed(s: &DownloadState) -> bool {
    matches!(s, DownloadState::Completed)
}
fn is_failed(s: &DownloadState) -> bool {
    matches!(s, DownloadState::Failed { .. })
}
fn is_paused(s: &DownloadState) -> bool {
    matches!(s, DownloadState::Paused { .. })
}

fn failed_code(job: &DownloadJob) -> ErrorCode {
    match &job.state {
        DownloadState::Failed { error } => error.code,
        other => panic!("expected Failed, got {other:?}"),
    }
}

fn single(data: &[u8]) -> (HashMap<String, Vec<u8>>, Vec<GgufFile>) {
    let name = "m-Q4_K_M.gguf";
    (
        HashMap::from([(name.to_string(), data.to_vec())]),
        vec![gguf_file(name, data)],
    )
}

#[tokio::test]
async fn downloads_verifies_and_installs() {
    let data = gguf_bytes(200_000, 1);
    let (files, entries) = single(&data);
    let server = Server::start(files).await;
    let fx = fixture(&server, 1);
    let id = fx
        .manager
        .start("acme/tiny-GGUF", &quant(), entries)
        .await
        .unwrap();
    wait_state(&fx.manager, &id, is_completed).await;

    let dest = fx.models_dir.join("acme/tiny-GGUF/m-Q4_K_M.gguf");
    assert_eq!(std::fs::read(&dest).unwrap(), data);
    assert!(
        !fx.models_dir.join(INCOMPLETE_DIR).join(&id.0).exists(),
        "temporary files are removed"
    );
    let installed = installed_models_repo::get(&fx.db, "acme/tiny-GGUF:Q4_K_M")
        .unwrap()
        .unwrap();
    assert_eq!(installed.total_bytes, data.len() as u64);
    assert_eq!(installed.display_name, "tiny");
    assert_eq!(installed.metadata.architecture, "llama");
    assert_eq!(Path::new(&installed.files[0].path), dest);
    assert!(installed.available);
    let reqs = server.body_requests();
    assert_eq!(reqs.len(), 1);
    assert_eq!(reqs[0].range, None);
    assert_eq!(reqs[0].path, "/cdn/m-Q4_K_M.gguf");
    assert_eq!(
        server.resolve_requests()[0].path,
        "/acme/tiny-GGUF/resolve/main/m-Q4_K_M.gguf"
    );
}

#[tokio::test]
async fn resumes_with_range_after_connection_drop() {
    let data = gguf_bytes(300_000, 2);
    let (files, entries) = single(&data);
    let server = Server::start(files).await;
    server.set(|b| b.cut_next_at = Some(100_000));
    let fx = fixture(&server, 1);
    let id = fx
        .manager
        .start("acme/tiny-GGUF", &quant(), entries)
        .await
        .unwrap();
    wait_state(&fx.manager, &id, is_completed).await;

    let reqs = server.body_requests();
    assert_eq!(reqs.len(), 2, "{reqs:?}");
    assert!(reqs
        .iter()
        .all(|r| r.encoding.as_deref() == Some("identity")));
    assert_eq!(reqs[0].range, None);
    let range = reqs[1].range.clone().expect("second request uses Range");
    let from: usize = range
        .strip_prefix("bytes=")
        .unwrap()
        .trim_end_matches('-')
        .parse()
        .unwrap();
    assert!((90_000..=110_000).contains(&from), "resumed at {from}");
    let dest = fx.models_dir.join("acme/tiny-GGUF/m-Q4_K_M.gguf");
    let downloaded = std::fs::read(dest).unwrap();
    assert_eq!(sha(&downloaded), sha(&data));
    assert_eq!(downloaded, data, "content is intact");
}

#[tokio::test]
async fn restarts_the_file_when_the_server_ignores_range() {
    let data = gguf_bytes(300_000, 3);
    let (files, entries) = single(&data);
    let server = Server::start(files).await;
    server.set(|b| {
        b.cut_next_at = Some(100_000);
        b.ignore_range = true;
    });
    let fx = fixture(&server, 1);
    let id = fx
        .manager
        .start("acme/tiny-GGUF", &quant(), entries)
        .await
        .unwrap();
    wait_state(&fx.manager, &id, is_completed).await;

    let reqs = server.body_requests();
    assert_eq!(reqs.len(), 2);
    assert!(reqs[1].range.is_some(), "the resume still asks for a range");
    let dest = fx.models_dir.join("acme/tiny-GGUF/m-Q4_K_M.gguf");
    assert_eq!(std::fs::read(dest).unwrap(), data);
}

#[tokio::test]
async fn follows_redirects_and_keeps_range() {
    let data = gguf_bytes(200_000, 4);
    let (files, entries) = single(&data);
    let server = Server::start(files).await;
    server.set(|b| {
        b.cut_next_at = Some(60_000);
    });
    let fx = fixture(&server, 1);
    let id = fx
        .manager
        .start("acme/tiny-GGUF", &quant(), entries)
        .await
        .unwrap();
    wait_state(&fx.manager, &id, is_completed).await;
    let cdn: Vec<_> = server
        .requests()
        .into_iter()
        .filter(|r| r.path.starts_with("/cdn/"))
        .collect();
    assert_eq!(cdn.len(), 2);
    assert!(
        cdn[1].range.is_some(),
        "Range is forwarded through the redirect"
    );
}

#[tokio::test]
async fn checksum_mismatch_fails_and_removes_the_file() {
    let data = gguf_bytes(100_000, 5);
    let (files, mut entries) = single(&data);
    entries[0].sha256 = Some(sha(b"something else"));
    let server = Server::start(files).await;
    // The server announces no checksum, so only the listed (wrong) one is known.
    server.set(|b| b.hide_etag = true);
    let fx = fixture(&server, 1);
    let id = fx
        .manager
        .start("acme/tiny-GGUF", &quant(), entries)
        .await
        .unwrap();
    let job = wait_state(&fx.manager, &id, is_failed).await;
    assert_eq!(failed_code(&job), ErrorCode::ChecksumMismatch);

    let dir = fx.models_dir.join(INCOMPLETE_DIR).join(&id.0);
    let leftovers: Vec<_> = std::fs::read_dir(&dir)
        .map(|d| {
            d.flatten()
                .map(|e| e.file_name())
                .filter(|n| n != "revision.json")
                .collect()
        })
        .unwrap_or_default();
    assert!(
        leftovers.is_empty(),
        "corrupted part removed: {leftovers:?}"
    );
    assert!(!fx.models_dir.join("acme").exists(), "nothing installed");
    assert!(installed_models_repo::list(&fx.db).unwrap().is_empty());
}

#[tokio::test]
async fn corrupted_partial_file_is_caught_on_resume() {
    let data = gguf_bytes(200_000, 6);
    let (files, entries) = single(&data);
    let server = Server::start(files).await;
    let fx = fixture(&server, 1);
    let id = fx
        .manager
        .start("acme/tiny-GGUF", &quant(), entries)
        .await
        .unwrap();
    // Pause immediately, then corrupt whatever was written.
    fx.manager.pause(&id).await.unwrap();
    wait_state(&fx.manager, &id, is_paused).await;
    let part = fx
        .models_dir
        .join(INCOMPLETE_DIR)
        .join(&id.0)
        .join("m-Q4_K_M.gguf.part");
    std::fs::write(&part, vec![0xAAu8; 50_000]).unwrap();

    fx.manager.resume(&id).await.unwrap();
    let job = wait_state(&fx.manager, &id, is_failed).await;
    assert_eq!(failed_code(&job), ErrorCode::ChecksumMismatch);
    assert!(!part.exists());
}

#[tokio::test]
async fn pause_and_resume_keep_the_bytes() {
    let data = gguf_bytes(400_000, 7);
    let (files, entries) = single(&data);
    let server = Server::start(files).await;
    server.set(|b| b.chunk_delay = Some(Duration::from_millis(4)));
    let fx = fixture(&server, 1);
    let id = fx
        .manager
        .start("acme/tiny-GGUF", &quant(), entries)
        .await
        .unwrap();
    wait_for(&fx.manager, &id, "some progress", |j| {
        matches!(&j.state, DownloadState::Downloading { downloaded, .. } if *downloaded > 50_000)
    })
    .await;
    fx.manager.pause(&id).await.unwrap();
    let paused = wait_state(&fx.manager, &id, is_paused).await;
    let DownloadState::Paused { downloaded, total } = paused.state else {
        unreachable!()
    };
    assert!(downloaded > 0 && downloaded < total);
    assert_eq!(total, data.len() as u64);
    let part = fx
        .models_dir
        .join(INCOMPLETE_DIR)
        .join(&id.0)
        .join("m-Q4_K_M.gguf.part");
    assert_eq!(std::fs::metadata(&part).unwrap().len(), downloaded);

    server.set(|b| b.chunk_delay = None);
    fx.manager.resume(&id).await.unwrap();
    wait_state(&fx.manager, &id, is_completed).await;
    let reqs = server.body_requests();
    assert_eq!(reqs.len(), 2);
    assert_eq!(
        reqs[1].range.as_deref(),
        Some(format!("bytes={downloaded}-").as_str())
    );
    let dest = fx.models_dir.join("acme/tiny-GGUF/m-Q4_K_M.gguf");
    assert_eq!(std::fs::read(dest).unwrap(), data);
}

#[tokio::test]
async fn resumes_after_app_restart_from_persisted_state() {
    let data = gguf_bytes(400_000, 8);
    let (files, entries) = single(&data);
    let server = Server::start(files).await;
    server.set(|b| b.chunk_delay = Some(Duration::from_millis(4)));
    let tmp = tempfile::tempdir().unwrap();
    let models_dir = tmp.path().join("models");
    let db_path = tmp.path().join("nido.db");

    // First "run" of the app: start, then pause part-way.
    let id = {
        let db = Arc::new(Database::open(&db_path).unwrap());
        let m = manager_for(&server, db, &models_dir, 1, plenty_of_space(), None);
        let id = m.start("acme/tiny-GGUF", &quant(), entries).await.unwrap();
        wait_for(&m, &id, "progress", |j| {
            matches!(&j.state, DownloadState::Downloading { downloaded, .. } if *downloaded > 50_000)
        })
        .await;
        m.pause(&id).await.unwrap();
        wait_state(&m, &id, is_paused).await;
        id
    };

    // Second run: a fresh manager and database connection on the same files.
    server.set(|b| b.chunk_delay = None);
    let db = Arc::new(Database::open(&db_path).unwrap());
    let m = manager_for(&server, db, &models_dir, 1, plenty_of_space(), None);
    assert!(m.list().is_empty());
    m.restore().await.unwrap();
    let restored = m.list();
    assert_eq!(restored.len(), 1);
    let DownloadState::Paused { downloaded, .. } = restored[0].state else {
        panic!("restored job must be paused: {:?}", restored[0].state)
    };
    assert!(downloaded > 0);
    // Nothing downloads on its own.
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(is_paused(&m.list()[0].state));

    m.resume(&id).await.unwrap();
    wait_state(&m, &id, is_completed).await;
    let last = server.body_requests().pop().unwrap();
    assert_eq!(
        last.range.as_deref(),
        Some(format!("bytes={downloaded}-").as_str())
    );
    assert_eq!(
        std::fs::read(models_dir.join("acme/tiny-GGUF/m-Q4_K_M.gguf")).unwrap(),
        data
    );
}

#[tokio::test]
async fn a_crash_while_downloading_restores_as_paused() {
    let data = gguf_bytes(200_000, 9);
    let (files, entries) = single(&data);
    let server = Server::start(files).await;
    let tmp = tempfile::tempdir().unwrap();
    let models_dir = tmp.path().join("models");
    let db = Arc::new(Database::open(&tmp.path().join("nido.db")).unwrap());
    // What a killed process leaves behind: a "downloading" row and a partial file.
    let job = DownloadJob {
        id: JobId("crashed".into()),
        repo_id: "acme/tiny-GGUF".into(),
        quant: quant(),
        files: entries,
        state: DownloadState::Downloading {
            downloaded: 70_000,
            total: data.len() as u64,
            bytes_per_second: 1.0,
        },
        created_at: 1,
    };
    downloads_repo::upsert(&db, &job, &models_dir.to_string_lossy(), 1).unwrap();
    let dir = models_dir.join(INCOMPLETE_DIR).join("crashed");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("m-Q4_K_M.gguf.part"), &data[..70_000]).unwrap();

    let m = manager_for(&server, db, &models_dir, 1, plenty_of_space(), None);
    m.restore().await.unwrap();
    assert_eq!(
        m.list()[0].state,
        DownloadState::Paused {
            downloaded: 70_000,
            total: data.len() as u64
        }
    );
    m.resume(&job.id).await.unwrap();
    wait_state(&m, &job.id, is_completed).await;
    assert_eq!(
        server.body_requests()[0].range.as_deref(),
        Some("bytes=70000-")
    );
}

#[tokio::test]
async fn split_models_download_every_part_and_install_once() {
    let part1 = gguf_bytes(120_000, 10);
    let part2: Vec<u8> = (0..90_000u32).map(|i| (i % 251) as u8).collect();
    let names = (
        "Q4_K_M/m-Q4_K_M-00001-of-00002.gguf",
        "Q4_K_M/m-Q4_K_M-00002-of-00002.gguf",
    );
    let files = HashMap::from([
        (names.0.to_string(), part1.clone()),
        (names.1.to_string(), part2.clone()),
    ]);
    let mut e1 = gguf_file(names.0, &part1);
    e1.split = Some((1, 2));
    let mut e2 = gguf_file(names.1, &part2);
    e2.split = Some((2, 2));
    let server = Server::start(files).await;
    server.set(|b| b.cut_next_at = Some(40_000));
    let fx = fixture(&server, 1);
    let id = fx
        .manager
        .start("acme/big-GGUF", &quant(), vec![e1, e2])
        .await
        .unwrap();
    wait_state(&fx.manager, &id, is_completed).await;

    let root = fx.models_dir.join("acme/big-GGUF/Q4_K_M");
    assert_eq!(
        std::fs::read(root.join("m-Q4_K_M-00001-of-00002.gguf")).unwrap(),
        part1
    );
    assert_eq!(
        std::fs::read(root.join("m-Q4_K_M-00002-of-00002.gguf")).unwrap(),
        part2
    );
    let rec = installed_models_repo::get(&fx.db, "acme/big-GGUF:Q4_K_M")
        .unwrap()
        .unwrap();
    assert_eq!(rec.files.len(), 2);
    assert_eq!(rec.total_bytes, (part1.len() + part2.len()) as u64);
    assert!(rec.files[0].path.ends_with("00001-of-00002.gguf"));
    assert_eq!(installed_models_repo::list(&fx.db).unwrap().len(), 1);
}

#[tokio::test]
async fn split_job_resumes_after_restart_without_refetching_finished_parts() {
    let part1 = gguf_bytes(100_000, 11);
    let part2: Vec<u8> = (0..300_000u32).map(|i| (i % 241) as u8).collect();
    let names = ("a-00001-of-00002.gguf", "a-00002-of-00002.gguf");
    let files = HashMap::from([
        (names.0.to_string(), part1.clone()),
        (names.1.to_string(), part2.clone()),
    ]);
    let entries = vec![gguf_file(names.0, &part1), gguf_file(names.1, &part2)];
    let server = Server::start(files).await;
    let tmp = tempfile::tempdir().unwrap();
    let models_dir = tmp.path().join("models");
    let db_path = tmp.path().join("nido.db");

    let id = {
        let db = Arc::new(Database::open(&db_path).unwrap());
        let m = manager_for(&server, db, &models_dir, 1, plenty_of_space(), None);
        // Slow only once part 1 is done: throttle from the start but wait for part 2 data.
        server.set(|b| b.chunk_delay = Some(Duration::from_millis(3)));
        let id = m.start("acme/big-GGUF", &quant(), entries).await.unwrap();
        wait_for(&m, &id, "part 2 in flight", |j| {
            matches!(&j.state, DownloadState::Downloading { downloaded, .. } if *downloaded > 150_000)
        })
        .await;
        m.pause(&id).await.unwrap();
        wait_state(&m, &id, is_paused).await;
        id
    };
    server.set(|b| b.chunk_delay = None);
    let before = server.body_requests().len();
    let db = Arc::new(Database::open(&db_path).unwrap());
    let m = manager_for(&server, db, &models_dir, 1, plenty_of_space(), None);
    m.restore().await.unwrap();
    m.resume(&id).await.unwrap();
    wait_state(&m, &id, is_completed).await;
    let after = server.body_requests();
    assert_eq!(after.len(), before + 1, "only part 2 is requested again");
    assert!(after.last().unwrap().path.ends_with(names.1));
}

#[tokio::test]
async fn rejects_when_disk_space_is_insufficient() {
    let data = gguf_bytes(10_000, 12);
    let (files, entries) = single(&data);
    let server = Server::start(files).await;
    let tmp = tempfile::tempdir().unwrap();
    let db = Arc::new(Database::open_in_memory().unwrap());
    let small: DiskSpaceFn = Arc::new(|_| {
        Some(DiskSpace {
            free: 5_000,
            total: 1 << 30,
        })
    });
    let m = manager_for(&server, db, &tmp.path().join("models"), 1, small, None);
    let err = m
        .start("acme/tiny-GGUF", &quant(), entries)
        .await
        .unwrap_err();
    assert!(matches!(err, DownloadError::InsufficientDiskSpace { .. }));
    assert_eq!(
        crate::error::AppError::from(err).code,
        ErrorCode::InsufficientDiskSpace
    );
    assert!(m.list().is_empty());
    assert!(server.requests().is_empty());
}

#[tokio::test]
async fn disk_check_includes_the_safety_margin() {
    let data = gguf_bytes(10_000, 13);
    let (files, entries) = single(&data);
    let server = Server::start(files).await;
    let tmp = tempfile::tempdir().unwrap();
    let db = Arc::new(Database::open_in_memory().unwrap());
    let free = data.len() as u64 + 100;
    let disk: DiskSpaceFn = Arc::new(move |_| {
        Some(DiskSpace {
            free,
            total: 1 << 30,
        })
    });
    let hf = HfClient::with_base_url(&server.base_url, None).unwrap();
    let cfg = DownloadConfig {
        disk_margin_bytes: 1000,
        ..test_config()
    };
    let m = DownloadManager::with_config(db, hf, tmp.path().join("m"), 1, cfg, disk).unwrap();
    assert!(matches!(
        m.start("acme/tiny-GGUF", &quant(), entries).await,
        Err(DownloadError::InsufficientDiskSpace { needed, .. }) if needed == data.len() as u64 + 1000
    ));
}

#[tokio::test]
async fn cancel_deletes_partial_files_and_the_job() {
    let data = gguf_bytes(400_000, 14);
    let (files, entries) = single(&data);
    let server = Server::start(files).await;
    server.set(|b| b.chunk_delay = Some(Duration::from_millis(4)));
    let fx = fixture(&server, 1);
    let mut events = fx.manager.subscribe();
    let id = fx
        .manager
        .start("acme/tiny-GGUF", &quant(), entries)
        .await
        .unwrap();
    wait_for(&fx.manager, &id, "progress", |j| {
        matches!(&j.state, DownloadState::Downloading { downloaded, .. } if *downloaded > 20_000)
    })
    .await;
    fx.manager.cancel(&id).await.unwrap();
    // The Removed event is sent after the database deletion, which happens asynchronously.
    tokio::time::timeout(Duration::from_secs(10), async {
        while let Some(event) = events.next().await {
            if matches!(event, DownloadEvent::Removed { id: ref removed } if *removed == id) {
                return;
            }
        }
        panic!("download event stream closed before the job was removed");
    })
    .await
    .expect("download did not emit Removed");
    assert!(!fx.manager.list().iter().any(|job| job.id == id));
    assert!(!fx.models_dir.join(INCOMPLETE_DIR).join(&id.0).exists());
    assert!(downloads_repo::list(&fx.db).unwrap().is_empty());
}

#[tokio::test]
async fn concurrency_limit_queues_extra_jobs() {
    let a = gguf_bytes(300_000, 15);
    let b = gguf_bytes(300_000, 16);
    let files = HashMap::from([
        ("a.gguf".to_string(), a.clone()),
        ("b.gguf".to_string(), b.clone()),
    ]);
    let server = Server::start(files).await;
    server.set(|b| b.chunk_delay = Some(Duration::from_millis(5)));
    let fx = fixture(&server, 1);
    let ida = fx
        .manager
        .start("acme/a-GGUF", &quant(), vec![gguf_file("a.gguf", &a)])
        .await
        .unwrap();
    let idb = fx
        .manager
        .start("acme/b-GGUF", &quant(), vec![gguf_file("b.gguf", &b)])
        .await
        .unwrap();
    wait_for(&fx.manager, &ida, "a running", |j| {
        matches!(j.state, DownloadState::Downloading { .. })
    })
    .await;
    tokio::time::sleep(Duration::from_millis(150)).await;
    let state_b = fx
        .manager
        .list()
        .into_iter()
        .find(|j| j.id == idb)
        .unwrap()
        .state;
    assert_eq!(state_b, DownloadState::Queued, "limit of 1 holds");

    fx.manager.set_concurrency(2);
    wait_for(&fx.manager, &idb, "b running", |j| {
        matches!(
            j.state,
            DownloadState::Downloading { .. } | DownloadState::Completed
        )
    })
    .await;
    server.set(|b| b.chunk_delay = None);
    wait_state(&fx.manager, &ida, is_completed).await;
    wait_state(&fx.manager, &idb, is_completed).await;
}

#[tokio::test]
async fn queued_job_starts_when_the_running_one_ends() {
    let a = gguf_bytes(100_000, 17);
    let b = gguf_bytes(100_000, 18);
    let files = HashMap::from([
        ("a.gguf".to_string(), a.clone()),
        ("b.gguf".to_string(), b.clone()),
    ]);
    let server = Server::start(files).await;
    let fx = fixture(&server, 1);
    let ida = fx
        .manager
        .start("acme/a-GGUF", &quant(), vec![gguf_file("a.gguf", &a)])
        .await
        .unwrap();
    let idb = fx
        .manager
        .start("acme/b-GGUF", &quant(), vec![gguf_file("b.gguf", &b)])
        .await
        .unwrap();
    wait_state(&fx.manager, &ida, is_completed).await;
    wait_state(&fx.manager, &idb, is_completed).await;
}

#[tokio::test]
async fn progress_events_are_throttled_per_job() {
    let data = gguf_bytes(600_000, 19);
    let (files, entries) = single(&data);
    let server = Server::start(files).await;
    server.set(|b| b.chunk_delay = Some(Duration::from_millis(2)));
    let fx = fixture(&server, 1);
    let mut rx = fx.manager.subscribe();
    let started = std::time::Instant::now();
    let id = fx
        .manager
        .start("acme/tiny-GGUF", &quant(), entries)
        .await
        .unwrap();
    wait_state(&fx.manager, &id, is_completed).await;
    let elapsed = started.elapsed().as_secs_f64();
    let mut downloading = 0;
    while let Some(ev) = rx.try_next() {
        if matches!(ev, DownloadEvent::Updated { job } if matches!(job.state, DownloadState::Downloading { .. }))
        {
            downloading += 1;
        }
    }
    let ceiling = (elapsed * 10.0).ceil() as i32 + 3;
    assert!(downloading >= 2, "got {downloading} progress events");
    assert!(
        downloading <= ceiling,
        "{downloading} events in {elapsed:.2}s exceeds 10/s"
    );
}

#[tokio::test]
async fn http_errors_map_to_actionable_codes() {
    let data = gguf_bytes(10_000, 20);
    let (files, entries) = single(&data);
    let server = Server::start(files).await;
    let fx = fixture(&server, 1);
    for (status, code) in [
        (403, ErrorCode::HfUnauthorized),
        (401, ErrorCode::HfUnavailable),
        (402, ErrorCode::HfEgressLimit),
        (404, ErrorCode::NotFound),
    ] {
        server.set(|b| b.status = Some(status));
        let id = fx
            .manager
            .start("acme/tiny-GGUF", &quant(), entries.clone())
            .await
            .unwrap();
        let job = wait_state(&fx.manager, &id, is_failed).await;
        assert_eq!(failed_code(&job), code, "status {status}");
        fx.manager.cancel(&id).await.unwrap();
    }
    server.set(|b| {
        b.status = Some(400);
        b.error_code = Some("RepoDisabled");
    });
    let id = fx
        .manager
        .start("acme/tiny-GGUF", &quant(), entries)
        .await
        .unwrap();
    let job = wait_state(&fx.manager, &id, is_failed).await;
    assert_eq!(failed_code(&job), ErrorCode::HfDisabled);
}

#[tokio::test]
async fn large_file_400_has_specific_error_but_small_file_400_does_not() {
    let data = gguf_bytes(10_000, 20);
    let (files, mut entries) = single(&data);
    let server = Server::start(files).await;
    server.set(|b| b.status = Some(400));
    let fx = fixture(&server, 1);
    for (size, expected) in [
        (65_400_000_000, "large_file_rejected"),
        (10_000, "unexpected HTTP status 400"),
    ] {
        entries[0].size = size;
        let id = fx
            .manager
            .start("acme/tiny-GGUF", &quant(), entries.clone())
            .await
            .unwrap();
        let job = wait_state(&fx.manager, &id, is_failed).await;
        match &job.state {
            DownloadState::Failed { error } => {
                assert_eq!(error.code, ErrorCode::DownloadFailed);
                assert_eq!(error.details.as_deref(), Some(expected));
            }
            other => panic!("expected Failed, got {other:?}"),
        }
        fx.manager.cancel(&id).await.unwrap();
    }
}

#[tokio::test]
async fn failed_jobs_can_be_retried() {
    let data = gguf_bytes(50_000, 21);
    let (files, entries) = single(&data);
    let server = Server::start(files).await;
    server.set(|b| b.status = Some(404));
    let fx = fixture(&server, 1);
    let id = fx
        .manager
        .start("acme/tiny-GGUF", &quant(), entries)
        .await
        .unwrap();
    wait_state(&fx.manager, &id, is_failed).await;
    server.set(|b| b.status = None);
    fx.manager.resume(&id).await.unwrap();
    wait_state(&fx.manager, &id, is_completed).await;
}

#[tokio::test]
async fn retries_transient_server_errors_then_gives_up() {
    let data = gguf_bytes(10_000, 22);
    let (files, entries) = single(&data);
    let server = Server::start(files).await;
    server.set(|b| b.status = Some(503));
    let fx = fixture(&server, 1);
    let id = fx
        .manager
        .start("acme/tiny-GGUF", &quant(), entries)
        .await
        .unwrap();
    let job = wait_state(&fx.manager, &id, is_failed).await;
    assert_eq!(failed_code(&job), ErrorCode::DownloadFailed);
    assert_eq!(server.requests().len(), 4, "1 attempt + 3 retries");
}

#[tokio::test]
async fn token_is_sent_as_bearer_and_never_in_state() {
    let data = gguf_bytes(10_000, 23);
    let (files, entries) = single(&data);
    let server = Server::start(files).await;
    let tmp = tempfile::tempdir().unwrap();
    let db = Arc::new(Database::open_in_memory().unwrap());
    let m = manager_for(
        &server,
        db,
        &tmp.path().join("models"),
        1,
        plenty_of_space(),
        Some("hf_secret_token"),
    );
    let id = m.start("acme/tiny-GGUF", &quant(), entries).await.unwrap();
    wait_state(&m, &id, is_completed).await;
    assert_eq!(
        server.requests()[0].auth.as_deref(),
        Some("Bearer hf_secret_token")
    );
    let dump = format!("{:?}", m.list());
    assert!(!dump.contains("hf_secret_token"));
}

#[tokio::test]
async fn rejects_unsafe_requests() {
    let server = Server::start(HashMap::new()).await;
    let fx = fixture(&server, 1);
    let ok = GgufFile {
        path: "m.gguf".into(),
        size: 1,
        sha256: None,
        split: None,
    };
    for repo in ["../x/y", "noslash", "a/b/c", "a/..", ".hidden/x", ""] {
        assert!(
            matches!(
                fx.manager.start(repo, &quant(), vec![ok.clone()]).await,
                Err(DownloadError::InvalidInput(_))
            ),
            "{repo}"
        );
    }
    for path in [
        "../evil.gguf",
        "/abs.gguf",
        "a/../../b.gguf",
        "notgguf.bin",
        "",
    ] {
        let f = GgufFile {
            path: path.into(),
            ..ok.clone()
        };
        assert!(
            matches!(
                fx.manager.start("a/b", &quant(), vec![f]).await,
                Err(DownloadError::InvalidInput(_))
            ),
            "{path}"
        );
    }
    assert!(matches!(
        fx.manager.start("a/b", &quant(), vec![]).await,
        Err(DownloadError::InvalidInput(_))
    ));
}

#[tokio::test]
async fn starting_the_same_model_twice_reuses_the_job() {
    let data = gguf_bytes(300_000, 24);
    let (files, entries) = single(&data);
    let server = Server::start(files).await;
    server.set(|b| b.chunk_delay = Some(Duration::from_millis(4)));
    let fx = fixture(&server, 1);
    let a = fx
        .manager
        .start("acme/tiny-GGUF", &quant(), entries.clone())
        .await
        .unwrap();
    let b = fx
        .manager
        .start("acme/tiny-GGUF", &quant(), entries)
        .await
        .unwrap();
    assert_eq!(a, b);
    assert_eq!(fx.manager.list().len(), 1);
    fx.manager.cancel(&a).await.unwrap();
}

#[tokio::test]
async fn cleanup_removes_only_orphaned_partial_files() {
    let data = gguf_bytes(300_000, 25);
    let (files, entries) = single(&data);
    let server = Server::start(files).await;
    server.set(|b| b.chunk_delay = Some(Duration::from_millis(4)));
    let fx = fixture(&server, 1);
    let id = fx
        .manager
        .start("acme/tiny-GGUF", &quant(), entries)
        .await
        .unwrap();
    wait_for(&fx.manager, &id, "progress", |j| {
        matches!(&j.state, DownloadState::Downloading { downloaded, .. } if *downloaded > 10_000)
    })
    .await;
    fx.manager.pause(&id).await.unwrap();
    wait_state(&fx.manager, &id, is_paused).await;
    let orphan = fx.models_dir.join(INCOMPLETE_DIR).join("orphan");
    std::fs::create_dir_all(&orphan).unwrap();
    std::fs::write(orphan.join("x.part"), [0u8; 123]).unwrap();

    let freed = fx.manager.cleanup_incomplete().await.unwrap();
    assert_eq!(freed, 123);
    assert!(!orphan.exists());
    assert!(fx.models_dir.join(INCOMPLETE_DIR).join(&id.0).exists());
}

#[tokio::test]
async fn installed_model_is_listed_and_deletable_after_download() {
    let data = gguf_bytes(50_000, 26);
    let (files, entries) = single(&data);
    let server = Server::start(files).await;
    let fx = fixture(&server, 1);
    let id = fx
        .manager
        .start("acme/tiny-GGUF", &quant(), entries)
        .await
        .unwrap();
    wait_state(&fx.manager, &id, is_completed).await;
    let models = ModelsService::with_disk_space(Arc::clone(&fx.db), plenty_of_space());
    let list = models.list(None, 8192).await.unwrap();
    assert_eq!(list.len(), 1);
    models.delete(&list[0].id, &fx.models_dir).await.unwrap();
    assert!(!fx.models_dir.join("acme").exists());
    assert!(models.list(None, 8192).await.unwrap().is_empty());
}

#[tokio::test]
async fn a_failed_install_puts_earlier_parts_back() {
    let server = Server::start(HashMap::new()).await;
    let fx = fixture(&server, 1);
    let p1 = gguf_bytes(1000, 1);
    let p2 = gguf_bytes(1000, 2);
    let names = (
        "m-Q4_K_M-00001-of-00002.gguf",
        "m-Q4_K_M-00002-of-00002.gguf",
    );
    let job = DownloadJob {
        id: JobId("j1".into()),
        repo_id: "a/b".into(),
        quant: quant(),
        files: vec![gguf_file(names.0, &p1), gguf_file(names.1, &p2)],
        state: DownloadState::Verifying,
        created_at: 0,
    };
    let dir = job_dir(&fx.models_dir, &job.id);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(format!("{}.done", names.0)), &p1).unwrap();
    std::fs::write(dir.join(format!("{}.done", names.1)), &p2).unwrap();
    // The second destination is a non-empty directory: its rename fails.
    let blocker = fx.models_dir.join("a/b").join(names.1);
    std::fs::create_dir_all(&blocker).unwrap();
    std::fs::write(blocker.join("x"), b"x").unwrap();

    let err = fx
        .manager
        .inner
        .install(&job, &fx.models_dir, &dir)
        .await
        .unwrap_err();
    assert!(matches!(err, DownloadError::Io(_)), "{err:?}");
    assert!(
        !fx.models_dir.join("a/b").join(names.0).exists(),
        "no half-installed model"
    );
    assert_eq!(
        std::fs::read(dir.join(format!("{}.done", names.0))).unwrap(),
        p1
    );
    assert!(installed_models_repo::list(&fx.db).unwrap().is_empty());
}

// --- Revision pinning (audit #11, item 9) -------------------------------------------------

/// Starts a slow download and pauses it part-way. Returns the job id and the bytes kept.
async fn pause_midway(fx: &Fixture, server: &Server, entries: Vec<GgufFile>) -> (JobId, u64) {
    server.set(|b| b.chunk_delay = Some(Duration::from_millis(4)));
    let id = fx
        .manager
        .start("acme/tiny-GGUF", &quant(), entries)
        .await
        .unwrap();
    wait_for(&fx.manager, &id, "some progress", |j| {
        matches!(&j.state, DownloadState::Downloading { downloaded, .. } if *downloaded > 50_000)
    })
    .await;
    fx.manager.pause(&id).await.unwrap();
    let paused = wait_state(&fx.manager, &id, is_paused).await;
    let DownloadState::Paused { downloaded, .. } = paused.state else {
        unreachable!()
    };
    server.set(|b| b.chunk_delay = None);
    (id, downloaded)
}

fn job_path(fx: &Fixture, id: &JobId) -> PathBuf {
    fx.models_dir.join(INCOMPLETE_DIR).join(&id.0)
}

#[tokio::test]
async fn sidecar_records_commit_size_and_hash_and_resume_uses_the_pinned_commit() {
    let data = gguf_bytes(400_000, 31);
    let (files, entries) = single(&data);
    let server = Server::start(files).await;
    let fx = fixture(&server, 1);
    let (id, downloaded) = pause_midway(&fx, &server, entries).await;

    let pin = pin::Pin::load(&job_path(&fx, &id)).await.expect("sidecar");
    assert_eq!(pin.commit, COMMIT);
    let file = &pin.files["m-Q4_K_M.gguf"];
    assert_eq!(file.size, data.len() as u64);
    assert_eq!(file.sha256.as_deref(), Some(sha(&data).as_str()));
    let raw = std::fs::read_to_string(job_path(&fx, &id).join("revision.json")).unwrap();
    assert!(!raw.contains("cdn/"), "no signed URL in the sidecar");

    fx.manager.resume(&id).await.unwrap();
    wait_state(&fx.manager, &id, is_completed).await;
    let resolves = server.resolve_requests();
    assert_eq!(resolves.len(), 2, "every resume resolves again");
    assert_eq!(
        resolves[0].path,
        "/acme/tiny-GGUF/resolve/main/m-Q4_K_M.gguf"
    );
    assert_eq!(
        resolves[1].path,
        format!("/acme/tiny-GGUF/resolve/{COMMIT}/m-Q4_K_M.gguf")
    );
    assert_eq!(
        server.body_requests().last().unwrap().range.as_deref(),
        Some(format!("bytes={downloaded}-").as_str())
    );
    assert!(
        !job_path(&fx, &id).exists(),
        "sidecar goes with the job directory"
    );
}

#[tokio::test]
async fn every_part_of_a_split_model_is_fetched_at_the_commit_of_the_first() {
    let a = gguf_bytes(30_000, 32);
    let b = gguf_bytes(30_000, 33);
    let files = HashMap::from([
        ("m-00001-of-00002.gguf".to_string(), a.clone()),
        ("m-00002-of-00002.gguf".to_string(), b.clone()),
    ]);
    let mut entries = vec![
        gguf_file("m-00001-of-00002.gguf", &a),
        gguf_file("m-00002-of-00002.gguf", &b),
    ];
    entries[0].split = Some((1, 2));
    entries[1].split = Some((2, 2));
    let server = Server::start(files).await;
    let fx = fixture(&server, 1);
    let id = fx
        .manager
        .start("acme/tiny-GGUF", &quant(), entries)
        .await
        .unwrap();
    wait_state(&fx.manager, &id, is_completed).await;
    let paths: Vec<_> = server
        .resolve_requests()
        .into_iter()
        .map(|r| r.path)
        .collect();
    assert_eq!(
        paths,
        vec![
            "/acme/tiny-GGUF/resolve/main/m-00001-of-00002.gguf".to_string(),
            format!("/acme/tiny-GGUF/resolve/{COMMIT}/m-00002-of-00002.gguf"),
        ]
    );
}

#[tokio::test]
async fn legacy_partial_file_is_adopted_when_the_server_vouches_for_the_same_hash() {
    let data = gguf_bytes(400_000, 34);
    let (files, entries) = single(&data);
    let server = Server::start(files).await;
    let fx = fixture(&server, 1);
    let (id, downloaded) = pause_midway(&fx, &server, entries).await;
    std::fs::remove_file(job_path(&fx, &id).join("revision.json")).unwrap();

    fx.manager.resume(&id).await.unwrap();
    wait_state(&fx.manager, &id, is_completed).await;
    assert_eq!(
        server.body_requests().last().unwrap().range.as_deref(),
        Some(format!("bytes={downloaded}-").as_str()),
        "the legacy bytes are kept"
    );
    assert_eq!(
        server.resolve_requests().last().unwrap().path,
        "/acme/tiny-GGUF/resolve/main/m-Q4_K_M.gguf",
        "no sidecar: resolved at main, then pinned"
    );
    assert_eq!(
        std::fs::read(fx.models_dir.join("acme/tiny-GGUF/m-Q4_K_M.gguf")).unwrap(),
        data
    );
}

#[tokio::test]
async fn legacy_partial_file_restarts_when_nothing_ties_it_to_the_revision() {
    let data = gguf_bytes(400_000, 35);
    let (files, entries) = single(&data);
    let server = Server::start(files).await;
    let fx = fixture(&server, 1);
    let (id, _) = pause_midway(&fx, &server, entries).await;
    std::fs::remove_file(job_path(&fx, &id).join("revision.json")).unwrap();
    server.set(|b| b.hide_etag = true);

    fx.manager.resume(&id).await.unwrap();
    wait_state(&fx.manager, &id, is_completed).await;
    assert_eq!(
        server.body_requests().last().unwrap().range,
        None,
        "without a server hash the old bytes are discarded"
    );
    assert_eq!(
        std::fs::read(fx.models_dir.join("acme/tiny-GGUF/m-Q4_K_M.gguf")).unwrap(),
        data
    );
}

#[tokio::test]
async fn a_moved_repository_never_mixes_bytes_of_two_revisions() {
    let data = gguf_bytes(400_000, 36);
    let (files, entries) = single(&data);
    let server = Server::start(files).await;
    let fx = fixture(&server, 1);
    let (id, _) = pause_midway(&fx, &server, entries).await;
    std::fs::remove_file(job_path(&fx, &id).join("revision.json")).unwrap();
    // `main` now serves other bytes of the same length.
    server.replace_file("m-Q4_K_M.gguf", gguf_bytes(400_000, 99));
    let before = server.body_requests().len();

    fx.manager.resume(&id).await.unwrap();
    let job = wait_state(&fx.manager, &id, is_failed).await;
    assert_eq!(failed_code(&job), ErrorCode::DownloadFailed);
    let DownloadState::Failed { error } = &job.state else {
        unreachable!()
    };
    assert!(error
        .details
        .as_deref()
        .unwrap()
        .contains("repository changed"));
    assert_eq!(server.body_requests().len(), before, "no byte was fetched");
    assert!(!fx.models_dir.join("acme").exists());
}

#[tokio::test]
async fn a_sidecar_that_disagrees_with_the_server_restarts_the_file() {
    let data = gguf_bytes(400_000, 37);
    let (files, entries) = single(&data);
    let server = Server::start(files).await;
    let fx = fixture(&server, 1);
    let (id, _) = pause_midway(&fx, &server, entries).await;
    let dir = job_path(&fx, &id);
    let mut pin = pin::Pin::load(&dir).await.unwrap();
    pin.files.get_mut("m-Q4_K_M.gguf").unwrap().sha256 = Some(sha(b"another revision"));
    pin.save(&dir).await.unwrap();

    fx.manager.resume(&id).await.unwrap();
    wait_state(&fx.manager, &id, is_completed).await;
    assert_eq!(server.body_requests().last().unwrap().range, None);
    assert_eq!(
        std::fs::read(fx.models_dir.join("acme/tiny-GGUF/m-Q4_K_M.gguf")).unwrap(),
        data
    );
}

#[tokio::test]
async fn a_listing_that_disagrees_with_the_pinned_file_fails_before_any_byte() {
    let data = gguf_bytes(50_000, 38);
    let (files, mut entries) = single(&data);
    entries[0].sha256 = Some(sha(b"stale listing"));
    let server = Server::start(files).await;
    let fx = fixture(&server, 1);
    let id = fx
        .manager
        .start("acme/tiny-GGUF", &quant(), entries)
        .await
        .unwrap();
    let job = wait_state(&fx.manager, &id, is_failed).await;
    let DownloadState::Failed { error } = &job.state else {
        unreachable!()
    };
    assert!(error
        .details
        .as_deref()
        .unwrap()
        .contains("repository changed"));
    assert!(server.body_requests().is_empty());

    // A wrong announced size is caught the same way.
    let (files, entries) = single(&data);
    let server = Server::start(files).await;
    server.set(|b| b.announce_size = Some(1));
    let fx = fixture(&server, 1);
    let id = fx
        .manager
        .start("acme/tiny-GGUF", &quant(), entries)
        .await
        .unwrap();
    wait_state(&fx.manager, &id, is_failed).await;
    assert!(server.body_requests().is_empty());
}

#[tokio::test]
async fn an_expired_signed_url_is_resolved_again_and_resumes_with_range() {
    let data = gguf_bytes(400_000, 39);
    let (files, entries) = single(&data);
    let server = Server::start(files).await;
    let tmp = tempfile::tempdir().unwrap();
    let models_dir = tmp.path().join("models");
    let db = Arc::new(Database::open_in_memory().unwrap());
    let m = manager_for(
        &server,
        db,
        &models_dir,
        1,
        plenty_of_space(),
        Some("hf_secret_token"),
    );
    server.set(|b| b.chunk_delay = Some(Duration::from_millis(4)));
    let id = m.start("acme/tiny-GGUF", &quant(), entries).await.unwrap();
    wait_for(&m, &id, "progress", |j| {
        matches!(&j.state, DownloadState::Downloading { downloaded, .. } if *downloaded > 50_000)
    })
    .await;
    m.pause(&id).await.unwrap();
    let DownloadState::Paused { downloaded, .. } = wait_state(&m, &id, is_paused).await.state
    else {
        unreachable!()
    };
    server.set(|b| {
        b.chunk_delay = None;
        b.cdn_status_once = Some(403);
    });
    let resolves_before = server.resolve_requests().len();

    m.resume(&id).await.unwrap();
    wait_state(&m, &id, is_completed).await;
    let range = Some(format!("bytes={downloaded}-"));
    let cdn = server.body_requests();
    let last_two = &cdn[cdn.len() - 2..];
    assert_eq!(last_two[0].range, range, "the refused request");
    assert_eq!(last_two[1].range, range, "the retry keeps Range");
    assert_eq!(
        server.resolve_requests().len() - resolves_before,
        2,
        "a fresh signed URL after the 403"
    );
    assert!(
        cdn.iter().all(|r| r.auth.is_none()),
        "the token never reaches the CDN origin"
    );
    assert!(server
        .resolve_requests()
        .iter()
        .all(|r| r.auth.as_deref() == Some("Bearer hf_secret_token")));
    assert_eq!(
        std::fs::read(models_dir.join("acme/tiny-GGUF/m-Q4_K_M.gguf")).unwrap(),
        data
    );
}

#[tokio::test]
async fn a_complete_part_is_verified_instead_of_restarted() {
    let data = gguf_bytes(400_000, 40);
    let (files, entries) = single(&data);
    let server = Server::start(files).await;
    let fx = fixture(&server, 1);
    let (id, _) = pause_midway(&fx, &server, entries).await;
    let part = job_path(&fx, &id).join("m-Q4_K_M.gguf.part");
    std::fs::write(&part, &data).unwrap();
    let before = server.body_requests().len();

    fx.manager.resume(&id).await.unwrap();
    wait_state(&fx.manager, &id, is_completed).await;
    assert_eq!(
        server.body_requests().len(),
        before,
        "nothing downloaded again"
    );
    assert_eq!(
        std::fs::read(fx.models_dir.join("acme/tiny-GGUF/m-Q4_K_M.gguf")).unwrap(),
        data
    );
}

#[tokio::test]
async fn a_complete_but_corrupted_part_is_reported_as_corruption() {
    let data = gguf_bytes(400_000, 41);
    let (files, entries) = single(&data);
    let server = Server::start(files).await;
    let fx = fixture(&server, 1);
    let (id, _) = pause_midway(&fx, &server, entries).await;
    let part = job_path(&fx, &id).join("m-Q4_K_M.gguf.part");
    std::fs::write(&part, vec![0x55u8; data.len()]).unwrap();

    fx.manager.resume(&id).await.unwrap();
    let job = wait_state(&fx.manager, &id, is_failed).await;
    assert_eq!(failed_code(&job), ErrorCode::ChecksumMismatch);
    assert!(!part.exists());
}

#[tokio::test]
async fn resolver_calls_feed_the_resolvers_bucket() {
    let data = gguf_bytes(20_000, 42);
    let (files, entries) = single(&data);
    let server = Server::start(files).await;
    let tmp = tempfile::tempdir().unwrap();
    let hf = HfClient::with_base_url(&server.base_url, None).unwrap();
    let limits = hf.rate_limits();
    let m = DownloadManager::with_config(
        Arc::new(Database::open_in_memory().unwrap()),
        hf,
        tmp.path().join("models"),
        1,
        test_config(),
        plenty_of_space(),
    )
    .unwrap();
    let id = m.start("acme/tiny-GGUF", &quant(), entries).await.unwrap();
    wait_state(&m, &id, is_completed).await;
    let bucket = limits.bucket("resolvers").expect("resolvers observed");
    assert_eq!(bucket.remaining, Some(2999));
    assert_eq!(bucket.quota, Some(3000));
}
