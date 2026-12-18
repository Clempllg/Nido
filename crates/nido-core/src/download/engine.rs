//! Transfer of one file: `Range` resume, streaming SHA-256, retries, pause and cancel.

use std::io::{Read, SeekFrom};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use reqwest::header::{ACCEPT_ENCODING, CONTENT_RANGE, RANGE, USER_AGENT};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncSeekExt, AsyncWriteExt, BufWriter};
use tokio::sync::watch;

use super::{safe_relative, with_suffix, Control, DownloadError, DownloadState, Inner, JobId};
use crate::catalog::GgufFile;

/// Write buffer size: large enough to keep disk writes efficient.
const WRITE_BUFFER: usize = 1 << 20;
/// Read size when re-hashing an existing partial file.
const HASH_CHUNK: usize = 1 << 20;
/// Window over which the transfer speed is measured before smoothing.
const SPEED_WINDOW: Duration = Duration::from_millis(500);

/// How a file transfer ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Flow {
    /// The file is complete and verified.
    Done,
    /// The user paused the job.
    Paused,
    /// The user cancelled the job.
    Cancelled,
}

impl Flow {
    fn from_signal(c: Control) -> Option<Flow> {
        match c {
            Control::Run => None,
            Control::Pause => Some(Flow::Paused),
            Control::Cancel => Some(Flow::Cancelled),
        }
    }
}

/// Byte counter, smoothed speed and progress-event throttle of one job.
pub(crate) struct Progress {
    total: u64,
    downloaded: u64,
    speed: f64,
    window_start: Instant,
    window_bytes: u64,
    last_emit: Option<Instant>,
    interval: Duration,
}

impl Progress {
    pub(crate) fn new(total: u64, interval: Duration) -> Self {
        Self {
            total,
            downloaded: 0,
            speed: 0.0,
            window_start: Instant::now(),
            window_bytes: 0,
            last_emit: None,
            interval,
        }
    }

    /// Bytes received so far, all files included.
    pub(crate) fn downloaded(&self) -> u64 {
        self.downloaded
    }

    fn add_existing(&mut self, n: u64) {
        self.downloaded = self.downloaded.saturating_add(n);
    }

    fn remove_existing(&mut self, n: u64) {
        self.downloaded = self.downloaded.saturating_sub(n);
    }

    fn add_transferred(&mut self, n: u64) {
        self.downloaded = self.downloaded.saturating_add(n);
        self.window_bytes += n;
        let elapsed = self.window_start.elapsed();
        if elapsed >= SPEED_WINDOW {
            let instant = self.window_bytes as f64 / elapsed.as_secs_f64();
            self.speed = if self.speed == 0.0 {
                instant
            } else {
                0.7 * self.speed + 0.3 * instant
            };
            self.window_start = Instant::now();
            self.window_bytes = 0;
        }
    }

    /// Restarts speed measurement (after a pause or a retry delay).
    fn reset_speed(&mut self) {
        self.speed = 0.0;
        self.window_start = Instant::now();
        self.window_bytes = 0;
    }

    fn state(&self) -> DownloadState {
        DownloadState::Downloading {
            downloaded: self.downloaded.min(self.total),
            total: self.total,
            bytes_per_second: self.speed,
        }
    }

    /// True (and records the emission) when an event is due.
    fn due(&mut self, force: bool) -> bool {
        let now = Instant::now();
        let due = force || self.last_emit.map_or(true, |t| now - t >= self.interval);
        if due {
            self.last_emit = Some(now);
        }
        due
    }
}

/// Waits until the controller asks for a pause or a cancel.
async fn next_signal(ctl: &mut watch::Receiver<Control>) -> Control {
    loop {
        let current = *ctl.borrow_and_update();
        if current != Control::Run {
            return current;
        }
        if ctl.changed().await.is_err() {
            // The job was dropped from the manager: stop as if cancelled.
            return Control::Cancel;
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

/// Result of re-hashing an existing partial file.
enum Prefix {
    Hashed { hasher: Sha256, len: u64 },
    Interrupted(Flow),
}

/// Hashes the first `len` bytes of `path` on a blocking thread; stops early on a signal.
async fn hash_prefix(
    path: &Path,
    len: u64,
    ctl: &mut watch::Receiver<Control>,
) -> Result<Prefix, DownloadError> {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&stop);
    let path = path.to_path_buf();
    let mut task =
        tokio::task::spawn_blocking(move || -> std::io::Result<Option<(Sha256, u64)>> {
            let mut file = std::fs::File::open(path)?;
            let mut hasher = Sha256::new();
            let mut buf = vec![0u8; HASH_CHUNK];
            let mut done = 0u64;
            while done < len {
                if flag.load(Ordering::Relaxed) {
                    return Ok(None);
                }
                let want =
                    usize::try_from((len - done).min(HASH_CHUNK as u64)).unwrap_or(HASH_CHUNK);
                let n = file.read(&mut buf[..want])?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
                done += n as u64;
            }
            Ok(Some((hasher, done)))
        });
    tokio::select! {
        res = &mut task => match res.map_err(|e| DownloadError::Task(e.to_string()))?? {
            Some((hasher, len)) => Ok(Prefix::Hashed { hasher, len }),
            None => Ok(Prefix::Interrupted(Flow::Cancelled)),
        },
        signal = next_signal(ctl) => {
            stop.store(true, Ordering::Relaxed);
            let _ = task.await;
            Ok(Prefix::Interrupted(Flow::from_signal(signal).unwrap_or(Flow::Cancelled)))
        }
    }
}

/// Parses the start offset of `Content-Range: bytes <start>-<end>/<total>`.
fn content_range_start(value: &str) -> Option<u64> {
    value
        .strip_prefix("bytes ")?
        .split(['-', '/'])
        .next()?
        .trim()
        .parse()
        .ok()
}

impl Inner {
    /// Downloads and verifies one file into `<job_dir>/<path>.done`.
    pub(crate) async fn fetch_file(
        &self,
        id: &JobId,
        repo_id: &str,
        job_dir: &Path,
        file: &GgufFile,
        ctl: &mut watch::Receiver<Control>,
        progress: &mut Progress,
    ) -> Result<Flow, DownloadError> {
        let rel = safe_relative(&file.path)?;
        let base = job_dir.join(rel);
        let part = with_suffix(&base, ".part");
        let done = with_suffix(&base, ".done");
        if let Some(parent) = part.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        // Verified by an earlier run of this job.
        if tokio::fs::metadata(&done)
            .await
            .is_ok_and(|m| m.len() == file.size)
        {
            progress.add_existing(file.size);
            return Ok(Flow::Done);
        }
        let mut offset = tokio::fs::metadata(&part).await.map_or(0, |m| m.len());
        if offset > file.size {
            tokio::fs::remove_file(&part).await?;
            offset = 0;
        }
        let mut hasher = Sha256::new();
        if offset > 0 {
            // SPEC §4.5: re-hash the existing part before resuming.
            self.set_state(id, DownloadState::Verifying, false).await;
            match hash_prefix(&part, offset, ctl).await? {
                Prefix::Hashed { hasher: h, len } => {
                    hasher = h;
                    offset = len;
                }
                Prefix::Interrupted(flow) => return Ok(flow),
            }
        }
        progress.add_existing(offset);
        progress.reset_speed();

        let url = self.hf.resolve_url(repo_id, &file.path);
        let mut tries = 0u32;
        while offset < file.size {
            self.report(id, progress, true).await;
            let before = offset;
            let result = self
                .transfer(
                    id,
                    &url,
                    &part,
                    file.size,
                    &mut offset,
                    &mut hasher,
                    ctl,
                    progress,
                )
                .await;
            match result {
                Ok(Some(flow)) => return Ok(flow),
                Ok(None) => {}
                Err(e) if e.is_retryable() => {
                    if offset > before {
                        tries = 0;
                    }
                    if tries >= self.cfg.max_retries {
                        return Err(e);
                    }
                    let delay = self.cfg.retry_delay.saturating_mul(1 << tries.min(6));
                    tries += 1;
                    if matches!(e, DownloadError::RestartFile) {
                        // The part was reset by `transfer`; retry immediately.
                        continue;
                    }
                    tokio::select! {
                        biased;
                        signal = next_signal(ctl) => {
                            return Ok(Flow::from_signal(signal).unwrap_or(Flow::Cancelled));
                        }
                        () = tokio::time::sleep(delay) => {}
                    }
                    progress.reset_speed();
                }
                Err(e) => return Err(e),
            }
        }

        let digest = hex(&hasher.finalize());
        if let Some(expected) = &file.sha256 {
            if !digest.eq_ignore_ascii_case(expected.trim()) {
                let _ = tokio::fs::remove_file(&part).await;
                return Err(DownloadError::ChecksumMismatch {
                    path: file.path.clone(),
                });
            }
        }
        tokio::fs::rename(&part, &done).await?;
        Ok(Flow::Done)
    }

    /// Publishes a progress event if one is due.
    async fn report(&self, id: &JobId, progress: &mut Progress, force: bool) {
        if progress.due(force) {
            self.set_state(id, progress.state(), false).await;
        }
    }

    /// One HTTP attempt: streams the rest of the file into `part`.
    ///
    /// Returns `Ok(Some(flow))` when interrupted by a signal and `Ok(None)` when the file is
    /// fully received. `offset` and `hasher` always describe exactly the bytes in `part`
    /// that were written, so a failed attempt can be retried from where it stopped.
    #[allow(clippy::too_many_arguments)]
    async fn transfer(
        &self,
        id: &JobId,
        url: &str,
        part: &Path,
        size: u64,
        offset: &mut u64,
        hasher: &mut Sha256,
        ctl: &mut watch::Receiver<Control>,
        progress: &mut Progress,
    ) -> Result<Option<Flow>, DownloadError> {
        let _permit = tokio::select! {
            biased;
            signal = next_signal(ctl) => return Ok(Some(Flow::from_signal(signal).unwrap_or(Flow::Cancelled))),
            permit = self.hf.acquire_bucket("resolvers") => permit.map_err(|e| DownloadError::Protocol(e.to_string()))?,
        };
        let mut req = self
            .http
            .get(url)
            .header(ACCEPT_ENCODING, "identity")
            .header(USER_AGENT, self.hf.user_agent());
        if *offset > 0 {
            req = req.header(RANGE, format!("bytes={}-", *offset));
        }
        // reqwest drops `Authorization` when a redirect leaves the original host.
        let token = self.hf.token();
        let authenticated = token.is_some();
        if let Some(token) = token {
            req = req.bearer_auth(token);
        }
        let mut resp = tokio::select! {
            biased;
            signal = next_signal(ctl) => {
                return Ok(Some(Flow::from_signal(signal).unwrap_or(Flow::Cancelled)));
            }
            r = req.send() => r?,
        };
        drop(_permit);
        let status = resp.status().as_u16();
        let reason =
            crate::catalog::hf_client::classify_response(status, resp.headers(), authenticated);
        let limited = matches!(
            reason,
            crate::catalog::hf_client::HfResponseError::RateLimited
        );
        self.hf
            .observe_response("resolvers", limited, resp.headers(), self.cfg.retry_delay);
        match status {
            200 if *offset > 0 => {
                // The server ignored `Range`: start the file over (SPEC §4.5).
                progress.remove_existing(*offset);
                *offset = 0;
                *hasher = Sha256::new();
            }
            200 | 206 => {}
            416 if *offset > 0 => {
                progress.remove_existing(*offset);
                *offset = 0;
                *hasher = Sha256::new();
                tokio::fs::remove_file(part).await.ok();
                return Err(DownloadError::RestartFile);
            }
            s => {
                use crate::catalog::hf_client::HfResponseError;
                match crate::catalog::hf_client::classify_response(s, resp.headers(), authenticated)
                {
                    HfResponseError::Status(400) if size >= 50_000_000_000 => {
                        return Err(DownloadError::LargeFileRejected)
                    }
                    HfResponseError::Status(status) => return Err(DownloadError::Http(status)),
                    reason => return Err(reason.into()),
                }
            }
        }
        if status == 206 {
            let start = resp
                .headers()
                .get(CONTENT_RANGE)
                .and_then(|v| v.to_str().ok())
                .and_then(content_range_start);
            if start != Some(*offset) {
                return Err(DownloadError::Protocol(
                    "Content-Range does not match the requested offset".into(),
                ));
            }
        }

        let mut options = tokio::fs::OpenOptions::new();
        options.write(true).create(true);
        let mut file = options.open(part).await?;
        file.set_len(*offset).await?;
        file.seek(SeekFrom::Start(*offset)).await?;
        let mut writer = BufWriter::with_capacity(WRITE_BUFFER, file);

        let outcome = loop {
            let chunk = tokio::select! {
                biased;
                signal = next_signal(ctl) => {
                    break Some(Flow::from_signal(signal).unwrap_or(Flow::Cancelled));
                }
                c = resp.chunk() => c,
            };
            let chunk = match chunk {
                Ok(c) => c,
                Err(e) => {
                    writer.flush().await?;
                    return Err(e.into());
                }
            };
            let Some(bytes) = chunk else {
                break None;
            };
            let n = bytes.len() as u64;
            if *offset + n > size {
                writer.flush().await?;
                return Err(DownloadError::Protocol(
                    "the server sent more data than expected".into(),
                ));
            }
            writer.write_all(&bytes).await?;
            hasher.update(&bytes);
            *offset += n;
            progress.add_transferred(n);
            self.report(id, progress, false).await;
        };
        writer.flush().await?;
        if outcome.is_none() && *offset < size {
            return Err(DownloadError::Truncated {
                received: *offset,
                expected: size,
            });
        }
        Ok(outcome)
    }
}

#[cfg(test)]
mod unit {
    use super::*;

    #[test]
    fn parses_content_range() {
        assert_eq!(content_range_start("bytes 100-199/200"), Some(100));
        assert_eq!(content_range_start("bytes 0-0/1"), Some(0));
        assert_eq!(content_range_start("bytes */200"), None);
        assert_eq!(content_range_start("items 1-2/3"), None);
    }

    #[test]
    fn hex_encodes() {
        assert_eq!(hex(&[0, 255, 16]), "00ff10");
    }
}
