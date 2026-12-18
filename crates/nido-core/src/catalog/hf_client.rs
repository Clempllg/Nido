//! Hugging Face HTTP client and response parsing (SPEC §4.4).
//!
//! Response shapes were verified against the real API; recorded responses live in
//! `tests/fixtures/`. At most [`MAX_CONCURRENT_REQUESTS`] requests are in flight. A `429`
//! blocks its rate-limit bucket until the advertised reset (`t` + 1 s + jitter, else
//! `retry-after`) and the retry waits for that; a success reporting `r=0` blocks the bucket
//! the same way. Exponential backoff with jitter only applies to `5xx` answers.

use std::collections::HashSet;
use std::fmt;
use std::sync::{Arc, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Deserialize;
use serde_json::Value;
use tokio::sync::Semaphore;

use super::models::{GgufFile, ModelSummary, QuantVariant, SearchQuery};
use super::rate_limit::{response_remaining, response_reset, RateLimits};
use crate::estimate::Quant;
use crate::gguf::parse_split;

/// Default Hugging Face base URL.
pub const HF_BASE_URL: &str = "https://huggingface.co";
/// Maximum number of concurrent Hugging Face requests (SPEC §4.4).
pub const MAX_CONCURRENT_REQUESTS: usize = 4;
/// Default page size of a search.
pub const DEFAULT_PAGE_SIZE: u32 = 30;
/// Maximum page size of a search.
pub const MAX_PAGE_SIZE: u32 = 100;
/// README bytes kept (larger files are truncated).
pub const MAX_README_BYTES: usize = 256 * 1024;
/// Largest JSON/README response accepted; larger bodies are aborted while streaming.
pub const MAX_BODY_BYTES: usize = 16 * 1024 * 1024;
/// Maximum tree pages accepted before returning an error.
const MAX_TREE_PAGES: usize = 256;

/// A sanitized reason returned by Hugging Face.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum HfResponseError {
    /// A gated repository requires access.
    #[error("repository requires access")]
    Gated,
    /// A repository is unavailable or private.
    #[error("repository unavailable or private")]
    Unavailable,
    /// The requested revision or entry was not found.
    #[error("requested item not found")]
    NotFound,
    /// The repository is disabled.
    #[error("repository is disabled")]
    Disabled,
    /// The repository has exhausted its egress allowance.
    #[error("repository egress limit reached")]
    Egress,
    /// Credentials were rejected.
    #[error("credentials rejected")]
    Unauthorized,
    /// The request was rate limited.
    #[error("rate limited")]
    RateLimited,
    /// Another HTTP error.
    #[error("unexpected HTTP status {0}")]
    Status(u16),
}

/// Classifies headers without exposing their contents or the response body.
pub fn classify_response(
    status: u16,
    headers: &reqwest::header::HeaderMap,
    authenticated: bool,
) -> HfResponseError {
    fn signal(value: &str) -> Option<HfResponseError> {
        let value = value.to_ascii_lowercase();
        if value.contains("gatedrepo")
            || value.contains("gated repo")
            || (value.contains("access to model ") && value.contains(" is restricted"))
        {
            Some(HfResponseError::Gated)
        } else if value.contains("egresslimitreached") || value.contains("egress limit") {
            Some(HfResponseError::Egress)
        } else if value.contains("disabled") {
            Some(HfResponseError::Disabled)
        } else if value.contains("reponotfound") || value.contains("repository not found") {
            Some(HfResponseError::Unavailable)
        } else if value.contains("revisionnotfound")
            || value.contains("entrynotfound")
            || value.contains("revision not found")
            || value.contains("invalid rev id:")
            || value.contains("entry not found")
        {
            Some(HfResponseError::NotFound)
        } else {
            None
        }
    }
    for name in ["x-error-code", "x-error-message"] {
        if let Some(reason) = headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .and_then(signal)
        {
            return reason;
        }
    }
    match status {
        401 if !authenticated => HfResponseError::Unavailable,
        401 | 403 => HfResponseError::Unauthorized,
        402 => HfResponseError::Egress,
        404 => HfResponseError::NotFound,
        429 => HfResponseError::RateLimited,
        other => HfResponseError::Status(other),
    }
}

/// Errors raised by the Hugging Face client.
#[derive(Debug, thiserror::Error)]
pub enum HfError {
    /// The network is unreachable (connection refused, DNS failure, timeout).
    #[error("network unavailable: {0}")]
    Offline(String),
    /// Other transport error.
    #[error("network error: {0}")]
    Network(reqwest::Error),
    /// The repository does not exist.
    #[error("repository `{0}` not found")]
    NotFound(String),
    /// The repository is gated or private (Hugging Face answers 401 for unknown repos too).
    #[error("repository `{0}` requires authentication")]
    Unauthorized(String),
    /// Hugging Face kept answering 429 after all retries.
    #[error("rate limited by Hugging Face")]
    RateLimited,
    /// A classified Hugging Face response.
    #[error(transparent)]
    Response(HfResponseError),
    /// Any other unexpected HTTP status.
    #[error("unexpected HTTP status {0}")]
    Status(u16),
    /// The response could not be parsed.
    #[error("invalid response: {0}")]
    Parse(String),
}

impl From<HfResponseError> for HfError {
    fn from(reason: HfResponseError) -> Self {
        match reason {
            HfResponseError::RateLimited => Self::RateLimited,
            other => Self::Response(other),
        }
    }
}

impl From<reqwest::Error> for HfError {
    fn from(e: reqwest::Error) -> Self {
        let e = e.without_url();
        if e.is_connect() || e.is_timeout() || e.is_request() {
            HfError::Offline(e.to_string())
        } else {
            HfError::Network(e)
        }
    }
}

impl HfError {
    /// Whether serving cached data is the right fallback for this error.
    pub fn is_transient(&self) -> bool {
        matches!(
            self,
            HfError::Offline(_)
                | HfError::Network(_)
                | HfError::RateLimited
                | HfError::Response(
                    HfResponseError::RateLimited | HfResponseError::Status(500..=599)
                )
        ) || matches!(self, HfError::Status(s) if *s >= 500)
    }
}

/// Retry policy for `429` and `5xx` answers.
///
/// A `429` waits for its bucket's advertised reset; the exponential delay below applies to
/// `5xx` answers (and is the fallback when a `429` advertises no reset).
#[derive(Debug, Clone, Copy)]
pub struct RetryPolicy {
    /// Retries after the first attempt.
    pub max_retries: u32,
    /// Delay before the first `5xx` retry; doubled each time, plus up to 50 % jitter.
    pub base_delay: Duration,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            max_retries: 4,
            base_delay: Duration::from_millis(500),
        }
    }
}

impl RetryPolicy {
    fn delay(&self, attempt: u32, retry_after: Option<Duration>) -> Duration {
        let exp = self.base_delay.saturating_mul(1u32 << attempt.min(8));
        let jitter_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| u64::from(d.subsec_nanos()))
            .unwrap_or(0)
            % (u64::try_from(exp.as_millis() / 2).unwrap_or(0) + 1);
        let computed = exp + Duration::from_millis(jitter_ms);
        retry_after
            .map_or(computed, |r| r.max(computed))
            .min(Duration::from_secs(30))
    }
}

/// Rate-limit bucket of a request: Hugging Face counts `/{owner}/{name}/resolve/...` and
/// `/{owner}/{name}/raw/...` in `resolvers`; everything else (`/api/...`) is `api`.
fn bucket_for_url(url: &str) -> &'static str {
    let is_resolver = reqwest::Url::parse(url).is_ok_and(|u| {
        let mut segments = u.path_segments().into_iter().flatten();
        segments.next() != Some("api") && matches!(segments.nth(1), Some("resolve" | "raw"))
    });
    if is_resolver {
        "resolvers"
    } else {
        "api"
    }
}

/// Redirects followed while resolving a file (all on the Hugging Face origin).
const MAX_RESOLVE_HOPS: usize = 4;

/// Whether `s` is a 40- (SHA-1) or 64-digit (SHA-256) hexadecimal commit id.
pub fn is_commit_sha(s: &str) -> bool {
    matches!(s.len(), 40 | 64) && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// A file resolved at a revision by [`HfClient::resolve_pinned`].
///
/// `Debug` hides the URL because a CDN link carries a signed query string.
#[derive(Clone, PartialEq, Eq)]
pub struct PinnedResolve {
    /// Commit the file was resolved at (40 or 64 lowercase hexadecimal digits).
    pub commit: String,
    /// Exact size in bytes (`X-Linked-Size`), when announced.
    pub size: Option<u64>,
    /// SHA-256 of the content for LFS files (`X-Linked-ETag`, equal to the LFS oid).
    pub sha256: Option<String>,
    /// Where to download from: the signed CDN URL, or the resolver URL for small files.
    url: String,
    own_origin: bool,
}

impl PinnedResolve {
    /// The URL to request. Treat it as a secret: never log it.
    pub fn url(&self) -> &str {
        &self.url
    }

    /// True when `url` is on the Hugging Face origin, the only place the token may be sent.
    pub fn sends_token(&self) -> bool {
        self.own_origin
    }
}

impl fmt::Debug for PinnedResolve {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PinnedResolve")
            .field("commit", &self.commit)
            .field("size", &self.size)
            .field("sha256", &self.sha256)
            .field("url", &"<redacted>")
            .finish()
    }
}

/// Hugging Face client. The optional token is only ever sent as an `Authorization`
/// header; it is never logged and is redacted from `Debug`.
#[derive(Clone)]
pub struct HfClient {
    http: reqwest::Client,
    /// Never follows redirects: used to read `/resolve` headers and the signed CDN URL.
    resolver: reqwest::Client,
    base_url: String,
    /// Shared between clones so that a token change applies everywhere at once.
    token: Arc<RwLock<Option<String>>>,
    user_agent: String,
    permits: Arc<Semaphore>,
    retry: RetryPolicy,
    rate_limits: RateLimits,
}

impl fmt::Debug for HfClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HfClient")
            .field("base_url", &self.base_url)
            .field("token", &self.token().map(|_| "<redacted>"))
            .finish_non_exhaustive()
    }
}

/// Raw body plus the `next` cursor/URL from the `Link` header.
struct Fetched {
    body: String,
    next_url: Option<String>,
    error: Option<HfResponseError>,
}

impl HfClient {
    /// Creates a client against `https://huggingface.co`.
    pub fn new(token: Option<String>) -> Result<Self, HfError> {
        Self::with_base_url(HF_BASE_URL, token)
    }

    /// Creates a client against a custom base URL (tests).
    pub fn with_base_url(base_url: &str, token: Option<String>) -> Result<Self, HfError> {
        Ok(Self {
            http: reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(10))
                .timeout(Duration::from_secs(30))
                .build()?,
            resolver: reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(10))
                .timeout(Duration::from_secs(30))
                .redirect(reqwest::redirect::Policy::none())
                .build()?,
            base_url: base_url.trim_end_matches('/').to_string(),
            token: Arc::new(RwLock::new(token)),
            user_agent: user_agent(),
            permits: Arc::new(Semaphore::new(MAX_CONCURRENT_REQUESTS)),
            retry: RetryPolicy::default(),
            rate_limits: RateLimits::default(),
        })
    }

    /// Replaces the retry policy (tests use tiny delays).
    pub fn with_retry_policy(mut self, retry: RetryPolicy) -> Self {
        self.retry = retry;
        self
    }

    /// The `User-Agent` sent with every request.
    pub fn user_agent(&self) -> &str {
        &self.user_agent
    }

    /// The current token, for callers that need to forward it (ranged GGUF reads, downloads).
    pub fn token(&self) -> Option<String> {
        self.token
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Shared rate-limit observations for resolver and background callers.
    pub fn rate_limits(&self) -> RateLimits {
        self.rate_limits.clone()
    }

    /// Waits without holding a request permit while the bucket is blocked.
    pub async fn wait_for_bucket(&self, bucket: &str) {
        loop {
            let deadline = self
                .rate_limits
                .bucket(bucket)
                .and_then(|b| b.blocked_until);
            match deadline.and_then(|d| d.checked_duration_since(std::time::Instant::now())) {
                Some(delay) if !delay.is_zero() => tokio::time::sleep(delay).await,
                _ => return,
            }
        }
    }

    /// Acquires a permit only after the bucket is unblocked, rechecking after contention.
    pub async fn acquire_bucket(
        &self,
        bucket: &str,
    ) -> Result<tokio::sync::OwnedSemaphorePermit, HfError> {
        loop {
            self.wait_for_bucket(bucket).await;
            let permit = self
                .permits
                .clone()
                .acquire_owned()
                .await
                .map_err(|e| HfError::Offline(e.to_string()))?;
            if !self
                .rate_limits
                .bucket(bucket)
                .and_then(|b| b.blocked_until)
                .is_some_and(|until| until > std::time::Instant::now())
            {
                return Ok(permit);
            }
        }
    }

    /// Paces background work when the observed budget is nearly exhausted.
    pub async fn pace_background(&self, bucket: &str) {
        self.wait_for_bucket(bucket).await;
        if self.background_budget_low(bucket) {
            if let Some(b) = self.rate_limits.bucket(bucket) {
                if let (Some(expiry), Some(remaining)) = (b.reset_at, b.remaining) {
                    let delay = expiry.saturating_duration_since(std::time::Instant::now())
                        / u32::try_from(remaining.max(1)).unwrap_or(u32::MAX);
                    tokio::time::sleep(delay).await;
                }
            }
            self.wait_for_bucket(bucket).await;
        }
    }

    /// Indicates whether the observed budget has fallen below ten percent.
    pub fn background_budget_low(&self, bucket: &str) -> bool {
        self.rate_limits
            .bucket(bucket)
            .is_some_and(|b| match (b.remaining, b.quota) {
                (Some(remaining), Some(quota))
                    if quota > 0
                        && b.reset_at
                            .is_some_and(|expiry| expiry > std::time::Instant::now()) =>
                {
                    remaining.saturating_mul(10) < quota
                }
                _ => false,
            })
    }

    /// Records headers and applies a shared block when the response is rate limited.
    pub fn observe_response(
        &self,
        bucket: &str,
        limited: bool,
        headers: &reqwest::header::HeaderMap,
        fallback: Duration,
    ) {
        self.rate_limits.observe(headers);
        // An exhausted window answers the next request with a guaranteed 429: stop early.
        let exhausted = !limited
            && response_remaining(headers, bucket) == Some(0)
            && response_reset(headers, bucket).is_some();
        if !limited && !exhausted {
            return;
        }
        let reset = response_reset(headers, bucket)
            .map(|delay| delay.saturating_add(Duration::from_secs(1)));
        let retry_after = headers
            .get(reqwest::header::RETRY_AFTER)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().parse::<u64>().ok())
            .map(Duration::from_secs);
        let delay = reset.or(retry_after).unwrap_or(fallback);
        let jitter = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.subsec_millis() % 101)
            .unwrap_or(0);
        if let Some(deadline) = std::time::Instant::now()
            .checked_add(delay.saturating_add(Duration::from_millis(u64::from(jitter))))
        {
            self.rate_limits.block_until(bucket, deadline);
        }
    }

    /// Validates a candidate without changing the currently active token.
    pub async fn validate_token(&self, candidate: &str) -> Result<(), HfError> {
        let _permit = self.acquire_bucket("whoami-v2").await?;
        let response = self
            .http
            .get(format!("{}/api/whoami-v2", self.base_url))
            .header(reqwest::header::USER_AGENT, &self.user_agent)
            .bearer_auth(candidate)
            .send()
            .await?;
        self.observe_response(
            "whoami-v2",
            response.status().as_u16() == 429,
            response.headers(),
            self.retry.delay(0, None),
        );
        match response.status().as_u16() {
            200 => Ok(()),
            401 | 403 => Err(HfError::Unauthorized("token".into())),
            429 => Err(HfError::RateLimited),
            status => Err(HfError::Status(status)),
        }
    }

    /// Replaces (or clears) the token for this client and all its clones.
    pub fn set_token(&self, token: Option<String>) {
        *self
            .token
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = token;
    }

    /// Shared limiter so that ranged GGUF reads count against the same 4-request budget.
    pub fn permits(&self) -> Arc<Semaphore> {
        Arc::clone(&self.permits)
    }

    /// `GET {base}/{repo_id}/resolve/main/{path}`.
    pub fn resolve_url(&self, repo_id: &str, path: &str) -> String {
        self.resolve_url_at(repo_id, "main", path)
    }

    /// `GET {base}/{repo_id}/resolve/{revision}/{path}`; `revision` is `main` or a commit id.
    pub fn resolve_url_at(&self, repo_id: &str, revision: &str, path: &str) -> String {
        format!(
            "{}/{repo_id}/resolve/{}/{}",
            self.base_url,
            encode_path(revision),
            encode_path(path)
        )
    }

    /// Whether both URLs share scheme, host and port (so credentials may follow).
    fn same_origin(&self, url: &str) -> bool {
        match (
            reqwest::Url::parse(url),
            reqwest::Url::parse(&self.base_url),
        ) {
            (Ok(a), Ok(b)) => a.origin() == b.origin(),
            _ => false,
        }
    }

    /// Resolves a file at `revision` with a single request to `/resolve` that does not follow
    /// the redirect (SPEC §4.5, audit #11).
    ///
    /// The result carries the commit (`X-Repo-Commit`), the exact size (`X-Linked-Size`), the
    /// SHA-256 of an LFS file (`X-Linked-ETag`) and the URL to download from (the signed CDN
    /// `Location`). Redirects that stay on the Hugging Face origin (renamed repositories) are
    /// followed with the token; the CDN hop is never followed. The call goes through the
    /// `resolvers` rate-limit bucket and does not retry: callers decide.
    ///
    /// The signed URL is a credential: it is returned to the caller but never logged, and
    /// errors never contain it. Use [`PinnedResolve::sends_token`] before attaching the token.
    pub async fn resolve_pinned(
        &self,
        repo_id: &str,
        revision: &str,
        path: &str,
    ) -> Result<PinnedResolve, HfError> {
        check_repo_id(repo_id)?;
        if revision != "main" && !is_commit_sha(revision) {
            return Err(HfError::Parse("invalid revision".into()));
        }
        let mut url = self.resolve_url_at(repo_id, revision, path);
        let mut commit: Option<String> = None;
        let mut size: Option<u64> = None;
        let mut sha256: Option<String> = None;
        for _hop in 0..MAX_RESOLVE_HOPS {
            let permit = self.acquire_bucket("resolvers").await?;
            let mut req = self
                .resolver
                .get(&url)
                .header(reqwest::header::USER_AGENT, &self.user_agent)
                .header(reqwest::header::ACCEPT_ENCODING, "identity")
                .header(reqwest::header::RANGE, "bytes=0-0");
            let token = self.token();
            let authenticated = token.is_some();
            if let Some(t) = token {
                req = req.bearer_auth(t);
            }
            let resp = req.send().await?;
            drop(permit);
            let status = resp.status().as_u16();
            let reason = classify_response(status, resp.headers(), authenticated);
            self.observe_response(
                "resolvers",
                matches!(reason, HfResponseError::RateLimited),
                resp.headers(),
                self.retry.delay(0, None),
            );
            let headers = resp.headers();
            let header = |name: &str| headers.get(name).and_then(|v| v.to_str().ok());
            if let Some(c) = header("x-repo-commit").filter(|c| is_commit_sha(c)) {
                commit = Some(c.to_ascii_lowercase());
            }
            if let Some(n) = header("x-linked-size").and_then(|v| v.trim().parse().ok()) {
                size = Some(n);
            }
            if let Some(h) = header("x-linked-etag")
                .map(|v| v.trim().trim_start_matches("W/").trim_matches('"'))
                .filter(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()))
            {
                sha256 = Some(h.to_ascii_lowercase());
            }
            if (300..400).contains(&status) {
                let location = header("location")
                    .ok_or_else(|| HfError::Parse("redirect without Location".into()))?;
                let next = reqwest::Url::parse(&url)
                    .and_then(|base| base.join(location))
                    .map_err(|_| HfError::Parse("invalid redirect target".into()))?
                    .to_string();
                if self.same_origin(&next) {
                    url = next;
                    continue;
                }
                return Self::finish_resolve(commit, revision, size, sha256, next, false);
            }
            if matches!(status, 200 | 206) {
                // Small files are served by the resolver itself; nothing was read of the body.
                if size.is_none() {
                    size = header("content-range")
                        .and_then(|v| v.rsplit('/').next())
                        .or_else(|| header("content-length"))
                        .and_then(|v| v.trim().parse().ok());
                }
                return Self::finish_resolve(commit, revision, size, sha256, url, true);
            }
            return Err(reason.into());
        }
        Err(HfError::Parse("too many redirects".into()))
    }

    fn finish_resolve(
        commit: Option<String>,
        revision: &str,
        size: Option<u64>,
        sha256: Option<String>,
        url: String,
        own_origin: bool,
    ) -> Result<PinnedResolve, HfError> {
        let commit = commit
            .or_else(|| is_commit_sha(revision).then(|| revision.to_ascii_lowercase()))
            .ok_or_else(|| HfError::Parse("response carries no valid X-Repo-Commit".into()))?;
        Ok(PinnedResolve {
            commit,
            size,
            sha256,
            url,
            own_origin,
        })
    }

    /// Whether `url` lives under this client's base URL (so the token may be sent to it).
    fn is_own_url(&self, url: &str) -> bool {
        url.strip_prefix(&self.base_url)
            .is_some_and(|rest| rest.starts_with('/'))
    }

    /// `GET {base}/{repo_id}` (the model page).
    pub fn page_url(&self, repo_id: &str) -> String {
        format!("{}/{repo_id}", self.base_url)
    }

    async fn get(&self, url: &str, query: &[(&str, String)]) -> Result<(u16, Fetched), HfError> {
        let mut attempt = 0;
        let bucket = bucket_for_url(url);
        loop {
            let _permit = self.acquire_bucket(bucket).await?;
            let full_url = if query.is_empty() {
                url.to_string()
            } else {
                format!("{url}?{}", encode_query(query))
            };
            let mut req = self
                .http
                .get(full_url)
                .header(reqwest::header::USER_AGENT, &self.user_agent);
            let token = self.token();
            let authenticated = token.is_some();
            if let Some(t) = token {
                req = req.bearer_auth(t);
            }
            let resp = req.send().await?;
            let status = resp.status().as_u16();
            let reason = classify_response(status, resp.headers(), authenticated);
            self.observe_response(
                bucket,
                matches!(reason, HfResponseError::RateLimited),
                resp.headers(),
                self.retry.delay(attempt, None),
            );
            let retryable = matches!(
                reason,
                HfResponseError::RateLimited | HfResponseError::Status(500 | 502..=504)
            );
            if retryable && attempt < self.retry.max_retries {
                tracing::warn!(status, attempt, "Hugging Face request will be retried");
                let retry_after = resp
                    .headers()
                    .get(reqwest::header::RETRY_AFTER)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.parse::<u64>().ok())
                    .map(Duration::from_secs);
                drop(_permit);
                if matches!(reason, HfResponseError::RateLimited) {
                    self.wait_for_bucket(bucket).await;
                } else {
                    tokio::time::sleep(self.retry.delay(attempt, retry_after)).await;
                }
                attempt += 1;
                continue;
            }
            let next_url = resp
                .headers()
                .get(reqwest::header::LINK)
                .and_then(|v| v.to_str().ok())
                .and_then(parse_link_next);
            let body = if status == 200 {
                read_body_capped(resp, MAX_BODY_BYTES).await?
            } else {
                String::new()
            };
            return Ok((
                status,
                Fetched {
                    body,
                    next_url,
                    error: (status != 200).then_some(reason),
                },
            ));
        }
    }

    /// Searches repositories by model format. Returns the page and the cursor of the next one.
    pub async fn search(
        &self,
        q: &SearchQuery,
    ) -> Result<(Vec<ModelSummary>, Option<String>), HfError> {
        let limit = q.limit.unwrap_or(DEFAULT_PAGE_SIZE).clamp(1, MAX_PAGE_SIZE);
        let mut query: Vec<(&str, String)> = vec![("filter", q.format.hf_filter().into())];
        if let Some(task) = q.task.as_deref().filter(|t| !t.is_empty()) {
            query.push(("pipeline_tag", task.to_string()));
        }
        let text = q.query.trim();
        if !text.is_empty() {
            query.push(("search", text.to_string()));
        }
        query.push(("sort", q.sort.hf_param().to_string()));
        query.push(("direction", "-1".into()));
        query.push(("limit", limit.to_string()));
        for field in SEARCH_EXPAND {
            query.push(("expand[]", (*field).to_string()));
        }
        if let Some(c) = q.cursor.as_deref().filter(|c| !c.is_empty()) {
            query.push(("cursor", c.to_string()));
        }
        let (status, fetched) = self
            .get(&format!("{}/api/models", self.base_url), &query)
            .await?;
        match status {
            200 => Ok((
                parse_search(&fetched.body)?,
                fetched.next_url.as_deref().and_then(extract_cursor),
            )),
            _ => Err(fetched.error.unwrap().into()),
        }
    }

    /// `GET /api/models/{repo_id}`.
    pub async fn model_info(&self, repo_id: &str) -> Result<RepoInfo, HfError> {
        check_repo_id(repo_id)?;
        let (status, fetched) = self
            .get(&format!("{}/api/models/{repo_id}", self.base_url), &[])
            .await?;
        match status {
            200 => parse_model_info(&fetched.body),
            _ => Err(fetched.error.unwrap().into()),
        }
    }

    /// Lists the GGUF quantizations of a repository (follows tree pagination).
    pub async fn list_quants(&self, repo_id: &str) -> Result<Vec<QuantVariant>, HfError> {
        self.list_quants_at(repo_id, "main").await
    }

    /// Like [`Self::list_quants`] for `revision` (`main` or a commit id).
    pub async fn list_quants_at(
        &self,
        repo_id: &str,
        revision: &str,
    ) -> Result<Vec<QuantVariant>, HfError> {
        check_repo_id(repo_id)?;
        if revision != "main" && !is_commit_sha(revision) {
            return Err(HfError::Parse("invalid revision".into()));
        }
        let mut url = format!(
            "{}/api/models/{repo_id}/tree/{revision}?recursive=true",
            self.base_url
        );
        let mut entries: Vec<Value> = Vec::new();
        let mut visited = HashSet::new();
        loop {
            if visited.len() == MAX_TREE_PAGES {
                return Err(HfError::Parse("tree pagination exceeds page limit".into()));
            }
            if !visited.insert(url.clone()) {
                return Err(HfError::Parse("cyclic tree pagination".into()));
            }
            let (status, fetched) = self.get(&url, &[]).await?;
            match status {
                200 => {}
                _ => return Err(fetched.error.unwrap().into()),
            }
            let page: Vec<Value> =
                serde_json::from_str(&fetched.body).map_err(|e| HfError::Parse(e.to_string()))?;
            entries.extend(page);
            match fetched.next_url {
                // The token is sent with every page: never follow a `Link` that leaves the API.
                Some(next) if self.is_own_url(&next) => url = next,
                Some(_) => {
                    return Err(HfError::Parse(
                        "pagination link points outside Hugging Face".into(),
                    ))
                }
                None => break,
            }
        }
        parse_tree_entries(entries)
    }

    /// `GET /{repo_id}/raw/main/README.md` without the YAML front matter; `None` if absent.
    pub async fn readme(&self, repo_id: &str) -> Result<Option<String>, HfError> {
        self.readme_at(repo_id, "main").await
    }

    /// Like [`Self::readme`] for `revision` (`main` or a commit id).
    pub async fn readme_at(
        &self,
        repo_id: &str,
        revision: &str,
    ) -> Result<Option<String>, HfError> {
        check_repo_id(repo_id)?;
        if revision != "main" && !is_commit_sha(revision) {
            return Err(HfError::Parse("invalid revision".into()));
        }
        let (status, fetched) = self
            .get(
                &format!("{}/{repo_id}/raw/{revision}/README.md", self.base_url),
                &[],
            )
            .await?;
        match status {
            200 => Ok(Some(strip_front_matter(truncate_utf8(
                &fetched.body,
                MAX_README_BYTES,
            )))),
            404 if matches!(fetched.error, Some(HfResponseError::NotFound)) => Ok(None),
            401 | 403
                if matches!(
                    fetched.error,
                    Some(HfResponseError::Unavailable | HfResponseError::Unauthorized)
                ) =>
            {
                Ok(None)
            }
            _ => Err(fetched.error.unwrap().into()),
        }
    }
}

/// Reads a response body as text, aborting once it exceeds `max` bytes.
async fn read_body_capped(mut resp: reqwest::Response, max: usize) -> Result<String, HfError> {
    let too_big = || HfError::Parse(format!("response larger than {} MiB", max / (1024 * 1024)));
    if resp.content_length().is_some_and(|n| n > max as u64) {
        return Err(too_big());
    }
    let mut buf: Vec<u8> = Vec::new();
    while let Some(chunk) = resp.chunk().await? {
        if buf.len() + chunk.len() > max {
            return Err(too_big());
        }
        buf.extend_from_slice(&chunk);
    }
    String::from_utf8(buf).map_err(|_| HfError::Parse("response is not valid UTF-8".into()))
}

/// Whether `repo_id` is shaped like `owner/name` with only the characters Hugging Face allows
/// (letters, digits, `-`, `_`, `.`). Repository ids are spliced into request URLs and local
/// paths, so anything else (`?`, `#`, `%`, `..`, spaces) is refused.
pub fn is_valid_repo_id(repo_id: &str) -> bool {
    let mut parts = repo_id.split('/');
    let (Some(owner), Some(name), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    [owner, name].iter().all(|p| {
        !p.is_empty()
            && *p != "."
            && *p != ".."
            && p.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    })
}

fn check_repo_id(repo_id: &str) -> Result<(), HfError> {
    if is_valid_repo_id(repo_id) {
        Ok(())
    } else {
        Err(HfError::NotFound(repo_id.to_string()))
    }
}

/// Fields requested in search results (the default response omits most of them).
const SEARCH_EXPAND: &[&str] = &[
    "author",
    "downloads",
    "likes",
    "lastModified",
    "gated",
    "tags",
    "pipeline_tag",
];

fn user_agent() -> String {
    format!(
        "Nido/{} (+{})",
        env!("CARGO_PKG_VERSION"),
        env!("CARGO_PKG_REPOSITORY")
    )
}

/// Percent-encodes everything except unreserved characters (and `/` when `keep_slash`).
fn percent_encode(input: &str, keep_slash: bool) -> String {
    let mut out = String::new();
    for b in input.bytes() {
        if b.is_ascii_alphanumeric()
            || matches!(b, b'-' | b'_' | b'.' | b'~')
            || (keep_slash && b == b'/')
        {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Percent-encodes a repository path (keeps `/`).
fn encode_path(path: &str) -> String {
    percent_encode(path, true)
}

fn encode_query(query: &[(&str, String)]) -> String {
    query
        .iter()
        .map(|(k, v)| format!("{}={}", percent_encode(k, false), percent_encode(v, false)))
        .collect::<Vec<_>>()
        .join("&")
}

fn truncate_utf8(s: &str, max: usize) -> &str {
    if s.len() <= max {
        return s;
    }
    let mut end = max;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

/// Removes a leading `---` YAML block (the model card header).
pub fn strip_front_matter(readme: &str) -> String {
    let trimmed = readme.trim_start_matches('\u{feff}');
    if let Some(rest) = trimmed.strip_prefix("---") {
        if let Some(end) = rest.find("\n---") {
            let after = &rest[end + 4..];
            return after.trim_start_matches(['\r', '\n']).to_string();
        }
    }
    trimmed.to_string()
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if let Some(v) = s
                .get(i + 1..i + 3)
                .and_then(|h| u8::from_str_radix(h, 16).ok())
            {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// URL of the `rel="next"` entry of a `Link` header.
pub fn parse_link_next(header: &str) -> Option<String> {
    header.split(',').find_map(|part| {
        let part = part.trim();
        if !part.contains("rel=\"next\"") {
            return None;
        }
        let start = part.find('<')? + 1;
        let end = part.find('>')?;
        Some(part[start..end].to_string())
    })
}

/// Value of the `cursor` query parameter of a URL, percent-decoded.
pub fn extract_cursor(url: &str) -> Option<String> {
    let query = url.split_once('?')?.1;
    query
        .split('&')
        .find_map(|kv| kv.strip_prefix("cursor="))
        .map(percent_decode)
}

/// Parses `5B`, `0.5B`, `135M` out of a repository name. Returns `(label, billions)`.
pub fn parse_size_from_name(name: &str) -> Option<(String, f64)> {
    let bytes = name.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let boundary_before =
            i == 0 || !bytes[i - 1].is_ascii_alphanumeric() && bytes[i - 1] != b'.';
        if bytes[i].is_ascii_digit() && boundary_before {
            let mut j = i;
            while j < bytes.len() && (bytes[j].is_ascii_digit() || bytes[j] == b'.') {
                j += 1;
            }
            if let Some(&unit) = bytes.get(j) {
                let after = bytes.get(j + 1);
                let boundary_after = after.map_or(true, |c| !c.is_ascii_alphanumeric());
                if matches!(unit, b'B' | b'b' | b'M' | b'm') && boundary_after {
                    if let Ok(n) = name[i..j].parse::<f64>() {
                        let (label_unit, billions) = if matches!(unit, b'B' | b'b') {
                            ('B', n)
                        } else {
                            ('M', n / 1000.0)
                        };
                        if n > 0.0 {
                            return Some((format!("{}{label_unit}", &name[i..j]), billions));
                        }
                    }
                }
            }
            i = j.max(i + 1);
        } else {
            i += 1;
        }
    }
    None
}

#[derive(Deserialize)]
struct RawModel {
    id: Option<String>,
    #[serde(rename = "modelId")]
    model_id: Option<String>,
    author: Option<String>,
    downloads: Option<u64>,
    likes: Option<u64>,
    #[serde(rename = "trendingScore")]
    _trending_score: Option<f64>,
    #[serde(rename = "lastModified")]
    last_modified: Option<String>,
    #[serde(rename = "createdAt")]
    created_at: Option<String>,
    #[serde(default, deserialize_with = "null_as_empty")]
    tags: Vec<String>,
    pipeline_tag: Option<String>,
    #[serde(default)]
    gated: Value,
}

/// Maps an explicit JSON `null` to the default value (`#[serde(default)]` only covers absence).
fn null_as_empty<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

impl RawModel {
    fn into_summary(self) -> Option<ModelSummary> {
        let repo_id = self.id.or(self.model_id)?;
        let (author_part, name) = match repo_id.split_once('/') {
            Some((a, n)) => (a.to_string(), n.to_string()),
            None => (String::new(), repo_id.clone()),
        };
        let size = parse_size_from_name(&name);
        Some(ModelSummary {
            author: self.author.unwrap_or(author_part),
            name,
            repo_id,
            downloads: self.downloads.unwrap_or_default(),
            likes: self.likes.unwrap_or_default(),
            last_modified: self.last_modified.or(self.created_at).unwrap_or_default(),
            tags: self.tags,
            pipeline_tag: self.pipeline_tag,
            gated: is_gated(&self.gated),
            size_label: size.as_ref().map(|s| s.0.clone()),
            size_billions: size.map(|s| s.1),
        })
    }
}

fn is_gated(v: &Value) -> bool {
    match v {
        Value::Bool(b) => *b,
        Value::String(s) => !s.is_empty() && s != "false",
        _ => false,
    }
}

/// Parses the JSON of `GET /api/models?...` (a list of repositories).
pub fn parse_search(json: &str) -> Result<Vec<ModelSummary>, HfError> {
    let raw: Vec<Value> = serde_json::from_str(json).map_err(|e| HfError::Parse(e.to_string()))?;
    Ok(raw
        .into_iter()
        .filter_map(|value| serde_json::from_value::<RawModel>(value).ok())
        .filter_map(RawModel::into_summary)
        .collect())
}

/// Repository information from `GET /api/models/{repo_id}`.
#[derive(Debug, Clone, PartialEq)]
pub struct RepoInfo {
    /// List-level information.
    pub summary: ModelSummary,
    /// Repository commit, when supplied as a 40- or 64-digit hexadecimal ID.
    pub commit: Option<String>,
    /// License from the model card (or the `license:` tag).
    pub license: Option<String>,
    /// First base model.
    pub base_model: Option<String>,
    /// `gguf.total`.
    pub parameter_count: Option<u64>,
    /// `gguf.architecture`.
    pub architecture: Option<String>,
    /// `gguf.context_length`.
    pub context_length: Option<u32>,
}

#[derive(Deserialize)]
struct RawInfo {
    #[serde(flatten)]
    model: RawModel,
    #[serde(rename = "cardData")]
    card_data: Option<Value>,
    sha: Option<String>,
    /// Read leniently: a field of an unexpected type is ignored, not fatal.
    gguf: Option<Value>,
}

/// A non-negative integer, accepting integral or fractional floats (truncated).
fn lenient_u64(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| {
        value
            .as_f64()
            .filter(|f| f.is_finite() && *f >= 0.0 && *f < u64::MAX as f64)
            .map(|f| f as u64)
    })
}

/// Parses the JSON of `GET /api/models/{repo_id}`.
pub fn parse_model_info(json: &str) -> Result<RepoInfo, HfError> {
    let raw: RawInfo = serde_json::from_str(json).map_err(|e| HfError::Parse(e.to_string()))?;
    let tags = raw.model.tags.clone();
    let summary = raw
        .model
        .into_summary()
        .ok_or_else(|| HfError::Parse("missing repository id".into()))?;
    let card = raw.card_data.unwrap_or(Value::Null);
    let license = card
        .get("license")
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| {
            tags.iter()
                .find_map(|t| t.strip_prefix("license:").map(str::to_string))
        });
    let base_model = match card.get("base_model") {
        Some(Value::String(s)) => Some(s.clone()),
        Some(Value::Array(a)) => a.iter().find_map(|v| v.as_str().map(str::to_string)),
        _ => tags.iter().find_map(|t| {
            t.strip_prefix("base_model:")
                .filter(|v| !v.starts_with("quantized:") && !v.starts_with("finetune:"))
                .map(str::to_string)
        }),
    };
    let gguf = raw.gguf.as_ref();
    let parameter_count = gguf.and_then(|g| g.get("total")).and_then(lenient_u64);
    let architecture = gguf
        .and_then(|g| g.get("architecture"))
        .and_then(Value::as_str)
        .map(str::to_string);
    let context_length = gguf
        .and_then(|g| g.get("context_length"))
        .and_then(lenient_u64)
        .and_then(|n| u32::try_from(n).ok());
    Ok(RepoInfo {
        summary,
        commit: raw
            .sha
            .filter(|sha| is_commit_sha(sha))
            .map(|sha| sha.to_ascii_lowercase()),
        license,
        base_model,
        parameter_count,
        architecture,
        context_length,
    })
}

/// Whether a path is a GGUF file that is not a standalone model: multimodal projectors,
/// LoRA adapters and draft / speculative-decoding helpers (MTP, DFlash, EAGLE, draft models).
/// Matches on the alphanumeric tokens of the file name and of its directories.
fn is_auxiliary(path: &str) -> bool {
    const PREFIXES: &[&str] = &[
        "mmproj", "mtp", "dflash", "eagle", "draft", "lora", "imatrix",
    ];
    path.to_ascii_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|token| PREFIXES.iter().any(|p| token.starts_with(p)))
}

/// Parses the JSON of `GET /api/models/{repo}/tree/main?recursive=true` into grouped
/// quantizations. Ignores auxiliary and non-GGUF files and files without a quant name.
pub fn parse_tree(json: &str) -> Result<Vec<QuantVariant>, HfError> {
    let entries: Vec<Value> =
        serde_json::from_str(json).map_err(|e| HfError::Parse(e.to_string()))?;
    parse_tree_entries(entries)
}

fn parse_tree_entries(entries: Vec<Value>) -> Result<Vec<QuantVariant>, HfError> {
    #[derive(Deserialize)]
    struct Entry {
        #[serde(rename = "type")]
        kind: Option<String>,
        path: String,
        #[serde(default)]
        size: u64,
        lfs: Option<Lfs>,
    }
    #[derive(Deserialize)]
    struct Lfs {
        oid: Option<String>,
    }

    let mut groups: Vec<QuantVariant> = Vec::new();
    for value in entries {
        let Ok(e) = serde_json::from_value::<Entry>(value) else {
            continue;
        };
        if e.kind.as_deref().is_some_and(|kind| kind != "file")
            || !e.path.to_ascii_lowercase().ends_with(".gguf")
        {
            continue;
        }
        if is_auxiliary(&e.path) {
            continue;
        }
        let file_name = e.path.rsplit('/').next().unwrap_or(&e.path);
        let Some(quant) = Quant::parse(&e.path) else {
            continue;
        };
        let file = GgufFile {
            split: parse_split(file_name),
            sha256: e.lfs.and_then(|l| l.oid),
            size: e.size,
            path: e.path,
        };
        match groups
            .iter_mut()
            .find(|g| g.quant == quant && same_split_set(g.files.first(), &file))
        {
            Some(g) => {
                g.total_size = g.total_size.saturating_add(file.size);
                g.files.push(file);
            }
            None => groups.push(QuantVariant {
                quant,
                total_size: file.size,
                files: vec![file],
            }),
        }
    }
    for g in &mut groups {
        g.files.sort_by(|a, b| a.path.cmp(&b.path));
    }
    let mut groups = dedupe_by_quant(groups);
    // Best quality first; unranked quantizations (below Q3_K_S) last; larger first on ties.
    groups.sort_by(|a, b| {
        b.quant
            .quality_rank()
            .unwrap_or(0)
            .cmp(&a.quant.quality_rank().unwrap_or(0))
            .then(b.total_size.cmp(&a.total_size))
    });
    Ok(groups)
}

/// Some repositories ship the same quantization twice (e.g. `Q4_K_M/` and `UD-Q4_K_M/`).
/// Keep one variant per quantization, preferring a standard (non `UD-`) build.
fn dedupe_by_quant(mut groups: Vec<QuantVariant>) -> Vec<QuantVariant> {
    groups.sort_by(|a, b| {
        a.quant
            .as_str()
            .cmp(b.quant.as_str())
            .then_with(|| is_dynamic(a).cmp(&is_dynamic(b)))
            .then_with(|| a.files[0].path.cmp(&b.files[0].path))
    });
    groups.dedup_by(|later, earlier| later.quant == earlier.quant);
    groups
}

fn is_dynamic(v: &QuantVariant) -> bool {
    v.files
        .first()
        .is_some_and(|f| f.path.to_ascii_uppercase().contains("UD-"))
}

/// Two files belong to the same group when both are split parts of the same set (same
/// directory and prefix); non-split files always form their own group.
fn same_split_set(existing: Option<&GgufFile>, new: &GgufFile) -> bool {
    let Some(existing) = existing else {
        return false;
    };
    match (existing.split, new.split) {
        (Some((_, t1)), Some((_, t2))) => {
            t1 == t2 && split_prefix(&existing.path) == split_prefix(&new.path)
        }
        _ => false,
    }
}

fn split_prefix(path: &str) -> &str {
    path.rfind("-of-")
        .and_then(|i| path[..i].rfind('-'))
        .map_or(path, |i| &path[..i])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(entries: &[(&str, u64)]) -> String {
        let items: Vec<String> = entries
            .iter()
            .map(|(p, s)| format!(r#"{{"type":"file","path":"{p}","size":{s}}}"#))
            .collect();
        format!("[{}]", items.join(","))
    }

    #[test]
    fn response_classifier_prioritizes_headers_and_sanitizes() {
        use reqwest::header::{HeaderMap, HeaderValue};
        let mut headers = HeaderMap::new();
        headers.insert("x-error-code", HeaderValue::from_static("GatedRepo"));
        headers.insert(
            "x-error-message",
            HeaderValue::from_static("repository not found"),
        );
        assert_eq!(
            classify_response(402, &headers, false),
            HfResponseError::Gated
        );
        for (code, expected) in [
            ("RepoNotFound", HfResponseError::Unavailable),
            ("RevisionNotFound", HfResponseError::NotFound),
            ("EntryNotFound", HfResponseError::NotFound),
            ("EgressLimitReached", HfResponseError::Egress),
            ("RepoDisabled", HfResponseError::Disabled),
        ] {
            headers.insert("x-error-code", HeaderValue::from_str(code).unwrap());
            assert_eq!(classify_response(500, &headers, false), expected);
        }
        headers.remove("x-error-code");
        let recorded = include_str!("../../tests/fixtures/hf/api/c1_gated_resolve.headers");
        let message = recorded
            .lines()
            .find_map(|line| line.strip_prefix("x-error-message: "))
            .unwrap()
            .trim();
        headers.insert("x-error-message", HeaderValue::from_str(message).unwrap());
        assert_eq!(
            classify_response(403, &headers, false),
            HfResponseError::Gated
        );
        headers.insert(
            "x-error-message",
            HeaderValue::from_static("repository not found"),
        );
        assert_eq!(
            classify_response(500, &headers, false),
            HfResponseError::Unavailable
        );
        headers.clear();
        assert_eq!(
            classify_response(401, &headers, false),
            HfResponseError::Unavailable
        );
        assert_eq!(
            classify_response(429, &headers, false),
            HfResponseError::RateLimited
        );
        assert_eq!(
            classify_response(402, &headers, false),
            HfResponseError::Egress
        );
    }

    #[tokio::test]
    async fn rate_limit_response_blocks_only_its_bucket() {
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/limited"))
            .respond_with(
                ResponseTemplate::new(429)
                    .insert_header("ratelimit", "\"api\";r=0;t=1")
                    .insert_header("ratelimit-policy", "\"fixed window\";\"api\";q=500;w=300"),
            )
            .expect(1)
            .mount(&server)
            .await;
        let client = HfClient::with_base_url(&server.uri(), None)
            .unwrap()
            .with_retry_policy(RetryPolicy {
                max_retries: 0,
                base_delay: Duration::from_millis(5),
            });
        let (status, _) = client
            .get(&format!("{}/limited", server.uri()), &[])
            .await
            .unwrap();
        assert_eq!(status, 429);
        assert!(
            client
                .rate_limits()
                .bucket("api")
                .unwrap()
                .blocked_until
                .unwrap()
                > std::time::Instant::now()
        );
        assert!(
            tokio::time::timeout(Duration::from_millis(20), client.wait_for_bucket("api"))
                .await
                .is_err()
        );
        assert!(tokio::time::timeout(
            Duration::from_millis(20),
            client.wait_for_bucket("resolvers")
        )
        .await
        .is_ok());
        assert!(client.background_budget_low("api"));
    }

    #[tokio::test]
    async fn readme_rate_limit_blocks_the_resolvers_bucket_not_api() {
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/o/n/raw/main/README.md"))
            .respond_with(
                ResponseTemplate::new(429)
                    .insert_header("ratelimit", "\"resolvers\";r=0;t=30")
                    .insert_header("retry-after", "30"),
            )
            .mount(&server)
            .await;
        let client = HfClient::with_base_url(&server.uri(), None)
            .unwrap()
            .with_retry_policy(RetryPolicy {
                max_retries: 0,
                base_delay: Duration::from_millis(5),
            });
        let (status, _) = client
            .get(&format!("{}/o/n/raw/main/README.md", server.uri()), &[])
            .await
            .unwrap();
        assert_eq!(status, 429);
        let now = std::time::Instant::now();
        assert!(client
            .rate_limits()
            .bucket("resolvers")
            .unwrap()
            .blocked_until
            .is_some_and(|d| d > now));
        assert!(client
            .rate_limits()
            .bucket("api")
            .is_none_or(|b| b.blocked_until.is_none()));
    }

    #[test]
    fn bucket_is_chosen_from_the_path_not_a_substring() {
        let base = "https://example.test";
        assert_eq!(
            bucket_for_url(&format!("{base}/o/n/resolve/main/f")),
            "resolvers"
        );
        assert_eq!(
            bucket_for_url(&format!("{base}/o/n/raw/main/README.md")),
            "resolvers"
        );
        assert_eq!(bucket_for_url(&format!("{base}/api/models/o/raw")), "api");
        assert_eq!(
            bucket_for_url(&format!("{base}/api/models/o/n/tree/x/raw/y")),
            "api"
        );
        assert_eq!(bucket_for_url(&format!("{base}/raw/n/tree/main")), "api");
    }

    #[test]
    fn exhausted_window_on_a_success_blocks_its_bucket_until_reset() {
        let client = HfClient::new(None).unwrap();
        let mut headers = reqwest::header::HeaderMap::new();
        headers.insert("ratelimit", "\"api\";r=0;t=10".parse().unwrap());
        client.observe_response("api", false, &headers, Duration::from_secs(30));
        let delay = client
            .rate_limits()
            .bucket("api")
            .unwrap()
            .blocked_until
            .expect("blocked")
            .duration_since(std::time::Instant::now());
        assert!(delay >= Duration::from_secs(10) && delay < Duration::from_secs(12));
        // A response with budget left, or without a reset time, blocks nothing.
        let other = HfClient::new(None).unwrap();
        let mut ok = reqwest::header::HeaderMap::new();
        ok.insert("ratelimit", "\"api\";r=3;t=10".parse().unwrap());
        other.observe_response("api", false, &ok, Duration::from_secs(30));
        let mut no_reset = reqwest::header::HeaderMap::new();
        no_reset.insert("ratelimit", "\"api\";r=0".parse().unwrap());
        other.observe_response("api", false, &no_reset, Duration::from_secs(30));
        assert!(other
            .rate_limits()
            .bucket("api")
            .unwrap()
            .blocked_until
            .is_none());
    }

    #[test]
    fn model_info_tolerates_null_tags() {
        let info = parse_model_info(r#"{"id":"o/n","tags":null,"sha":null}"#).unwrap();
        assert_eq!(info.summary.repo_id, "o/n");
        assert!(info.license.is_none());
    }

    #[test]
    fn model_info_ignores_gguf_fields_of_unexpected_types() {
        let info = parse_model_info(
            r#"{"id":"o/n","gguf":{"total":7.5e9,"architecture":3,"context_length":9999999999}}"#,
        )
        .unwrap();
        assert_eq!(info.parameter_count, Some(7_500_000_000));
        assert_eq!(info.architecture, None);
        assert_eq!(info.context_length, None);
        let info = parse_model_info(
            r#"{"id":"o/n","gguf":{"total":"x","architecture":"llama","context_length":4096.0}}"#,
        )
        .unwrap();
        assert_eq!(info.parameter_count, None);
        assert_eq!(info.architecture.as_deref(), Some("llama"));
        assert_eq!(info.context_length, Some(4096));
        assert!(parse_model_info(r#"{"id":"o/n","gguf":"oops"}"#).is_ok());
    }

    #[test]
    fn retry_after_used_when_current_reset_is_missing() {
        let client = HfClient::new(None).unwrap();
        let mut headers = reqwest::header::HeaderMap::new();
        headers.insert("ratelimit", "\"api\";r=0;t=invalid".parse().unwrap());
        headers.insert(reqwest::header::RETRY_AFTER, "4".parse().unwrap());
        client.observe_response("api", true, &headers, Duration::from_secs(30));
        let delay = client
            .rate_limits()
            .bucket("api")
            .unwrap()
            .blocked_until
            .unwrap()
            .duration_since(std::time::Instant::now());
        assert!(delay >= Duration::from_secs(3) && delay < Duration::from_secs(5));
    }

    #[test]
    fn recorded_anonymous_401_and_429_headers() {
        fn parse(raw: &str) -> (u16, reqwest::header::HeaderMap) {
            let mut lines = raw.lines();
            let status = lines
                .next()
                .unwrap()
                .split_whitespace()
                .nth(1)
                .unwrap()
                .parse()
                .unwrap();
            let mut headers = reqwest::header::HeaderMap::new();
            for line in lines {
                if let Some((name, value)) = line.split_once(':') {
                    if let (Ok(name), Ok(value)) = (
                        reqwest::header::HeaderName::from_bytes(name.as_bytes()),
                        reqwest::header::HeaderValue::from_str(value.trim()),
                    ) {
                        headers.append(name, value);
                    }
                }
            }
            (status, headers)
        }
        for (raw, expected) in [
            (
                include_str!("../../tests/fixtures/hf/api/c1_unknown_modelinfo.headers"),
                HfResponseError::Unavailable,
            ),
            (
                include_str!("../../tests/fixtures/hf/api/a2_429.headers"),
                HfResponseError::RateLimited,
            ),
        ] {
            let (status, headers) = parse(raw);
            assert_eq!(classify_response(status, &headers, false), expected);
        }
    }

    #[tokio::test]
    async fn catalog_follows_307_and_maps_error_headers() {
        use wiremock::matchers::path;
        use wiremock::{Mock, MockServer, ResponseTemplate};
        let server = MockServer::start().await;
        Mock::given(path("/api/models/old/name"))
            .respond_with(
                ResponseTemplate::new(307).insert_header("location", "/api/models/new/name"),
            )
            .mount(&server)
            .await;
        Mock::given(path("/api/models/new/name"))
            .respond_with(ResponseTemplate::new(402).insert_header("x-error-code", "RepoDisabled"))
            .mount(&server)
            .await;
        let client = HfClient::with_base_url(&server.uri(), None).unwrap();
        assert!(matches!(
            client.model_info("old/name").await,
            Err(HfError::Response(HfResponseError::Disabled))
        ));
    }

    #[test]
    fn groups_split_parts_and_ignores_mmproj() {
        let json = tree(&[
            ("README.md", 10),
            ("mmproj-F16.gguf", 999),
            ("m-Q4_K_M-00001-of-00002.gguf", 100),
            ("m-Q4_K_M-00002-of-00002.gguf", 50),
            ("m-Q8_0.gguf", 200),
            ("weird.gguf", 5),
            ("MTP/mtp-m-Q8_0.gguf", 7),
            ("m-Q8_0-mtp.gguf", 7),
            ("DFlash2/m-Q4_K_M.gguf", 7),
            ("eagle3-m-Q8_0.gguf", 7),
            ("m-LoRA-r2-F16.gguf", 7),
            ("m-LoRA-r2-F16.gguf", 7),
        ]);
        let g = parse_tree(&json).unwrap();
        assert_eq!(g.len(), 2);
        let q4 = g.iter().find(|g| g.quant.as_str() == "Q4_K_M").unwrap();
        assert_eq!(q4.total_size, 150);
        assert_eq!(q4.files.len(), 2);
        assert_eq!(q4.metadata_file().unwrap().split, Some((1, 2)));
        let q8 = g.iter().find(|g| g.quant.as_str() == "Q8_0").unwrap();
        assert_eq!(q8.files.len(), 1);
        assert_eq!(q8.total_size, 200);
    }

    #[test]
    fn duplicate_quant_keeps_the_standard_build() {
        let json = tree(&[
            ("UD-Q4_K_M/m-UD-Q4_K_M.gguf", 10),
            ("Q4_K_M/m-Q4_K_M.gguf", 20),
        ]);
        let g = parse_tree(&json).unwrap();
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].files[0].path, "Q4_K_M/m-Q4_K_M.gguf");
    }

    #[test]
    fn resolve_url_encodes() {
        let c = HfClient::with_base_url("https://example.test/", None).unwrap();
        assert_eq!(
            c.resolve_url("a/b", "dir/my file.gguf"),
            "https://example.test/a/b/resolve/main/dir/my%20file.gguf"
        );
    }

    #[tokio::test]
    async fn validation_uses_candidate_and_preserves_active_token() {
        use wiremock::matchers::{header, method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/whoami-v2"))
            .and(header("authorization", "Bearer candidate"))
            .respond_with(ResponseTemplate::new(200))
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/whoami-v2"))
            .and(header("authorization", "Bearer invalid"))
            .respond_with(ResponseTemplate::new(401))
            .expect(1)
            .mount(&server)
            .await;
        let client = HfClient::with_base_url(&server.uri(), Some("previous".into())).unwrap();
        assert!(client.validate_token("candidate").await.is_ok());
        assert!(matches!(
            client.validate_token("invalid").await,
            Err(HfError::Unauthorized(_))
        ));
        assert_eq!(client.token().as_deref(), Some("previous"));
    }

    #[test]
    fn debug_redacts_token() {
        let c = HfClient::new(Some("hf_secret".into())).unwrap();
        assert!(!format!("{c:?}").contains("hf_secret"));
    }

    #[test]
    fn size_labels() {
        let s = |n: &str| parse_size_from_name(n).map(|(l, b)| (l, (b * 1000.0).round() / 1000.0));
        assert_eq!(s("Qwen3.8-27B-GGUF"), Some(("27B".into(), 27.0)));
        assert_eq!(s("Qwen2.5-0.5B-Instruct-GGUF"), Some(("0.5B".into(), 0.5)));
        assert_eq!(s("Qwen4-35B-A3B-GGUF"), Some(("35B".into(), 35.0)));
        assert_eq!(s("SmolLM2-135M-Instruct"), Some(("135M".into(), 0.135)));
        assert_eq!(s("Qwen3.8-Flash-Next-GGUF"), None);
        assert_eq!(s("model-Q4_K_M"), None);
        assert_eq!(s("Llama-3.2-3B-Instruct"), Some(("3B".into(), 3.0)));
    }

    #[test]
    fn repo_ids_are_checked() {
        assert!(is_valid_repo_id("Qwen/Qwen2.5-0.5B-Instruct-GGUF"));
        assert!(is_valid_repo_id("a_b/c.d-e"));
        for bad in [
            "", "x", "a/b/c", "a/", "/b", "../b", "a/..", "a/b?x=1", "a/b#f", "a/b%2e", "a b/c",
            "a/b\\c",
        ] {
            assert!(!is_valid_repo_id(bad), "{bad:?}");
        }
    }

    #[tokio::test]
    async fn oversized_responses_are_rejected() {
        use wiremock::matchers::method;
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(vec![b' '; MAX_BODY_BYTES + 1]))
            .mount(&server)
            .await;
        let client = HfClient::with_base_url(&server.uri(), None).unwrap();
        assert!(matches!(client.readme("a/b").await, Err(HfError::Parse(_))));
    }

    #[tokio::test]
    async fn invalid_repo_ids_never_reach_the_network() {
        let client = HfClient::with_base_url("http://127.0.0.1:9", None).unwrap();
        assert!(matches!(
            client.model_info("a/b?x").await,
            Err(HfError::NotFound(_))
        ));
        assert!(matches!(
            client.list_quants("../x").await,
            Err(HfError::NotFound(_))
        ));
    }

    #[tokio::test]
    async fn tree_pagination_never_leaves_the_api_host() {
        use wiremock::matchers::{header, method};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let server = MockServer::start().await;
        let evil = MockServer::start().await;
        Mock::given(method("GET"))
            .and(header("authorization", "Bearer hf_secret"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_string("[]")
                    .insert_header(
                        "Link",
                        format!("<{}/steal>; rel=\"next\"", evil.uri()).as_str(),
                    ),
            )
            .mount(&server)
            .await;
        let client = HfClient::with_base_url(&server.uri(), Some("hf_secret".into())).unwrap();
        assert!(matches!(
            client.list_quants("a/b").await,
            Err(HfError::Parse(_))
        ));
        assert!(
            evil.received_requests().await.unwrap().is_empty(),
            "the token must not be sent to another host"
        );
    }

    #[test]
    fn link_header_cursor() {
        let h = "<https://huggingface.co/api/models?limit=3&cursor=ab%2Bc%3D>; rel=\"next\"";
        let next = parse_link_next(h).unwrap();
        assert_eq!(extract_cursor(&next).as_deref(), Some("ab+c="));
        assert_eq!(parse_link_next("<x>; rel=\"prev\""), None);
    }

    #[test]
    fn front_matter_is_stripped() {
        assert_eq!(strip_front_matter("---\na: b\n---\n# Title\n"), "# Title\n");
        assert_eq!(strip_front_matter("# Title"), "# Title");
        assert_eq!(strip_front_matter("---\nunterminated"), "---\nunterminated");
    }

    #[test]
    fn audit_search_and_tolerant_items() {
        let fixture = include_str!("../../tests/fixtures/hf/api/b8_top_trending.body");
        assert!(!parse_search(fixture).unwrap().is_empty());
        let models = parse_search(r#"[{"id":"a/one","downloads":null,"likes":null,"trendingScore":1.5,"gated":"auto"},{"id":12},{"id":"a/two","gated":false}]"#).unwrap();
        assert_eq!(models.len(), 2);
        assert_eq!(models[0].downloads, 0);
        assert_eq!(models[0].likes, 0);
        assert!(models[0].gated);
    }

    #[test]
    fn audit_tree_and_tolerant_entries() {
        let fixture = include_str!("../../tests/fixtures/hf/api/b6_kimi_page1.body");
        parse_tree(fixture).unwrap();
        let variants = parse_tree(r#"[{"path":"Q4_K_M/model-Q4_K_M.gguf","size":42,"lfs":{}},{"type":"file","path":"model-Q8_0.gguf","size":20},{"type":"directory","path":"skip-Q5_K_M.gguf"},{"path":42}]"#).unwrap();
        assert_eq!(variants.len(), 2);
        assert!(variants.iter().all(|v| v.files[0].sha256.is_none()));
        assert!(variants
            .iter()
            .any(|v| v.files[0].path.starts_with("Q4_K_M/")));
    }

    #[test]
    fn model_info_handles_base_model_shapes_and_commit_lengths() {
        for sha in ["a".repeat(40), "b".repeat(64)] {
            for base in [
                serde_json::json!("org/base"),
                serde_json::json!(["org/base", "org/other"]),
            ] {
                let value =
                    serde_json::json!({"id":"a/b","sha":sha,"cardData":{"base_model":base}});
                let info = parse_model_info(&value.to_string()).unwrap();
                assert_eq!(info.base_model.as_deref(), Some("org/base"));
                assert_eq!(info.commit.as_deref(), Some(sha.as_str()));
            }
        }
        let invalid = parse_model_info(r#"{"id":"a/b","sha":"invalid"}"#).unwrap();
        assert_eq!(invalid.commit, None);
        let fixture = include_str!("../../tests/fixtures/hf/api/a1_model_info.body");
        parse_model_info(fixture).unwrap();
    }

    #[tokio::test]
    async fn tree_follows_more_than_five_pages_and_rejects_cycles() {
        use wiremock::matchers::{method, path, query_param};
        use wiremock::{Mock, MockServer, ResponseTemplate};
        let server = MockServer::start().await;
        let tree_path = "/api/models/a/b/tree/main";
        for page in 0..7 {
            let mut response = ResponseTemplate::new(200).set_body_string(if page == 6 {
                r#"[{"type":"file","path":"Q4_K_M/model-Q4_K_M.gguf","size":42}]"#
            } else {
                "[]"
            });
            if page < 6 {
                response = response.insert_header(
                    "Link",
                    format!(
                        "<{}/api/models/a/b/tree/main?page={}>; rel=\"next\"",
                        server.uri(),
                        page + 1
                    )
                    .as_str(),
                );
            }
            let mock = Mock::given(method("GET")).and(path(tree_path));
            if page == 0 {
                mock.and(query_param("recursive", "true"))
                    .respond_with(response)
                    .mount(&server)
                    .await;
            } else {
                mock.and(query_param("page", page.to_string()))
                    .respond_with(response)
                    .mount(&server)
                    .await;
            }
        }
        let client = HfClient::with_base_url(&server.uri(), None).unwrap();
        let variants = client.list_quants("a/b").await.unwrap();
        assert_eq!(variants.len(), 1);
        assert_eq!(server.received_requests().await.unwrap().len(), 7);

        let cyclic = MockServer::start().await;
        let link = format!(
            "<{}/api/models/a/b/tree/main?recursive=true>; rel=\"next\"",
            cyclic.uri()
        );
        Mock::given(method("GET"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_string("[]")
                    .insert_header("Link", link.as_str()),
            )
            .mount(&cyclic)
            .await;
        let client = HfClient::with_base_url(&cyclic.uri(), None).unwrap();
        assert!(matches!(
            client.list_quants("a/b").await,
            Err(HfError::Parse(_))
        ));
        assert_eq!(cyclic.received_requests().await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn tree_reports_page_limit_instead_of_truncating() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use wiremock::matchers::method;
        use wiremock::{Mock, MockServer, ResponseTemplate};
        let server = MockServer::start().await;
        let base = server.uri();
        let count = Arc::new(AtomicUsize::new(0));
        let calls = Arc::clone(&count);
        Mock::given(method("GET"))
            .respond_with(move |_: &wiremock::Request| {
                let page = calls.fetch_add(1, Ordering::SeqCst) + 1;
                let link = format!("<{base}/api/models/a/b/tree/main?page={page}>; rel=\"next\"");
                ResponseTemplate::new(200)
                    .set_body_string("[]")
                    .insert_header("Link", link.as_str())
            })
            .mount(&server)
            .await;
        let client = HfClient::with_base_url(&server.uri(), None).unwrap();
        assert!(
            matches!(client.list_quants("a/b").await, Err(HfError::Parse(message)) if message.contains("page limit"))
        );
        assert_eq!(count.load(Ordering::SeqCst), MAX_TREE_PAGES);
    }

    #[test]
    fn gated_variants() {
        assert!(is_gated(&Value::String("manual".into())));
        assert!(is_gated(&Value::Bool(true)));
        assert!(!is_gated(&Value::Bool(false)));
        assert!(!is_gated(&Value::Null));
    }
}
