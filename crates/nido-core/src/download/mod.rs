//! Download manager (SPEC §4.5).
//!
//! - Files are fetched into `<models_dir>/.downloads/<job_id>/<file>.part` with HTTP `Range`
//!   resume; a verified file becomes `<file>.done`, and once every file of a job is verified
//!   they are moved to `<models_dir>/<author>/<repo>/<file>` and recorded in `installed_models`.
//! - SHA-256 is computed while streaming (an existing `.part` is re-hashed first) and compared
//!   with the digest published by Hugging Face; a mismatch deletes the file and fails the job
//!   with `ChecksumMismatch`.
//!   Files without an LFS digest (no `sha256` in the listing) are verified by size only: the
//!   engine guarantees the byte count matches, but cannot detect corruption of equal length.
//! - Jobs are persisted in SQLite. After a restart every unfinished job comes back `Paused`;
//!   nothing downloads until the user resumes.

mod engine;
mod error;
mod pin;
mod types;

#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tokio::sync::{broadcast, watch};

use crate::catalog::{GgufFile, HfClient};
use crate::estimate::Quant;
use crate::gguf;
use crate::models::{
    dir_size, model_id, system_disk_space, DiskSpaceFn, InstalledFile, InstalledRecord,
    INCOMPLETE_DIR,
};
use crate::storage::{downloads_repo, installed_models_repo, Database};

pub use error::DownloadError;
pub use types::{DownloadEvent, DownloadJob, DownloadState, JobId};

/// Free space kept in reserve on top of the download size (SPEC §4.5).
pub const DISK_MARGIN_BYTES: u64 = 1 << 30;
/// Maximum number of simultaneous downloads (SPEC §4.5).
pub const MAX_CONCURRENT: usize = 3;
/// Progress events per second and per job (SPEC §4.5).
pub const MAX_PROGRESS_EVENTS_PER_SECOND: u32 = 10;

/// Tunables of the manager; tests shorten the delays.
#[derive(Debug, Clone)]
pub struct DownloadConfig {
    /// Consecutive failed attempts (without progress) before a job fails.
    pub max_retries: u32,
    /// Delay before the first retry; doubled each time.
    pub retry_delay: Duration,
    /// Minimum time between two progress events of a job.
    pub progress_interval: Duration,
    /// Free space kept in reserve.
    pub disk_margin_bytes: u64,
}

impl Default for DownloadConfig {
    fn default() -> Self {
        Self {
            max_retries: 4,
            retry_delay: Duration::from_secs(1),
            progress_interval: Duration::from_millis(
                1000 / u64::from(MAX_PROGRESS_EVENTS_PER_SECOND),
            ),
            disk_margin_bytes: DISK_MARGIN_BYTES,
        }
    }
}

/// Signal sent to a running worker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Control {
    Run,
    Pause,
    Cancel,
}

pub(crate) struct Entry {
    job: DownloadJob,
    models_dir: PathBuf,
    /// `Some` while a worker task owns the job.
    control: Option<watch::Sender<Control>>,
}

pub(crate) struct Inner {
    db: Arc<Database>,
    hf: HfClient,
    http: reqwest::Client,
    models_dir: RwLock<PathBuf>,
    concurrency: AtomicUsize,
    disk_space: DiskSpaceFn,
    cfg: DownloadConfig,
    jobs: Mutex<HashMap<JobId, Entry>>,
    events: broadcast::Sender<DownloadEvent>,
    counter: AtomicU64,
}

/// Resumable download manager. Cheap to clone.
#[derive(Clone)]
pub struct DownloadManager {
    inner: Arc<Inner>,
}

/// Receiver of [`DownloadEvent`]s.
pub struct EventStream(broadcast::Receiver<DownloadEvent>);

impl EventStream {
    /// Next event, or `None` once the manager is gone. A slow consumer that missed events
    /// simply continues: every event carries a full job snapshot.
    pub async fn next(&mut self) -> Option<DownloadEvent> {
        loop {
            match self.0.recv().await {
                Ok(event) => return Some(event),
                Err(broadcast::error::RecvError::Lagged(_)) => {}
                Err(broadcast::error::RecvError::Closed) => return None,
            }
        }
    }

    /// Next event if one is already queued (tests).
    pub fn try_next(&mut self) -> Option<DownloadEvent> {
        loop {
            match self.0.try_recv() {
                Ok(event) => return Some(event),
                Err(broadcast::error::TryRecvError::Lagged(_)) => {}
                Err(_) => return None,
            }
        }
    }
}

/// How a worker ended.
pub(crate) enum Outcome {
    Completed,
    Paused { downloaded: u64 },
    Cancelled,
}

pub(crate) fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

impl DownloadManager {
    /// Creates a manager downloading into `models_dir`.
    pub fn new(
        db: Arc<Database>,
        hf: HfClient,
        models_dir: PathBuf,
        concurrency: usize,
    ) -> Result<Self, DownloadError> {
        Self::with_config(
            db,
            hf,
            models_dir,
            concurrency,
            DownloadConfig::default(),
            Arc::new(system_disk_space),
        )
    }

    /// Creates a manager with explicit tunables and disk-space probe (tests).
    pub fn with_config(
        db: Arc<Database>,
        hf: HfClient,
        models_dir: PathBuf,
        concurrency: usize,
        cfg: DownloadConfig,
        disk_space: DiskSpaceFn,
    ) -> Result<Self, DownloadError> {
        // No overall timeout: files are large. A stalled connection is caught by `read_timeout`.
        let http = reqwest::Client::builder()
            .no_gzip()
            .connect_timeout(Duration::from_secs(15))
            .read_timeout(Duration::from_secs(30))
            .build()?;
        let (events, _) = broadcast::channel(512);
        Ok(Self {
            inner: Arc::new(Inner {
                db,
                hf,
                http,
                models_dir: RwLock::new(models_dir),
                concurrency: AtomicUsize::new(concurrency.clamp(1, MAX_CONCURRENT)),
                disk_space,
                cfg,
                jobs: Mutex::new(HashMap::new()),
                events,
                counter: AtomicU64::new(0),
            }),
        })
    }

    /// Subscribes to job changes.
    pub fn subscribe(&self) -> EventStream {
        EventStream(self.inner.events.subscribe())
    }

    /// Changes the folder used by *new* jobs; existing jobs keep the folder they started in.
    pub fn set_models_dir(&self, dir: PathBuf) {
        *self
            .inner
            .models_dir
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = dir;
    }

    /// Changes the number of simultaneous downloads (clamped to 1–3) and starts queued jobs
    /// if slots opened up.
    pub fn set_concurrency(&self, n: usize) {
        self.inner
            .concurrency
            .store(n.clamp(1, MAX_CONCURRENT), Ordering::SeqCst);
        self.inner.schedule();
    }

    /// Snapshot of all jobs, oldest first.
    pub fn list(&self) -> Vec<DownloadJob> {
        let mut jobs: Vec<DownloadJob> =
            self.inner.jobs().values().map(|e| e.job.clone()).collect();
        jobs.sort_by(|a, b| (a.created_at, &a.id).cmp(&(b.created_at, &b.id)));
        jobs
    }

    /// Loads persisted jobs. Unfinished jobs (queued, downloading, verifying) come back
    /// `Paused` with the bytes found on disk; finished ones are dropped. Nothing starts.
    pub async fn restore(&self) -> Result<(), DownloadError> {
        let inner = Arc::clone(&self.inner);
        let stored = inner.blocking(|db| Ok(downloads_repo::list(db)?)).await?;
        for s in stored {
            let DownloadJob { state, .. } = &s.job;
            if matches!(state, DownloadState::Completed | DownloadState::Cancelled) {
                let id = s.job.id.clone();
                inner
                    .blocking(move |db| Ok(downloads_repo::delete(db, &id)?))
                    .await?;
                continue;
            }
            let mut job = s.job;
            let models_dir = PathBuf::from(&s.models_dir);
            if !matches!(job.state, DownloadState::Failed { .. }) {
                let dir = job_dir(&models_dir, &job.id);
                let total = job.total_bytes();
                let sidecar = dir.join(pin::PIN_FILE);
                let on_disk = tokio::task::spawn_blocking(move || {
                    // The revision sidecar is metadata, not downloaded bytes.
                    let meta = std::fs::metadata(sidecar).map_or(0, |m| m.len());
                    dir_size(&dir).saturating_sub(meta)
                })
                .await
                .map_err(|e| DownloadError::Task(e.to_string()))?;
                job.state = DownloadState::Paused {
                    downloaded: on_disk.min(total),
                    total,
                };
                inner.persist(&job, &models_dir).await?;
            }
            inner.jobs().insert(
                job.id.clone(),
                Entry {
                    job,
                    models_dir,
                    control: None,
                },
            );
        }
        Ok(())
    }

    /// Creates a job for `files` (one quantization) and queues it. If a job for the same
    /// model already exists it is resumed instead of duplicated.
    pub async fn start(
        &self,
        repo_id: &str,
        quant: &Quant,
        files: Vec<GgufFile>,
    ) -> Result<JobId, DownloadError> {
        let inner = &self.inner;
        validate_request(repo_id, &files)?;
        let model = model_id(repo_id, quant);
        let existing = inner
            .jobs()
            .values()
            .find(|e| e.job.model_id() == model)
            .map(|e| (e.job.id.clone(), e.job.state.clone()));
        if let Some((id, state)) = existing {
            match state {
                DownloadState::Completed | DownloadState::Cancelled => {
                    inner.remove(&id, true).await?;
                }
                _ => {
                    self.resume(&id).await?;
                    return Ok(id);
                }
            }
        }
        let models_dir = inner.current_models_dir();
        let total = files.iter().fold(0u64, |t, f| t.saturating_add(f.size));
        inner.check_disk_space(&models_dir, total)?;
        let job = DownloadJob {
            id: inner.next_id(),
            repo_id: repo_id.to_string(),
            quant: quant.clone(),
            files,
            state: DownloadState::Queued,
            created_at: now_ms(),
        };
        inner.persist(&job, &models_dir).await?;
        let id = job.id.clone();
        inner.jobs().insert(
            id.clone(),
            Entry {
                job: job.clone(),
                models_dir,
                control: None,
            },
        );
        inner.emit(DownloadEvent::Updated { job });
        inner.schedule();
        Ok(id)
    }

    /// Pauses a job; the bytes already downloaded are kept.
    pub async fn pause(&self, id: &JobId) -> Result<(), DownloadError> {
        let inner = &self.inner;
        let queued = {
            let mut jobs = inner.jobs();
            let entry = jobs
                .get_mut(id)
                .ok_or_else(|| DownloadError::NotFound(id.0.clone()))?;
            match (&entry.job.state, &entry.control) {
                (_, Some(tx)) => {
                    let _ = tx.send(Control::Pause);
                    false
                }
                (DownloadState::Queued, None) => true,
                _ => return Ok(()),
            }
        };
        if queued {
            let total = inner.job_total(id);
            inner
                .set_state(
                    id,
                    DownloadState::Paused {
                        downloaded: 0,
                        total,
                    },
                    true,
                )
                .await;
        }
        Ok(())
    }

    /// Resumes a paused or failed job (retry).
    pub async fn resume(&self, id: &JobId) -> Result<(), DownloadError> {
        let inner = &self.inner;
        let (needed_dir, remaining) = {
            let jobs = inner.jobs();
            let entry = jobs
                .get(id)
                .ok_or_else(|| DownloadError::NotFound(id.0.clone()))?;
            match &entry.job.state {
                DownloadState::Paused { .. } | DownloadState::Failed { .. } => {}
                DownloadState::Completed | DownloadState::Cancelled => {
                    return Err(DownloadError::InvalidState(
                        "a finished download cannot be resumed".into(),
                    ))
                }
                // Already queued or running.
                _ => return Ok(()),
            }
            (
                entry.models_dir.clone(),
                entry.job.total_bytes().saturating_sub(on_disk_bytes(
                    &job_dir(&entry.models_dir, id),
                    &entry.job.files,
                )),
            )
        };
        inner.check_disk_space(&needed_dir, remaining)?;
        inner.set_state(id, DownloadState::Queued, true).await;
        inner.schedule();
        Ok(())
    }

    /// Cancels a job and deletes its partial files. Also dismisses finished jobs.
    pub async fn cancel(&self, id: &JobId) -> Result<(), DownloadError> {
        let inner = &self.inner;
        let running = {
            let jobs = inner.jobs();
            let entry = jobs
                .get(id)
                .ok_or_else(|| DownloadError::NotFound(id.0.clone()))?;
            match &entry.control {
                Some(tx) => {
                    let _ = tx.send(Control::Cancel);
                    true
                }
                None => false,
            }
        };
        if !running {
            inner.remove(id, true).await?;
            inner.schedule();
        }
        Ok(())
    }

    /// Deletes the partial files of jobs that no longer exist (crashes, old versions).
    /// Returns the number of bytes freed.
    pub async fn cleanup_incomplete(&self) -> Result<u64, DownloadError> {
        let root = self.inner.current_models_dir().join(INCOMPLETE_DIR);
        let live: Vec<String> = self
            .inner
            .jobs()
            .values()
            .filter(|e| e.models_dir.join(INCOMPLETE_DIR) == root)
            .map(|e| e.job.id.0.clone())
            .collect();
        tokio::task::spawn_blocking(move || {
            let mut freed = 0;
            let Ok(entries) = std::fs::read_dir(&root) else {
                return Ok(0);
            };
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if live.contains(&name) {
                    continue;
                }
                let path = e.path();
                freed += dir_size(&path);
                if path.is_dir() {
                    std::fs::remove_dir_all(&path)?;
                } else {
                    std::fs::remove_file(&path)?;
                }
            }
            Ok::<u64, std::io::Error>(freed)
        })
        .await
        .map_err(|e| DownloadError::Task(e.to_string()))?
        .map_err(DownloadError::from)
    }
}

impl Inner {
    fn jobs(&self) -> MutexGuard<'_, HashMap<JobId, Entry>> {
        self.jobs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn current_models_dir(&self) -> PathBuf {
        self.models_dir
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    fn next_id(&self) -> JobId {
        let n = self.counter.fetch_add(1, Ordering::SeqCst);
        JobId(format!("{:x}{:04x}", now_ms(), n % 0x1_0000))
    }

    fn emit(&self, event: DownloadEvent) {
        // No subscriber is not an error.
        let _ = self.events.send(event);
    }

    fn job_total(&self, id: &JobId) -> u64 {
        self.jobs().get(id).map_or(0, |e| e.job.total_bytes())
    }

    async fn blocking<T, F>(&self, f: F) -> Result<T, DownloadError>
    where
        T: Send + 'static,
        F: FnOnce(&Database) -> Result<T, DownloadError> + Send + 'static,
    {
        let db = Arc::clone(&self.db);
        tokio::task::spawn_blocking(move || f(&db))
            .await
            .map_err(|e| DownloadError::Task(e.to_string()))?
    }

    async fn persist(&self, job: &DownloadJob, models_dir: &Path) -> Result<(), DownloadError> {
        let job = job.clone();
        let dir = models_dir.to_string_lossy().into_owned();
        self.blocking(move |db| Ok(downloads_repo::upsert(db, &job, &dir, now_ms())?))
            .await
    }

    /// Fails with `InsufficientDiskSpace` unless `bytes` plus the margin fit in `dir`'s volume.
    fn check_disk_space(&self, dir: &Path, bytes: u64) -> Result<(), DownloadError> {
        let needed = bytes.saturating_add(self.cfg.disk_margin_bytes);
        match (self.disk_space)(dir) {
            Some(space) if space.free < needed => Err(DownloadError::InsufficientDiskSpace {
                needed,
                available: space.free,
            }),
            _ => Ok(()),
        }
    }

    /// Updates a job's state, notifies subscribers and optionally persists it.
    async fn set_state(&self, id: &JobId, state: DownloadState, persist: bool) {
        let snapshot = {
            let mut jobs = self.jobs();
            let Some(entry) = jobs.get_mut(id) else {
                return;
            };
            entry.job.state = state;
            (entry.job.clone(), entry.models_dir.clone())
        };
        self.emit(DownloadEvent::Updated {
            job: snapshot.0.clone(),
        });
        if persist {
            // A failing write must not kill a running download; the state is rebuilt from the
            // files on the next launch.
            let _ = self.persist(&snapshot.0, &snapshot.1).await;
        }
    }

    /// Removes a job; `delete_files` also deletes its partial files.
    async fn remove(&self, id: &JobId, delete_files: bool) -> Result<(), DownloadError> {
        // Delete the files before the job leaves the list: once a job is gone from `list()`,
        // its partial files are gone too.
        let dir = self.jobs().get(id).map(|e| job_dir(&e.models_dir, id));
        if let (true, Some(dir)) = (delete_files, dir) {
            let _ = tokio::task::spawn_blocking(move || std::fs::remove_dir_all(dir)).await;
        }
        self.jobs().remove(id);
        let key = id.clone();
        self.blocking(move |db| Ok(downloads_repo::delete(db, &key)?))
            .await?;
        self.emit(DownloadEvent::Removed { id: id.clone() });
        Ok(())
    }

    /// Starts queued jobs while slots are free.
    fn schedule(self: &Arc<Self>) {
        let limit = self.concurrency.load(Ordering::SeqCst);
        let mut jobs = self.jobs();
        let running = jobs.values().filter(|e| e.control.is_some()).count();
        let mut queued: Vec<(i64, JobId)> = jobs
            .values()
            .filter(|e| e.control.is_none() && e.job.state == DownloadState::Queued)
            .map(|e| (e.job.created_at, e.job.id.clone()))
            .collect();
        queued.sort();
        for (_, id) in queued.into_iter().take(limit.saturating_sub(running)) {
            let (tx, rx) = watch::channel(Control::Run);
            if let Some(entry) = jobs.get_mut(&id) {
                entry.control = Some(tx);
            }
            let inner = Arc::clone(self);
            tokio::spawn(async move {
                let mut rx = rx;
                let result = inner.run_job(&id, &mut rx).await;
                inner.finish(&id, result).await;
            });
        }
    }

    /// Records how a worker ended and frees its slot.
    async fn finish(self: &Arc<Self>, id: &JobId, result: Result<Outcome, DownloadError>) {
        if let Some(entry) = self.jobs().get_mut(id) {
            entry.control = None;
        }
        match result {
            Ok(Outcome::Completed) => {
                tracing::info!(job = %id, "download completed");
                self.set_state(id, DownloadState::Completed, true).await;
            }
            Ok(Outcome::Paused { downloaded }) => {
                let total = self.job_total(id);
                self.set_state(id, DownloadState::Paused { downloaded, total }, true)
                    .await;
            }
            Ok(Outcome::Cancelled) => {
                let _ = self.remove(id, true).await;
            }
            Err(e) => {
                tracing::warn!(job = %id, error = %e, "download failed");
                self.set_state(id, DownloadState::Failed { error: e.into() }, true)
                    .await;
            }
        }
        self.schedule();
    }

    /// Downloads, verifies and installs every file of a job.
    async fn run_job(
        &self,
        id: &JobId,
        ctl: &mut watch::Receiver<Control>,
    ) -> Result<Outcome, DownloadError> {
        let (job, models_dir) = {
            let jobs = self.jobs();
            let entry = jobs
                .get(id)
                .ok_or_else(|| DownloadError::NotFound(id.0.clone()))?;
            (entry.job.clone(), entry.models_dir.clone())
        };
        let dir = job_dir(&models_dir, id);
        tokio::fs::create_dir_all(&dir).await?;
        let mut progress = engine::Progress::new(job.total_bytes(), self.cfg.progress_interval);
        // Absent for a new job and for jobs started before revisions were pinned.
        let mut pin = pin::Pin::load(&dir).await;
        for file in &job.files {
            match self
                .fetch_file(id, &job.repo_id, &dir, file, ctl, &mut progress, &mut pin)
                .await?
            {
                engine::Flow::Done => {}
                engine::Flow::Paused => {
                    return Ok(Outcome::Paused {
                        downloaded: progress.downloaded(),
                    })
                }
                engine::Flow::Cancelled => return Ok(Outcome::Cancelled),
            }
        }
        self.set_state(id, DownloadState::Verifying, false).await;
        self.install(&job, &models_dir, &dir).await?;
        Ok(Outcome::Completed)
    }

    /// Moves verified files to their final place and records the model.
    async fn install(
        &self,
        job: &DownloadJob,
        models_dir: &Path,
        dir: &Path,
    ) -> Result<(), DownloadError> {
        let target_root = models_dir.join(&job.repo_id);
        let mut installed = Vec::new();
        // `(verified file, final place)` of every part moved so far, to undo a failed install.
        let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
        for file in &job.files {
            let step = async {
                let rel = safe_relative(&file.path)?;
                let src = with_suffix(&dir.join(&rel), ".done");
                let dest = target_root.join(&rel);
                if let Some(parent) = dest.parent() {
                    tokio::fs::create_dir_all(parent).await?;
                }
                tokio::fs::rename(&src, &dest).await?;
                Ok::<_, DownloadError>((src, dest))
            }
            .await;
            match step {
                Ok((src, dest)) => {
                    installed.push(InstalledFile {
                        path: dest.to_string_lossy().into_owned(),
                        size: file.size,
                        sha256: file.sha256.clone(),
                    });
                    moved.push((src, dest));
                }
                Err(e) => {
                    // All or nothing: put the earlier parts back so a retry does not
                    // download them again and no half model stays in the models folder.
                    for (src, dest) in moved.iter().rev() {
                        let _ = tokio::fs::rename(dest, src).await;
                    }
                    return Err(e);
                }
            }
        }
        let first = installed
            .first()
            .map(|f| PathBuf::from(&f.path))
            .ok_or_else(|| DownloadError::InvalidInput("no files".into()))?;
        let metadata = match gguf::inspect_path(first).await {
            Ok(m) => m,
            Err(e) => {
                // Do not leave an unusable model on disk.
                for f in &installed {
                    let _ = tokio::fs::remove_file(&f.path).await;
                }
                return Err(e.into());
            }
        };
        let record = InstalledRecord {
            id: job.model_id(),
            repo_id: job.repo_id.clone(),
            quant: job.quant.clone(),
            display_name: display_name(&job.repo_id),
            total_bytes: job.total_bytes(),
            files: installed,
            metadata,
            available: true,
            installed_at: now_ms(),
            last_used_at: None,
            source: crate::models::ModelSource::Nido,
        };
        self.blocking(move |db| Ok(installed_models_repo::upsert(db, &record)?))
            .await?;
        let _ = tokio::fs::remove_dir_all(dir).await;
        Ok(())
    }
}

/// `<models_dir>/.downloads/<job_id>`.
pub(crate) fn job_dir(models_dir: &Path, id: &JobId) -> PathBuf {
    models_dir.join(INCOMPLETE_DIR).join(&id.0)
}

/// Appends `suffix` to the last component of `path`.
pub(crate) fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut s = path.as_os_str().to_os_string();
    s.push(suffix);
    PathBuf::from(s)
}

/// Bytes of `files` already present in `dir` (`.part` and `.done` files).
fn on_disk_bytes(dir: &Path, files: &[GgufFile]) -> u64 {
    files
        .iter()
        .filter_map(|f| safe_relative(&f.path).ok())
        .map(|rel| {
            let base = dir.join(rel);
            [".done", ".part"]
                .iter()
                .find_map(|s| std::fs::metadata(with_suffix(&base, s)).ok())
                .map_or(0, |m| m.len())
        })
        .sum()
}

/// Display name of a repository: its name without a trailing `-GGUF`.
fn display_name(repo_id: &str) -> String {
    let name = repo_id.rsplit('/').next().unwrap_or(repo_id);
    let trimmed = name
        .strip_suffix("-GGUF")
        .or_else(|| name.strip_suffix("-gguf"))
        .unwrap_or(name);
    trimmed.to_string()
}

/// Validates a repository file path: relative, no `..`, no empty or hidden-root components.
pub(crate) fn safe_relative(path: &str) -> Result<PathBuf, DownloadError> {
    let p = Path::new(path);
    let ok = !path.is_empty()
        && p.components().all(|c| matches!(c, Component::Normal(_)))
        && !path.contains('\\')
        && !path.contains('\0');
    if ok {
        Ok(p.to_path_buf())
    } else {
        Err(DownloadError::InvalidInput(format!(
            "unsafe file path `{path}`"
        )))
    }
}

fn validate_request(repo_id: &str, files: &[GgufFile]) -> Result<(), DownloadError> {
    if !crate::catalog::is_valid_repo_id(repo_id) || repo_id.starts_with('.') {
        return Err(DownloadError::InvalidInput(format!(
            "invalid repository id `{repo_id}`"
        )));
    }
    if files.is_empty() {
        return Err(DownloadError::InvalidInput("no files to download".into()));
    }
    for f in files {
        safe_relative(&f.path)?;
        if !f.path.to_ascii_lowercase().ends_with(".gguf") {
            return Err(DownloadError::InvalidInput(format!(
                "`{}` is not a GGUF file",
                f.path
            )));
        }
    }
    Ok(())
}
