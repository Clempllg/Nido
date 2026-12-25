//! Hugging Face catalog: search, repository details, estimates, quick ratings and
//! recommendations (SPEC §4.4), with a SQLite cache for offline use.

mod approx;
mod cache;
pub mod hf_client;
mod models;
pub mod rate_limit;
mod recommend;
mod snapshot;

use std::collections::HashMap;
use std::future::Future;
use std::sync::Arc;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;

pub use approx::{
    approximate_metadata, bits_per_weight, infer_params_billions, params_from_variants,
};
pub use cache::{
    jittered_ttl_ms, CatalogCache, Clock, Entry, DETAILS_TTL_MS, FOREVER_MS, JITTER_FLOOR_PERCENT,
    SEARCH_TTL_MS,
};
pub use hf_client::{
    extract_cursor, is_commit_sha, is_valid_repo_id, parse_link_next, parse_model_info,
    parse_search, parse_size_from_name, parse_tree, strip_front_matter, HfClient, HfError,
    PinnedResolve, RepoInfo, RetryPolicy, HF_BASE_URL, MAX_CONCURRENT_REQUESTS,
};
pub use models::{
    GgufFile, ModelDetails, ModelFormat, ModelSummary, Page, QuantVariant, QuickRating,
    RecommendationSection, RecommendedModel, SearchQuery, SearchSort, SectionId, VariantEstimate,
};
pub use recommend::{seeds, RefreshPolicy, RefreshReport, Seeds};
pub use snapshot::{Snapshot, SnapshotFile};

use crate::error::{AppError, ErrorCode};
use crate::estimate::{
    best_variant, estimate, Estimate, EstimateEnv, EstimateError, EstimateInput, KvCacheType,
    Quant, Rating,
};
use crate::gguf::{inspect_resolved_url, GgufError, GgufMetadata};
use crate::hardware::{HardwareError, HardwareService};
use crate::storage::{Database, StorageError};

/// Errors raised by the catalog service.
#[derive(Debug, thiserror::Error)]
pub enum CatalogError {
    /// Hugging Face client error.
    #[error(transparent)]
    Hf(#[from] HfError),
    /// Cache or database error.
    #[error(transparent)]
    Storage(#[from] StorageError),
    /// GGUF header could not be read.
    #[error(transparent)]
    Gguf(#[from] GgufError),
    /// Estimate could not be computed.
    #[error(transparent)]
    Estimate(#[from] EstimateError),
    /// Hardware could not be detected.
    #[error(transparent)]
    Hardware(#[from] HardwareError),
    /// The requested variant does not exist in the repository.
    #[error("{0} not found")]
    NotFound(String),
    /// The repository is gated and no Hugging Face token is configured.
    #[error("repository `{0}` is gated and needs a Hugging Face token")]
    Gated(String),
    /// A cached JSON value could not be (de)serialized.
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    /// A background task failed.
    #[error("task failed: {0}")]
    Task(String),
}

impl From<CatalogError> for AppError {
    fn from(err: CatalogError) -> Self {
        let details = err.to_string();
        let (code, message) = match &err {
            CatalogError::Hf(HfError::Offline(_) | HfError::Network(_)) => {
                (ErrorCode::NetworkUnavailable, "Hugging Face is unreachable")
            }
            CatalogError::Hf(HfError::RateLimited) => {
                (ErrorCode::HfRateLimited, "Hugging Face rate limit reached")
            }
            CatalogError::Hf(HfError::Response(reason)) => match reason {
                hf_client::HfResponseError::Gated => {
                    (ErrorCode::HfGated, "This repository requires access")
                }
                hf_client::HfResponseError::Unavailable => (
                    ErrorCode::HfUnavailable,
                    "Repository unavailable or private",
                ),
                hf_client::HfResponseError::NotFound => {
                    (ErrorCode::NotFound, "Requested item not found")
                }
                hf_client::HfResponseError::Disabled => {
                    (ErrorCode::HfDisabled, "Repository is disabled")
                }
                hf_client::HfResponseError::Egress => {
                    (ErrorCode::HfEgressLimit, "Repository egress limit reached")
                }
                hf_client::HfResponseError::Unauthorized => {
                    (ErrorCode::HfUnauthorized, "Hugging Face denied access")
                }
                hf_client::HfResponseError::RateLimited => {
                    (ErrorCode::HfRateLimited, "Hugging Face rate limit reached")
                }
                hf_client::HfResponseError::Status(_) => (
                    ErrorCode::NetworkUnavailable,
                    "Unexpected Hugging Face response",
                ),
            },
            CatalogError::Hf(HfError::Unauthorized(_)) => (
                ErrorCode::HfUnauthorized,
                "Hugging Face denied access to this repository",
            ),
            CatalogError::Gated(_) => (
                ErrorCode::HfGated,
                "This repository requires access on Hugging Face",
            ),
            CatalogError::Hf(HfError::NotFound(_)) | CatalogError::NotFound(_) => {
                (ErrorCode::NotFound, "Model not found")
            }
            CatalogError::Hf(_) => (
                ErrorCode::NetworkUnavailable,
                "Unexpected Hugging Face response",
            ),
            CatalogError::Gguf(_) => (ErrorCode::InvalidGguf, "Could not read the GGUF header"),
            CatalogError::Estimate(_) => (ErrorCode::InvalidGguf, "Invalid model metadata"),
            CatalogError::Hardware(_) => (
                ErrorCode::HardwareDetectionFailed,
                "Hardware detection failed",
            ),
            CatalogError::Storage(_) => (ErrorCode::Database, "Catalog cache failure"),
            CatalogError::Json(_) | CatalogError::Task(_) => {
                (ErrorCode::Unknown, "Catalog operation failed")
            }
        };
        AppError::new(code, message).with_details(details)
    }
}

/// Cached payload of one search page.
#[derive(Serialize, Deserialize)]
struct CachedPage {
    items: Vec<ModelSummary>,
    next_cursor: Option<String>,
}

struct Inner {
    hf: HfClient,
    cache: CatalogCache,
    hardware: Arc<HardwareService>,
    /// Per-key locks so concurrent callers share one GGUF header fetch.
    locks: Mutex<HashMap<String, Arc<Mutex<()>>>>,
    /// Bundled recommended-repository metadata served before any network request.
    snapshot: Snapshot,
    /// Pacing of the background refresh of recommended repositories.
    refresh: RefreshPolicy,
    /// True while a background refresh pass runs (one at a time).
    refreshing: std::sync::atomic::AtomicBool,
}

/// Catalog service. Cheap to clone.
#[derive(Clone)]
pub struct CatalogService {
    inner: Arc<Inner>,
}

impl CatalogService {
    /// Creates the service.
    pub fn new(db: Arc<Database>, hardware: Arc<HardwareService>, hf: HfClient) -> Self {
        Self::with_cache(CatalogCache::new(db), hardware, hf)
    }

    /// Creates the service with an explicit cache (tests inject a clock).
    pub fn with_cache(cache: CatalogCache, hardware: Arc<HardwareService>, hf: HfClient) -> Self {
        Self {
            inner: Arc::new(Inner {
                hf,
                cache,
                hardware,
                locks: Mutex::new(HashMap::new()),
                snapshot: Snapshot::bundled().clone(),
                refresh: RefreshPolicy::default(),
                refreshing: std::sync::atomic::AtomicBool::new(false),
            }),
        }
    }

    /// Replaces the bundled snapshot and the refresh pacing (tests, CLI). Call right after
    /// construction, before the service is cloned.
    ///
    /// # Panics
    /// If the service was already cloned.
    #[must_use]
    pub fn with_recommendation_options(
        mut self,
        snapshot: Snapshot,
        refresh: RefreshPolicy,
    ) -> Self {
        let inner = Arc::get_mut(&mut self.inner).expect("configure before cloning the service");
        inner.snapshot = snapshot;
        inner.refresh = refresh;
        self
    }

    /// The Hugging Face client (for the CLI and future download code).
    pub fn hf(&self) -> &HfClient {
        &self.inner.hf
    }

    pub(crate) fn cache(&self) -> &CatalogCache {
        &self.inner.cache
    }

    /// Returns a fresh cached value, or fetches and caches it; falls back to an expired
    /// cached value (second tuple element `true`) when the fetch fails transiently.
    async fn cached<T, F, Fut>(
        &self,
        key: &str,
        ttl_ms: i64,
        fetch: F,
    ) -> Result<(T, bool), CatalogError>
    where
        T: Serialize + DeserializeOwned + Send + 'static,
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<T, HfError>>,
    {
        let cache = self.cache();
        let entry = cache.get::<T>(key).await?;
        let stale_entry = match entry {
            Some(e) if e.is_fresh(ttl_ms, cache.now_ms()) => return Ok((e.value, false)),
            other => other,
        };
        match fetch().await {
            Ok(value) => {
                // A failing cache write must not fail the request.
                let _ = cache.put(key, &value).await;
                Ok((value, false))
            }
            Err(e) if e.is_transient() => match stale_entry {
                Some(old) => Ok((old.value, true)),
                None => Err(e.into()),
            },
            Err(e) => Err(e.into()),
        }
    }

    async fn env(&self) -> Result<EstimateEnv, CatalogError> {
        let profile = self.inner.hardware.profile().await?;
        Ok(EstimateEnv::from_profile(&profile, None, 0))
    }

    /// `search_models`: searches repositories by model format.
    pub async fn search(&self, q: &SearchQuery) -> Result<Page<ModelSummary>, CatalogError> {
        let key = Self::search_key(q);
        let hf = self.inner.hf.clone();
        let query = q.clone();
        let (page, stale) = self
            .cached(&key, SEARCH_TTL_MS, || async move {
                let (items, next_cursor) = hf.search(&query).await?;
                Ok(CachedPage { items, next_cursor })
            })
            .await?;
        Ok(Page {
            items: page.items,
            next_cursor: page.next_cursor,
            stale,
        })
    }

    fn search_key(q: &SearchQuery) -> String {
        let prefix = match q.format {
            ModelFormat::Gguf => "search",
            ModelFormat::Mlx => "search-mlx",
        };
        format!(
            "{prefix}:{}:{:?}:{}:{}:{}",
            q.query.trim().to_lowercase(),
            q.sort,
            q.task.as_deref().unwrap_or(""),
            q.cursor.as_deref().unwrap_or(""),
            q.limit.unwrap_or(hf_client::DEFAULT_PAGE_SIZE),
        )
    }

    /// Jittered time-to-live shared by the head pointer, details and README of a repository
    /// (one value per repository, whatever the commit).
    pub(crate) fn details_ttl_ms(repo_id: &str) -> i64 {
        jittered_ttl_ms(DETAILS_TTL_MS, &format!("details:{repo_id}"))
    }

    /// Cached details of the last known head, with no request (for local-only consumers).
    pub(crate) async fn cached_details_entry(
        &self,
        repo_id: &str,
    ) -> Result<Option<Entry<ModelDetails>>, CatalogError> {
        let commit = self.known_head(repo_id).await?.flatten();
        self.cache()
            .get::<ModelDetails>(&Self::details_key(repo_id, commit.as_deref()))
            .await
    }

    /// Latest commit of `main`, cached for [`DETAILS_TTL_MS`]; `None` when the API did not
    /// announce a valid commit id. Everything revision-dependent is keyed by this value.
    async fn head_commit(&self, repo_id: &str) -> Result<Option<String>, CatalogError> {
        let key = format!("head:{repo_id}");
        let cache = self.cache();
        if let Some(e) = cache.get::<Option<String>>(&key).await? {
            if e.is_fresh(Self::details_ttl_ms(repo_id), cache.now_ms()) {
                return Ok(e.value);
            }
        }
        let lock = self.lock_for(&key).await;
        let _guard = lock.lock().await;
        // Another caller may have filled it while this one waited.
        if let Some(e) = cache.get::<Option<String>>(&key).await? {
            if e.is_fresh(Self::details_ttl_ms(repo_id), cache.now_ms()) {
                return Ok(e.value);
            }
        }
        let hf = self.inner.hf.clone();
        let repo = repo_id.to_string();
        let (commit, _) = self
            .cached(
                &key,
                0,
                || async move { Ok(hf.model_info(&repo).await?.commit) },
            )
            .await?;
        Ok(commit)
    }

    async fn lock_for(&self, key: &str) -> Arc<Mutex<()>> {
        let mut locks = self.inner.locks.lock().await;
        Arc::clone(locks.entry(key.to_string()).or_default())
    }

    /// Cache key of the tree of `repo_id` at `commit` (`main` when no commit is known).
    fn tree_key(repo_id: &str, commit: Option<&str>) -> String {
        format!("tree:{repo_id}:{}", commit.unwrap_or("main"))
    }

    /// The tree of a repository at `commit`, shared by every consumer and fetched once even
    /// when callers miss concurrently. A commit is immutable, so its tree never expires; a
    /// listing of `main` (no commit announced) keeps the usual time-to-live.
    async fn cached_tree(
        &self,
        repo_id: &str,
        commit: Option<&str>,
    ) -> Result<(Vec<QuantVariant>, bool), CatalogError> {
        let commit = match commit {
            Some(c) => Some(c.to_string()),
            None => self.head_commit(repo_id).await?,
        };
        let key = Self::tree_key(repo_id, commit.as_deref());
        let lock = self.lock_for(&key).await;
        let _guard = lock.lock().await;
        let hf = self.inner.hf.clone();
        let repo = repo_id.to_string();
        let ttl = if commit.is_some() {
            FOREVER_MS
        } else {
            jittered_ttl_ms(DETAILS_TTL_MS, &key)
        };
        let revision = commit.unwrap_or_else(|| "main".to_string());
        self.cached(&key, ttl, || async move {
            hf.list_quants_at(&repo, &revision).await
        })
        .await
    }

    /// Last known head commit of `repo_id` without any network request (`None` when the
    /// head was never read; `Some(None)` when the API announced no commit).
    async fn known_head(&self, repo_id: &str) -> Result<Option<Option<String>>, CatalogError> {
        Ok(self
            .cache()
            .get::<Option<String>>(&format!("head:{repo_id}"))
            .await?
            .map(|e| e.value))
    }

    fn details_key(repo_id: &str, commit: Option<&str>) -> String {
        format!("details:{repo_id}:{}", commit.unwrap_or("main"))
    }

    /// Repository information and file listing, without the README.
    ///
    /// Single-flight per repository: concurrent callers (a card opens details and
    /// estimates in parallel) wait for the first one and are then served from the cache.
    pub(crate) async fn core_details(&self, repo_id: &str) -> Result<ModelDetails, CatalogError> {
        let lock = self.lock_for(&format!("core:{repo_id}")).await;
        let _guard = lock.lock().await;
        self.core_details_unlocked(repo_id).await
    }

    async fn core_details_unlocked(&self, repo_id: &str) -> Result<ModelDetails, CatalogError> {
        let cache = self.cache();
        let known = self.known_head(repo_id).await?;
        let old = match &known {
            Some(commit) => {
                cache
                    .get::<ModelDetails>(&Self::details_key(repo_id, commit.as_deref()))
                    .await?
            }
            None => None,
        };
        if let Some(entry) = &old {
            let ttl = Self::details_ttl_ms(repo_id);
            let head_fresh = cache
                .get::<Option<String>>(&format!("head:{repo_id}"))
                .await?
                .is_some_and(|h| h.is_fresh(ttl, cache.now_ms()));
            if head_fresh && entry.is_fresh(ttl, cache.now_ms()) {
                let mut details = entry.value.clone();
                details.stale = false;
                return Ok(details);
            }
        }
        let info = match self.inner.hf.model_info(repo_id).await {
            Ok(info) => info,
            Err(error) if error.is_transient() && old.is_some() => {
                let mut details = old.expect("checked above").value;
                details.stale = true;
                return Ok(details);
            }
            Err(error) => return Err(error.into()),
        };
        let _ = cache
            .put(&format!("head:{repo_id}"), &info.commit.clone())
            .await;
        let (variants, stale) = match self.cached_tree(repo_id, info.commit.as_deref()).await {
            Ok(tree) => tree,
            Err(CatalogError::Hf(error)) if error.is_transient() && old.is_some() => {
                let mut details = old.expect("checked above").value;
                details.stale = true;
                return Ok(details);
            }
            Err(error) => return Err(error),
        };
        let details = ModelDetails {
            summary: info.summary,
            readme_markdown: None,
            license: info.license,
            variants,
            base_model: info.base_model,
            parameter_count: info.parameter_count,
            architecture: info.architecture,
            context_length: info.context_length,
            stale,
        };
        if !stale {
            let _ = cache
                .put(
                    &Self::details_key(repo_id, info.commit.as_deref()),
                    &details,
                )
                .await;
        }
        Ok(details)
    }

    /// `get_model_details`.
    pub async fn details(&self, repo_id: &str) -> Result<ModelDetails, CatalogError> {
        let mut details = self.core_details(repo_id).await?;
        let hf = self.inner.hf.clone();
        let repo = repo_id.to_string();
        let commit = self.known_head(repo_id).await?.flatten();
        let revision = commit.clone().unwrap_or_else(|| "main".to_string());
        // The README is optional: any failure leaves it out.
        let readme_key = format!("readme:{repo_id}:{}", commit.as_deref().unwrap_or("main"));
        let readme = self
            .cached::<Option<String>, _, _>(
                &readme_key,
                Self::details_ttl_ms(repo_id),
                || async move { hf.readme_at(&repo, &revision).await },
            )
            .await
            .ok()
            .and_then(|(r, _)| r);
        details.readme_markdown = readme;
        Ok(details)
    }

    fn gguf_key(repo_id: &str, file: &GgufFile) -> String {
        // Files without an LFS digest would otherwise be cached forever by path alone: the
        // size makes a replaced file miss the cache.
        format!(
            "gguf:{repo_id}:{}:{}:{}",
            file.path,
            file.sha256.as_deref().unwrap_or("-"),
            file.size
        )
    }

    /// Variants ordered smallest first, as candidates to read a header from.
    fn smallest_first(variants: &[QuantVariant]) -> Vec<&QuantVariant> {
        let mut v: Vec<&QuantVariant> = variants
            .iter()
            .filter(|v| v.metadata_file().is_some())
            .collect();
        v.sort_by_key(|v| v.total_size);
        v
    }

    /// Cached exact metadata of any variant of the repository (no network).
    pub(crate) async fn cached_metadata(
        &self,
        repo_id: &str,
        variants: &[QuantVariant],
    ) -> Option<GgufMetadata> {
        for v in Self::smallest_first(variants) {
            let file = v.metadata_file()?;
            let key = Self::gguf_key(repo_id, file);
            if let Ok(Some(e)) = self.cache().get::<GgufMetadata>(&key).await {
                return Some(e.value);
            }
        }
        None
    }

    /// Exact metadata: cached, else read from the header of the smallest variant with HTTP
    /// `Range` requests and cached forever. All variants of a repository share the keys that
    /// matter for estimates.
    async fn exact_metadata(
        &self,
        repo_id: &str,
        variants: &[QuantVariant],
    ) -> Result<GgufMetadata, CatalogError> {
        if let Some(m) = self.cached_metadata(repo_id, variants).await {
            return Ok(m);
        }
        let Some(file) = Self::smallest_first(variants)
            .first()
            .and_then(|v| v.metadata_file())
        else {
            return Err(CatalogError::NotFound("GGUF file".into()));
        };
        let key = Self::gguf_key(repo_id, file);
        let lock = {
            let mut locks = self.inner.locks.lock().await;
            Arc::clone(locks.entry(key.clone()).or_default())
        };
        let _guard = lock.lock().await;
        if let Some(e) = self.cache().get::<GgufMetadata>(&key).await? {
            return Ok(e.value);
        }
        // Read the header of the same commit the listing came from.
        let commit = self.known_head(repo_id).await?.flatten();
        let meta = self
            .read_header(repo_id, commit.as_deref().unwrap_or("main"), &file.path)
            .await?;
        let _ = self.cache().put(&key, &meta).await;
        Ok(meta)
    }

    /// Reads a GGUF header: one `/resolve` request that is not followed to the CDN, then `Range`
    /// requests straight to the signed `Location`. A signed link that expires mid-read (401,
    /// 403 or 410 from the CDN) is resolved once more. There is no `HEAD`: the resolver answer
    /// already carries the size and the hash. The token only goes to the Hugging Face origin and
    /// signed URLs never appear in errors or logs.
    async fn read_header(
        &self,
        repo_id: &str,
        revision: &str,
        path: &str,
    ) -> Result<GgufMetadata, CatalogError> {
        let hf = &self.inner.hf;
        let mut attempt = 0;
        loop {
            let resolved = hf.resolve_pinned(repo_id, revision, path).await?;
            let token = if resolved.sends_token() {
                hf.token()
            } else {
                None
            };
            let permits = hf.permits();
            let _permit = permits
                .acquire()
                .await
                .map_err(|e| CatalogError::Task(e.to_string()))?;
            let result = inspect_resolved_url(
                resolved.url().to_string(),
                hf.user_agent().to_string(),
                token,
            )
            .await;
            drop(_permit);
            match result {
                Err(e)
                    if attempt == 0
                        && !resolved.sends_token()
                        && matches!(e.http_status(), Some(401 | 403 | 410)) =>
                {
                    attempt += 1;
                }
                other => return other.map_err(CatalogError::from),
            }
        }
    }

    /// Estimates every variant of a repository at `context_length`, flagging the best one.
    /// Metadata is exact when the GGUF header is readable; otherwise (gated repository,
    /// offline) it is approximated and the estimates carry `is_approximate = true`.
    pub async fn estimate_variants(
        &self,
        repo_id: &str,
        context_length: u32,
    ) -> Result<Vec<VariantEstimate>, CatalogError> {
        let details = self.core_details(repo_id).await?;
        let env = self.env().await?;
        let (meta, approximate) = match self.exact_metadata(repo_id, &details.variants).await {
            Ok(m) => (m, false),
            Err(_) => (
                approximate_metadata(infer_params_billions(
                    details.parameter_count,
                    details.summary.size_billions,
                    &details.variants,
                )),
                true,
            ),
        };
        variant_estimates(&meta, approximate, &details.variants, context_length, &env)
    }

    /// Files to download for one quantization (`start_download`, SPEC §5.3). Fails with
    /// [`CatalogError::Gated`] for a gated repository when no token is configured, so the UI
    /// can send the user to Settings instead of failing mid-download.
    pub async fn download_files(
        &self,
        repo_id: &str,
        quant: &Quant,
    ) -> Result<Vec<GgufFile>, CatalogError> {
        let details = self.core_details(repo_id).await?;
        if details.summary.gated && self.hf().token().is_none() {
            return Err(CatalogError::Gated(repo_id.to_string()));
        }
        details
            .variants
            .into_iter()
            .find(|v| &v.quant == quant)
            .map(|v| v.files)
            .filter(|f| !f.is_empty())
            .ok_or_else(|| CatalogError::NotFound(format!("variant {quant}")))
    }

    /// `estimate_variant`.
    pub async fn estimate_variant(
        &self,
        repo_id: &str,
        quant: &Quant,
        context_length: u32,
    ) -> Result<Estimate, CatalogError> {
        self.estimate_variants(repo_id, context_length)
            .await?
            .into_iter()
            .find(|v| &v.quant == quant)
            .map(|v| v.estimate)
            .ok_or_else(|| CatalogError::NotFound(format!("variant {quant}")))
    }

    /// Rates a list card without making a network request.
    pub async fn quick_rating_card(
        &self,
        summary: &ModelSummary,
        context_length: u32,
    ) -> Result<QuickRating, CatalogError> {
        let repo_id = &summary.repo_id;
        // Cache lookups only: a card never triggers a request.
        let commit = self.known_head(repo_id).await?.flatten();
        let details = self
            .cache()
            .get::<ModelDetails>(&Self::details_key(repo_id, commit.as_deref()))
            .await?;
        let tree = self
            .cache()
            .get::<Vec<QuantVariant>>(&Self::tree_key(repo_id, commit.as_deref()))
            .await?;
        let synthetic = details.is_none() && tree.is_none();
        let (variants, params) = if let Some(details) = details {
            (details.value.variants, details.value.parameter_count)
        } else if let Some(tree) = tree {
            (tree.value, None)
        } else {
            let Some(billions) = summary.size_billions.filter(|v| v.is_finite() && *v > 0.0) else {
                return Ok(QuickRating {
                    repo_id: repo_id.clone(),
                    quant: None,
                    estimate: None,
                    no_variants: false,
                });
            };
            let quant = Quant::new("Q4_K_M");
            let size = (billions * 1e9 * bits_per_weight(&quant).unwrap_or(4.9) / 8.0) as u64;
            (
                vec![QuantVariant {
                    quant,
                    files: Vec::new(),
                    total_size: size,
                }],
                None,
            )
        };
        let exact = self.cached_metadata(repo_id, &variants).await;
        let env = self.env().await?;
        let mut rating = rate_repo(
            repo_id,
            exact,
            params,
            summary.size_billions,
            &variants,
            context_length,
            &env,
        );
        if synthetic {
            rating.quant = None;
        }
        Ok(rating)
    }

    /// `quick_rating`: rates the best variant using cached exact metadata when available and
    /// the parameter count otherwise (`is_approximate = true`). Fetches at most the file tree.
    pub async fn quick_rating(
        &self,
        repo_id: &str,
        context_length: u32,
    ) -> Result<QuickRating, CatalogError> {
        let commit = self.known_head(repo_id).await?.flatten();
        let cached_details = self
            .cache()
            .get::<ModelDetails>(&Self::details_key(repo_id, commit.as_deref()))
            .await?;
        let (variants, parameter_count) = match cached_details {
            Some(e) => (e.value.variants, e.value.parameter_count),
            None => {
                let (variants, _) = self.cached_tree(repo_id, None).await?;
                (variants, None)
            }
        };
        let name_billions = repo_id
            .rsplit('/')
            .next()
            .and_then(parse_size_from_name)
            .map(|s| s.1);
        let env = self.env().await?;
        Ok(rate_repo(
            repo_id,
            self.cached_metadata(repo_id, &variants).await,
            parameter_count,
            name_billions,
            &variants,
            context_length,
            &env,
        ))
    }
}

/// Estimates all variants and marks the best (SPEC §4.3).
fn variant_estimates(
    meta: &GgufMetadata,
    approximate: bool,
    variants: &[QuantVariant],
    context_length: u32,
    env: &EstimateEnv,
) -> Result<Vec<VariantEstimate>, CatalogError> {
    let inputs: Vec<_> = variants
        .iter()
        .map(QuantVariant::as_variant_input)
        .collect();
    let original = best_variant(meta, &inputs, context_length, KvCacheType::F16, env)?;
    let mut best = original.as_ref().map(|(index, _)| *index);
    if let Some((index, original_estimate)) = original {
        let chosen = &variants[index];
        if chosen.files.len() == 1 && chosen.files[0].size >= 50_000_000_000 {
            let split_indices: Vec<_> = variants
                .iter()
                .enumerate()
                .filter(|(_, variant)| {
                    variant.files.len() > 1 && variant.files.iter().all(|file| file.split.is_some())
                })
                .map(|(index, _)| index)
                .collect();
            let split_inputs: Vec<_> = split_indices
                .iter()
                .map(|&index| inputs[index].clone())
                .collect();
            if let Some((split_index, split_estimate)) =
                best_variant(meta, &split_inputs, context_length, KvCacheType::F16, env)?
            {
                if original_estimate.rating != Rating::Good || split_estimate.rating == Rating::Good
                {
                    best = Some(split_indices[split_index]);
                }
            }
        }
    }
    variants
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let est = estimate(
                &EstimateInput {
                    metadata: meta,
                    weights_bytes: v.total_size,
                    context_length,
                    kv_cache_type: KvCacheType::F16,
                    is_approximate: approximate,
                },
                env,
            )?;
            Ok(VariantEstimate {
                quant: v.quant.clone(),
                estimate: est,
                recommended: best == Some(i),
            })
        })
        .collect()
}

/// Pure rating of a repository: best variant, or the smallest one when none fits well.
pub(crate) fn rate_repo(
    repo_id: &str,
    exact: Option<GgufMetadata>,
    parameter_count: Option<u64>,
    name_billions: Option<f64>,
    variants: &[QuantVariant],
    context_length: u32,
    env: &EstimateEnv,
) -> QuickRating {
    let empty = QuickRating {
        repo_id: repo_id.to_string(),
        quant: None,
        estimate: None,
        no_variants: true,
    };
    if variants.is_empty() {
        return empty;
    }
    let approximate = exact.is_none();
    let meta = exact.unwrap_or_else(|| {
        approximate_metadata(infer_params_billions(
            parameter_count,
            name_billions,
            variants,
        ))
    });
    let Ok(all) = variant_estimates(&meta, approximate, variants, context_length, env) else {
        return empty;
    };
    // Best variant when one is Good or Fair; otherwise the highest-quality recommendable
    // variant that still fits (Poor); otherwise the smallest recommendable one (Won't fit);
    // otherwise the smallest file. Never a quantization below Q3_K_S while one exists.
    let recommendable = || all.iter().filter(|v| v.quant.is_recommendable());
    let chosen = all
        .iter()
        .find(|v| v.recommended)
        .or_else(|| {
            recommendable()
                .filter(|v| v.estimate.rating == Rating::Poor)
                .max_by_key(|v| v.quant.quality_rank())
        })
        .or_else(|| recommendable().min_by_key(|v| v.estimate.weights_bytes))
        .or_else(|| all.iter().min_by_key(|v| v.estimate.weights_bytes));
    match chosen {
        Some(v) => QuickRating {
            repo_id: repo_id.to_string(),
            quant: Some(v.quant.clone()),
            estimate: Some(v.estimate.clone()),
            no_variants: false,
        },
        None => empty,
    }
}

#[cfg(test)]
mod key_tests {
    use super::*;

    #[test]
    fn large_single_prefers_best_split_with_same_fit() {
        let metadata = approximate_metadata(70.0);
        let file = |size, split| GgufFile {
            path: "m.gguf".into(),
            size,
            sha256: None,
            split,
        };
        let variant = |quant, size, split| QuantVariant {
            quant: Quant::new(quant),
            total_size: size,
            files: if split {
                vec![file(size / 2, Some((1, 2))), file(size / 2, Some((2, 2)))]
            } else {
                vec![file(size, None)]
            },
        };
        let variants = vec![
            variant("Q8_0", 65_400_000_000, false),
            variant("Q4_K_M", 40_000_000_000, true),
            variant("Q6_K", 48_000_000_000, true),
        ];
        let env = EstimateEnv {
            budget_bytes: 150_000_000_000,
            bandwidth_gbps: None,
            efficiency: crate::estimate::EFFICIENCY,
            discrete: None,
        };
        let estimates = variant_estimates(&metadata, true, &variants, 4096, &env).unwrap();
        assert_eq!(
            estimates.iter().find(|e| e.recommended).unwrap().quant,
            Quant::new("Q6_K")
        );
        let constrained = EstimateEnv {
            budget_bytes: 100_000_000_000,
            bandwidth_gbps: None,
            efficiency: crate::estimate::EFFICIENCY,
            discrete: None,
        };
        let variants = vec![
            variant("Q8_0", 60_000_000_000, false),
            variant("Q6_K", 75_000_000_000, true),
        ];
        let estimates = variant_estimates(&metadata, true, &variants, 4096, &constrained).unwrap();
        assert_eq!(
            estimates.iter().find(|e| e.recommended).unwrap().quant,
            Quant::new("Q8_0")
        );
    }

    #[test]
    fn variant_estimates_prefer_fully_offloaded_good_variant() {
        use crate::estimate::DiscreteMemory;
        let metadata = approximate_metadata(7.0);
        let variant = |quant, size| QuantVariant {
            quant: Quant::new(quant),
            total_size: size,
            files: vec![GgufFile {
                path: "m.gguf".into(),
                size,
                sha256: None,
                split: None,
            }],
        };
        let variants = vec![
            variant("Q8_0", 8_000_000_000),
            variant("Q4_K_M", 4_000_000_000),
        ];
        let env = EstimateEnv {
            budget_bytes: 32_000_000_000,
            bandwidth_gbps: None,
            efficiency: crate::estimate::EFFICIENCY,
            discrete: Some(DiscreteMemory {
                budget_bytes: 8_000_000_000,
                bandwidth_gbps: Some(400.0),
            }),
        };
        let estimates = variant_estimates(&metadata, true, &variants, 4096, &env).unwrap();
        assert_eq!(
            estimates.iter().find(|e| e.recommended).unwrap().quant,
            Quant::new("Q4_K_M")
        );
        assert_eq!(
            estimates
                .iter()
                .find(|e| e.quant == Quant::new("Q8_0"))
                .unwrap()
                .estimate
                .tokens_per_second,
            None
        );
    }

    #[test]
    fn gguf_cache_key_changes_with_size_and_digest() {
        let file = |sha: Option<&str>, size| GgufFile {
            path: "m-Q4_K_M.gguf".into(),
            size,
            sha256: sha.map(str::to_string),
            split: None,
        };
        let key = |f: &GgufFile| CatalogService::gguf_key("a/b", f);
        assert_ne!(key(&file(None, 10)), key(&file(None, 11)));
        assert_ne!(key(&file(Some("aa"), 10)), key(&file(Some("bb"), 10)));
        assert_eq!(key(&file(None, 10)), key(&file(None, 10)));
    }
}
