//! Installed-model operations: listing with ratings, deletion, reconciliation, disk usage.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use super::import::{scan_stores, FoundModel, ImportError, StoreRoots};
use super::{
    DiskUsage, ImportCandidate, ImportResult, ImportScan, InstalledModel, InstalledRecord,
};
use crate::error::{AppError, ErrorCode};
use crate::estimate::{estimate, EstimateEnv, EstimateInput, KvCacheType};
use crate::storage::{installed_models_repo, Database, StorageError};

/// Name of the folder holding in-flight downloads, inside the models folder.
pub const INCOMPLETE_DIR: &str = ".downloads";

/// Free and total bytes of the volume holding a path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiskSpace {
    /// Bytes available to the user.
    pub free: u64,
    /// Capacity of the volume.
    pub total: u64,
}

/// Returns the disk space around a path (injected so tests can fake it).
pub type DiskSpaceFn = Arc<dyn Fn(&Path) -> Option<DiskSpace> + Send + Sync>;

/// Disk space of the volume holding `path`, using the longest matching mount point.
pub fn system_disk_space(path: &Path) -> Option<DiskSpace> {
    // The folder may not exist yet: walk up to the nearest existing ancestor.
    let mut probe = path.to_path_buf();
    let resolved = loop {
        if let Ok(p) = probe.canonicalize() {
            break p;
        }
        if !probe.pop() {
            return None;
        }
    };
    let disks = sysinfo::Disks::new_with_refreshed_list().ok()?;
    disks
        .iter()
        .filter_map(|disk| {
            let mount = disk.mount_point();
            // Windows canonical paths use a verbatim prefix, while sysinfo returns DOS paths.
            #[cfg(windows)]
            let mount = mount.canonicalize().ok()?;
            resolved
                .starts_with(mount.as_os_str())
                .then_some((mount.as_os_str().len(), disk))
        })
        .max_by_key(|(len, _)| *len)
        .map(|(_, disk)| DiskSpace {
            free: disk.available_space(),
            total: disk.total_space(),
        })
}

/// Errors raised by [`ModelsService`].
#[derive(Debug, thiserror::Error)]
pub enum ModelsError {
    /// The model is not installed.
    #[error("model `{0}` is not installed")]
    NotFound(String),
    /// Database failure.
    #[error(transparent)]
    Storage(#[from] StorageError),
    /// File system failure.
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    /// Windows refused deletion because another process has the file open.
    #[error("model file is in use; close the application using it and retry: {0}")]
    FileInUse(String),
    /// A background task failed.
    #[error("task failed: {0}")]
    Task(String),
    /// Import of something the last scan did not list.
    #[error(transparent)]
    Import(#[from] ImportError),
}

impl From<ModelsError> for AppError {
    fn from(err: ModelsError) -> Self {
        let details = if matches!(&err, ModelsError::FileInUse(_)) {
            "model_file_in_use".to_string()
        } else {
            err.to_string()
        };
        match err {
            ModelsError::NotFound(_) => AppError::new(ErrorCode::NotFound, "Model not found"),
            ModelsError::Storage(e) => AppError::from(e),
            ModelsError::Io(_) => AppError::new(ErrorCode::Io, "File operation failed"),
            ModelsError::FileInUse(_) => AppError::new(
                ErrorCode::Io,
                "Model file is in use; close the application using it and retry",
            ),
            ModelsError::Task(_) => AppError::new(ErrorCode::Unknown, "Background task failed"),
            ModelsError::Import(_) => {
                AppError::new(ErrorCode::InvalidInput, "Scan again before importing")
            }
        }
        .with_details(details)
    }
}

/// Installed-model service. Cheap to clone.
#[derive(Clone)]
pub struct ModelsService {
    db: Arc<Database>,
    disk_space: DiskSpaceFn,
    /// Whether each model has a thinking switch, by model id (reading the chat template means
    /// parsing the whole GGUF header, so it is done once per model and session).
    thinking: Arc<Mutex<HashMap<String, bool>>>,
    /// Models found by the last scan, by key: only these can be imported.
    scanned: Arc<Mutex<HashMap<String, FoundModel>>>,
}

impl ModelsService {
    /// Creates the service with the real disk-space probe.
    pub fn new(db: Arc<Database>) -> Self {
        Self::with_disk_space(db, Arc::new(system_disk_space))
    }

    /// Creates the service with a custom disk-space probe (tests).
    pub fn with_disk_space(db: Arc<Database>, disk_space: DiskSpaceFn) -> Self {
        Self {
            db,
            disk_space,
            thinking: Arc::default(),
            scanned: Arc::default(),
        }
    }

    async fn blocking<T, F>(&self, f: F) -> Result<T, ModelsError>
    where
        T: Send + 'static,
        F: FnOnce(&Database) -> Result<T, ModelsError> + Send + 'static,
    {
        let db = Arc::clone(&self.db);
        tokio::task::spawn_blocking(move || f(&db))
            .await
            .map_err(|e| ModelsError::Task(e.to_string()))?
    }

    /// Lists installed models, rated against `env` at `context_length` when `env` is known.
    pub async fn list(
        &self,
        env: Option<EstimateEnv>,
        context_length: u32,
    ) -> Result<Vec<InstalledModel>, ModelsError> {
        let cache = Arc::clone(&self.thinking);
        let rows = self
            .blocking(move |db| {
                let records = installed_models_repo::list(db)?;
                Ok(records
                    .into_iter()
                    .map(|r| {
                        let thinking = r.available && thinking_support(&cache, &r);
                        (r, thinking)
                    })
                    .collect::<Vec<_>>())
            })
            .await?;
        Ok(rows
            .into_iter()
            .map(|(r, thinking)| to_dto(r, thinking, env.as_ref(), context_length))
            .collect())
    }

    /// Estimates every available installed model against `env` from the metadata stored at
    /// install time: no network access, unlike the catalog estimates.
    pub async fn estimate_installed(
        &self,
        env: EstimateEnv,
        context_length: u32,
    ) -> Result<Vec<super::InstalledEstimate>, ModelsError> {
        let records = self
            .blocking(|db| Ok(installed_models_repo::list(db)?))
            .await?;
        Ok(records
            .into_iter()
            .filter(|r| r.available)
            .filter_map(|r| {
                let estimate = estimate(
                    &EstimateInput {
                        metadata: &r.metadata,
                        weights_bytes: r.total_bytes,
                        context_length,
                        kv_cache_type: KvCacheType::F16,
                        is_approximate: false,
                    },
                    &env,
                )
                .ok()?;
                Some(super::InstalledEstimate {
                    model_id: r.id,
                    estimate,
                })
            })
            .collect())
    }

    /// Scans the known stores (and `roots.custom`) for GGUF files that could be imported. The
    /// result is remembered: [`Self::import`] only accepts keys from the latest scan.
    pub async fn scan_importable(
        &self,
        roots: StoreRoots,
        env: Option<EstimateEnv>,
        context_length: u32,
    ) -> Result<ImportScan, ModelsError> {
        let (report, registered) = self
            .blocking(move |db| {
                let report = scan_stores(&roots);
                let registered: Vec<std::path::PathBuf> = installed_models_repo::list(db)?
                    .iter()
                    .flat_map(|r| r.files.iter().map(|f| real_path(&f.path)))
                    .collect();
                Ok((report, registered))
            })
            .await?;
        let candidates = report
            .found
            .iter()
            .map(|m| {
                let rating = env.as_ref().and_then(|env| {
                    estimate(
                        &EstimateInput {
                            metadata: &m.metadata,
                            weights_bytes: m.total_bytes,
                            context_length,
                            kv_cache_type: KvCacheType::F16,
                            is_approximate: false,
                        },
                        env,
                    )
                    .ok()
                    .map(|e| e.rating)
                });
                ImportCandidate {
                    key: m.key.clone(),
                    source: m.source,
                    display_name: m.display_name.clone(),
                    repo_id: m.repo_id.clone(),
                    quant: m.quant.clone(),
                    part_count: u32::try_from(m.files.len()).unwrap_or(u32::MAX),
                    total_bytes: m.total_bytes,
                    architecture: m.metadata.architecture.clone(),
                    size_label: m.metadata.size_label.clone(),
                    context_length: m.metadata.context_length,
                    rating,
                    already_imported: registered.contains(&real_path(&m.key)),
                }
            })
            .collect();
        if let Ok(mut scanned) = self.scanned.lock() {
            *scanned = report
                .found
                .into_iter()
                .map(|m| (m.key.clone(), m))
                .collect();
        }
        Ok(ImportScan {
            candidates,
            skipped: u32::try_from(report.skipped).unwrap_or(u32::MAX),
        })
    }

    /// Registers models found by the last scan, in place: nothing is copied or moved. Files
    /// that vanished since the scan are skipped.
    pub async fn import(&self, keys: Vec<String>) -> Result<ImportResult, ModelsError> {
        let found: Vec<FoundModel> = {
            let scanned = self
                .scanned
                .lock()
                .map_err(|_| ModelsError::Task("lock poisoned".into()))?;
            keys.iter()
                .map(|k| {
                    scanned
                        .get(k)
                        .cloned()
                        .ok_or_else(|| ImportError::UnknownCandidate(k.clone()))
                })
                .collect::<Result<_, _>>()?
        };
        self.blocking(move |db| {
            let mut imported = Vec::new();
            for m in found {
                let intact = m
                    .files
                    .iter()
                    .all(|f| std::fs::metadata(&f.path).is_ok_and(|md| md.len() == f.size));
                if !intact {
                    continue;
                }
                installed_models_repo::upsert(
                    db,
                    &InstalledRecord {
                        id: m.id.clone(),
                        repo_id: m.repo_id,
                        quant: m.quant,
                        display_name: m.display_name,
                        files: m.files,
                        total_bytes: m.total_bytes,
                        metadata: m.metadata,
                        available: true,
                        installed_at: crate::ids::now_ms(),
                        last_used_at: None,
                        source: m.source,
                    },
                )?;
                imported.push(m.id);
            }
            Ok(ImportResult { imported })
        })
        .await
    }

    /// Reads one installed model record.
    pub async fn get(&self, id: &str) -> Result<InstalledRecord, ModelsError> {
        let key = id.to_string();
        self.blocking(move |db| {
            installed_models_repo::get(db, &key)?.ok_or(ModelsError::NotFound(key))
        })
        .await
    }

    /// Path of the first file of a model (what "Reveal in Finder" selects).
    pub async fn first_file_path(&self, id: &str) -> Result<PathBuf, ModelsError> {
        let record = self.get(id).await?;
        record
            .files
            .first()
            .map(|f| PathBuf::from(&f.path))
            .ok_or_else(|| ModelsError::NotFound(id.to_string()))
    }

    /// Deletes a model: its files, then its row. All files are staged (renamed) before any is
    /// removed, so a locked shard leaves the model fully intact and its record kept. Imported models (any source but `nido`) are
    /// only unregistered: their files belong to another application and are never touched. Empty parent folders are removed up to (not
    /// including) `models_dir`. Missing files are ignored.
    pub async fn delete(&self, id: &str, models_dir: &Path) -> Result<(), ModelsError> {
        let record = self.get(id).await?;
        let models_dir = models_dir.to_path_buf();
        let key = id.to_string();
        self.blocking(move |db| {
            if record.source.is_imported() {
                installed_models_repo::delete(db, &key)?;
                return Ok(());
            }
            // Stage every file first (rename to a sibling name): a locked or undeletable shard
            // fails here, before anything is removed, and the staged files are put back.
            let mut staged: Vec<(PathBuf, PathBuf)> = Vec::new();
            for f in &record.files {
                let path = PathBuf::from(&f.path);
                let mut name = path.as_os_str().to_os_string();
                name.push(".nido-deleting");
                let tmp = PathBuf::from(name);
                match std::fs::rename(&path, &tmp) {
                    Ok(()) => staged.push((path, tmp)),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(e) => {
                        for (original, tmp) in staged.iter().rev() {
                            let _ = std::fs::rename(tmp, original);
                        }
                        return Err(delete_error(&path, e));
                    }
                }
            }
            for (original, tmp) in &staged {
                match std::fs::remove_file(tmp) {
                    Ok(()) => {}
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(e) => return Err(delete_error(original, e)),
                }
            }
            for f in &record.files {
                prune_empty_parents(Path::new(&f.path), &models_dir);
            }
            installed_models_repo::delete(db, &key)?;
            Ok(())
        })
        .await
    }

    /// Reconciles the table with the disk: models whose files are missing or have a different
    /// size are flagged unavailable (and back to available when they reappear). Never deletes
    /// user files. Returns the number of unavailable models.
    pub async fn reconcile(&self) -> Result<usize, ModelsError> {
        self.blocking(|db| {
            let mut missing = 0;
            for r in installed_models_repo::list(db)? {
                let ok = r
                    .files
                    .iter()
                    .all(|f| std::fs::metadata(&f.path).is_ok_and(|m| m.len() == f.size));
                if ok != r.available {
                    installed_models_repo::set_available(db, &r.id, ok)?;
                }
                if !ok {
                    missing += 1;
                }
            }
            Ok(missing)
        })
        .await
    }

    /// Disk usage of the models folder.
    pub async fn disk_usage(&self, models_dir: &Path) -> Result<DiskUsage, ModelsError> {
        let records = self
            .blocking(|db| Ok(installed_models_repo::list(db)?))
            .await?;
        let models_bytes = records
            .iter()
            .filter(|r| r.available)
            .map(|r| r.total_bytes)
            .sum();
        let dir = models_dir.to_path_buf();
        let incomplete_dir = dir.join(INCOMPLETE_DIR);
        let incomplete_bytes = tokio::task::spawn_blocking(move || dir_size(&incomplete_dir))
            .await
            .map_err(|e| ModelsError::Task(e.to_string()))?;
        let space = (self.disk_space)(models_dir);
        Ok(DiskUsage {
            directory: models_dir.to_string_lossy().into_owned(),
            models_bytes,
            incomplete_bytes,
            free_bytes: space.map_or(0, |s| s.free),
            total_bytes: space.map_or(0, |s| s.total),
        })
    }
}

/// Canonical form of a path for comparisons (the path itself when it cannot be resolved).
fn real_path(path: &str) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| PathBuf::from(path))
}

/// Cached "has a thinking switch" answer for a model (reads the file once).
fn thinking_support(cache: &Mutex<HashMap<String, bool>>, record: &InstalledRecord) -> bool {
    if let Some(known) = cache.lock().ok().and_then(|c| c.get(&record.id).copied()) {
        return known;
    }
    let found = record
        .files
        .first()
        .is_some_and(|f| crate::gguf::supports_thinking(Path::new(&f.path)));
    if let Ok(mut c) = cache.lock() {
        c.insert(record.id.clone(), found);
    }
    found
}

fn to_dto(
    r: InstalledRecord,
    supports_thinking: bool,
    env: Option<&EstimateEnv>,
    context_length: u32,
) -> InstalledModel {
    let rating = env.and_then(|env| {
        estimate(
            &EstimateInput {
                metadata: &r.metadata,
                weights_bytes: r.total_bytes,
                context_length,
                kv_cache_type: KvCacheType::F16,
                is_approximate: false,
            },
            env,
        )
        .ok()
        .map(|e| e.rating)
    });
    InstalledModel {
        id: r.id,
        repo_id: r.repo_id,
        quant: r.quant,
        display_name: r.display_name,
        files: r.files,
        total_bytes: r.total_bytes,
        architecture: r.metadata.architecture,
        size_label: r.metadata.size_label,
        context_length: r.metadata.context_length,
        available: r.available,
        installed_at: r.installed_at,
        last_used_at: r.last_used_at,
        rating,
        supports_thinking,
        source: r.source,
    }
}

/// Maps an I/O error from deleting a model file; on Windows, sharing violations (32, 33) and
/// access denied (5) mean another process holds the file.
fn delete_error(path: &Path, e: std::io::Error) -> ModelsError {
    #[cfg(windows)]
    if matches!(e.raw_os_error(), Some(5 | 32 | 33)) {
        return ModelsError::FileInUse(path.display().to_string());
    }
    let _ = path;
    e.into()
}

/// Removes empty directories from `file`'s parent upwards, stopping at `root`.
fn prune_empty_parents(file: &Path, root: &Path) {
    let mut dir = file.parent();
    while let Some(d) = dir {
        if d == root || !d.starts_with(root) {
            break;
        }
        // `remove_dir` only succeeds on empty directories.
        if std::fs::remove_dir(d).is_err() {
            break;
        }
        dir = d.parent();
    }
}

/// Total size of the regular files below `path` (0 if it does not exist).
pub fn dir_size(path: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(path) else {
        return 0;
    };
    entries
        .flatten()
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => dir_size(&e.path()),
            Ok(t) if t.is_file() => e.metadata().map_or(0, |m| m.len()),
            _ => 0,
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::installed_models_repo::tests::record;

    fn service() -> (ModelsService, Arc<Database>) {
        let db = Arc::new(Database::open_in_memory().unwrap());
        let fake: DiskSpaceFn = Arc::new(|_| {
            Some(DiskSpace {
                free: 1000,
                total: 5000,
            })
        });
        (ModelsService::with_disk_space(Arc::clone(&db), fake), db)
    }

    fn write_model(dir: &Path, id: &str, size: usize) -> InstalledRecord {
        let mut r = record(id, 1);
        let path = dir.join("a").join("b").join("x.gguf");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, vec![0u8; size]).unwrap();
        r.files[0].path = path.to_string_lossy().into_owned();
        r.files[0].size = size as u64;
        r.total_bytes = size as u64;
        r
    }

    #[test]
    fn file_in_use_converts_to_actionable_error_marker() {
        let error: AppError = ModelsError::FileInUse("model.gguf".into()).into();
        assert_eq!(error.code, ErrorCode::Io);
        assert_eq!(error.details.as_deref(), Some("model_file_in_use"));
    }

    #[tokio::test]
    async fn delete_removes_files_and_empty_parents_only() {
        let tmp = tempfile::tempdir().unwrap();
        let (svc, db) = service();
        let deep = tmp.path().join("deep".repeat(40)).join("deep".repeat(40));
        let r = write_model(&deep, "a/b:Q4_K_M", 10);
        installed_models_repo::upsert(&db, &r).unwrap();
        std::fs::create_dir_all(tmp.path().join("keep")).unwrap();
        svc.delete("a/b:Q4_K_M", &deep).await.unwrap();
        assert!(!deep.join("a").exists(), "empty parents are pruned");
        assert!(tmp.path().join("keep").exists());
        assert!(tmp.path().exists());
        assert!(matches!(
            svc.get("a/b:Q4_K_M").await,
            Err(ModelsError::NotFound(_))
        ));
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn delete_reports_file_in_use_and_keeps_record() {
        use std::os::windows::fs::OpenOptionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let (svc, db) = service();
        let r = write_model(tmp.path(), "a/b:Q4_K_M", 10);
        installed_models_repo::upsert(&db, &r).unwrap();
        let lock = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&r.files[0].path)
            .unwrap();
        assert!(matches!(
            svc.delete("a/b:Q4_K_M", tmp.path()).await,
            Err(ModelsError::FileInUse(_))
        ));
        assert!(svc.get("a/b:Q4_K_M").await.is_ok());
        drop(lock);
        svc.delete("a/b:Q4_K_M", tmp.path()).await.unwrap();
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn delete_split_model_with_undeletable_shard_removes_nothing() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let (svc, db) = service();
        let mut r = record("a/b:Q4_K_M", 1);
        let second = r.files[0].clone();
        r.files.push(second);
        let d1 = tmp.path().join("one");
        let d2 = tmp.path().join("two");
        std::fs::create_dir_all(&d1).unwrap();
        std::fs::create_dir_all(&d2).unwrap();
        for (f, dir) in r.files.iter_mut().zip([&d1, &d2]) {
            let p = dir.join("shard.gguf");
            std::fs::write(&p, [0u8; 4]).unwrap();
            f.path = p.to_string_lossy().into_owned();
            f.size = 4;
        }
        installed_models_repo::upsert(&db, &r).unwrap();
        std::fs::set_permissions(&d2, std::fs::Permissions::from_mode(0o555)).unwrap();
        let probe = d2.join("probe");
        if std::fs::write(&probe, b"").is_ok() {
            // Permissions are not enforced (running as root): nothing to assert.
            std::fs::set_permissions(&d2, std::fs::Permissions::from_mode(0o755)).unwrap();
            return;
        }
        let result = svc.delete("a/b:Q4_K_M", tmp.path()).await;
        std::fs::set_permissions(&d2, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(result.is_err());
        assert!(svc.get("a/b:Q4_K_M").await.is_ok(), "record is kept");
        for f in &r.files {
            assert!(Path::new(&f.path).exists(), "no shard is removed");
        }
        assert!(!d1.join("shard.gguf.nido-deleting").exists());
    }

    #[tokio::test]
    async fn delete_keeps_folders_with_other_files() {
        let tmp = tempfile::tempdir().unwrap();
        let (svc, db) = service();
        let r = write_model(tmp.path(), "a/b:Q4_K_M", 10);
        installed_models_repo::upsert(&db, &r).unwrap();
        std::fs::write(tmp.path().join("a/b/notes.txt"), "mine").unwrap();
        svc.delete("a/b:Q4_K_M", tmp.path()).await.unwrap();
        assert!(tmp.path().join("a/b/notes.txt").exists());
    }

    #[tokio::test]
    async fn reconcile_flags_missing_files_without_deleting() {
        let tmp = tempfile::tempdir().unwrap();
        let (svc, db) = service();
        let r = write_model(tmp.path(), "a/b:Q4_K_M", 10);
        installed_models_repo::upsert(&db, &r).unwrap();
        assert_eq!(svc.reconcile().await.unwrap(), 0);
        std::fs::remove_file(&r.files[0].path).unwrap();
        assert_eq!(svc.reconcile().await.unwrap(), 1);
        assert!(!svc.get(&r.id).await.unwrap().available);
        std::fs::write(&r.files[0].path, vec![0u8; 10]).unwrap();
        assert_eq!(svc.reconcile().await.unwrap(), 0);
        assert!(svc.get(&r.id).await.unwrap().available);
        // A truncated file counts as missing.
        std::fs::write(&r.files[0].path, vec![0u8; 3]).unwrap();
        assert_eq!(svc.reconcile().await.unwrap(), 1);
        assert!(std::path::Path::new(&r.files[0].path).exists());
    }

    #[tokio::test]
    async fn disk_usage_counts_models_and_incomplete() {
        let tmp = tempfile::tempdir().unwrap();
        let (svc, db) = service();
        installed_models_repo::upsert(&db, &write_model(tmp.path(), "a/b:Q4_K_M", 10)).unwrap();
        std::fs::create_dir_all(tmp.path().join(INCOMPLETE_DIR).join("j1")).unwrap();
        std::fs::write(tmp.path().join(INCOMPLETE_DIR).join("j1/x.part"), [0u8; 7]).unwrap();
        let u = svc.disk_usage(tmp.path()).await.unwrap();
        assert_eq!(u.models_bytes, 10);
        assert_eq!(u.incomplete_bytes, 7);
        assert_eq!((u.free_bytes, u.total_bytes), (1000, 5000));
    }

    #[tokio::test]
    async fn list_rates_models_when_env_is_known() {
        let (svc, db) = service();
        installed_models_repo::upsert(&db, &record("a/b:Q4_K_M", 1)).unwrap();
        let none = svc.list(None, 8192).await.unwrap();
        assert_eq!(none[0].rating, None);
        let env = EstimateEnv {
            budget_bytes: 8 << 30,
            bandwidth_gbps: Some(100.0),
            efficiency: crate::estimate::EFFICIENCY,
            discrete: None,
        };
        let rated = svc.list(Some(env), 8192).await.unwrap();
        assert!(rated[0].rating.is_some());
        assert_eq!(rated[0].architecture, "llama");
    }

    #[tokio::test]
    async fn live_estimates_use_stored_metadata_and_skip_missing_models() {
        let (svc, db) = service();
        installed_models_repo::upsert(&db, &record("a/b:Q4_K_M", 1)).unwrap();
        let mut gone = record("a/c:Q4_K_M", 2);
        gone.available = false;
        installed_models_repo::upsert(&db, &gone).unwrap();
        let roomy = EstimateEnv {
            budget_bytes: 8 << 30,
            bandwidth_gbps: Some(100.0),
            efficiency: crate::estimate::EFFICIENCY,
            discrete: None,
        };
        let tight = EstimateEnv {
            budget_bytes: 1,
            ..roomy
        };
        let ok = svc.estimate_installed(roomy, 4096).await.unwrap();
        assert_eq!(ok.len(), 1);
        assert_eq!(ok[0].model_id, "a/b:Q4_K_M");
        assert_ne!(ok[0].estimate.rating, crate::estimate::Rating::WontFit);
        let none = svc.estimate_installed(tight, 4096).await.unwrap();
        assert_eq!(none[0].estimate.rating, crate::estimate::Rating::WontFit);
    }

    #[test]
    fn system_disk_space_finds_a_volume() {
        let tmp = tempfile::tempdir().unwrap();
        let s = system_disk_space(&tmp.path().join("not/yet/created")).unwrap();
        assert!(s.total >= s.free && s.total > 0);
    }

    fn tiny_gguf() -> Vec<u8> {
        use crate::gguf::test_util::{GgufBuilder, V};
        GgufBuilder::new(3)
            .kv("general.architecture", V::Str("llama".into()))
            .kv("llama.block_count", V::U32(2))
            .kv("llama.embedding_length", V::U32(64))
            .kv("llama.attention.head_count", V::U32(4))
            .build()
    }

    #[tokio::test]
    async fn import_registers_in_place_and_delete_only_unregisters() {
        let tmp = tempfile::tempdir().unwrap();
        let store = tmp
            .path()
            .join("deep".repeat(40))
            .join("deep".repeat(40))
            .join("store");
        let file = store.join("pub/repo/m-Q4_K_M.gguf");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, tiny_gguf()).unwrap();
        let models_dir = tmp.path().join("nido-models");
        std::fs::create_dir_all(&models_dir).unwrap();
        let (svc, db) = service();

        let roots = StoreRoots {
            custom: Some(store.clone()),
            ..StoreRoots::default()
        };
        let scan = svc
            .scan_importable(roots.clone(), None, 4096)
            .await
            .unwrap();
        assert_eq!(scan.candidates.len(), 1);
        assert!(!scan.candidates[0].already_imported);
        let key = scan.candidates[0].key.clone();
        assert!(svc.import(vec!["/etc/passwd".into()]).await.is_err());

        let result = svc.import(vec![key]).await.unwrap();
        let id = result.imported[0].clone();
        let record = svc.get(&id).await.unwrap();
        assert!(record.source.is_imported());
        assert_eq!(
            Path::new(&record.files[0].path),
            file.as_path(),
            "registered in place"
        );
        assert_eq!(
            std::fs::read_dir(&models_dir).unwrap().count(),
            0,
            "nothing is copied into the models folder"
        );
        let again = svc.scan_importable(roots, None, 4096).await.unwrap();
        assert!(again.candidates[0].already_imported);

        // Even when the models folder contains the files, deleting must not remove them.
        svc.delete(&id, &store).await.unwrap();
        assert!(file.exists(), "imported files are never deleted");
        assert!(matches!(svc.get(&id).await, Err(ModelsError::NotFound(_))));
        assert!(installed_models_repo::get(&db, &id).unwrap().is_none());
    }
}
