//! Recommendations (SPEC §4.4): a curated seed list merged with the most downloaded GGUF
//! repositories, scored against this Mac.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::time::Duration;

use serde::Deserialize;

use super::approx::{approximate_metadata, infer_params_billions};
use super::models::{
    ModelDetails, RecommendationSection, RecommendedModel, SearchQuery, SearchSort, SectionId,
};
use super::snapshot::SnapshotFile;
use super::{
    jittered_ttl_ms, variant_estimates, CachedPage, CatalogError, CatalogService, DETAILS_TTL_MS,
    SEARCH_TTL_MS,
};
use crate::estimate::{Estimate, EstimateEnv, Quant, Rating};

/// Maximum number of models in a section.
pub const SECTION_SIZE: usize = 6;
/// Maximum number of non-seed repositories taken from the "most downloaded" list.
pub const MAX_TOP_DOWNLOADS: usize = 12;
/// Models up to this size (billions of parameters) count as "fast & light".
pub const SMALL_MODEL_MAX_BILLIONS: f64 = 4.5;

/// The curated seed list, bundled as `recommend_seeds.json`.
#[derive(Debug, Default, Clone, Deserialize)]
pub struct Seeds {
    /// General-purpose chat models.
    pub general: Vec<String>,
    /// Coding models.
    pub coding: Vec<String>,
    /// Small and fast models.
    pub small_fast: Vec<String>,
    /// Reasoning models.
    pub reasoning: Vec<String>,
}

/// The parsed seed list (empty if the bundled JSON were ever invalid; a unit test guards it).
pub fn seeds() -> &'static Seeds {
    static SEEDS: OnceLock<Seeds> = OnceLock::new();
    SEEDS.get_or_init(|| {
        serde_json::from_str(include_str!("recommend_seeds.json")).unwrap_or_default()
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Category {
    General,
    Coding,
    SmallFast,
    Reasoning,
}

#[derive(Debug, Clone)]
struct Candidate {
    category: Category,
    details: ModelDetails,
    quant: Quant,
    estimate: Estimate,
    params_billions: f64,
    score: f64,
}

impl Candidate {
    fn base_key(&self) -> String {
        match &self.details.base_model {
            Some(b) => b.to_lowercase(),
            None => {
                let name = self.details.summary.name.to_lowercase();
                name.strip_suffix("-gguf").unwrap_or(&name).to_string()
            }
        }
    }

    fn into_model(self) -> RecommendedModel {
        RecommendedModel {
            summary: self.details.summary,
            quant: self.quant,
            estimate: self.estimate,
        }
    }
}

/// `score = quality(params, quant) x fit_bonus(rating) x ln(downloads)`.
pub(crate) fn score(params_billions: f64, quant: &Quant, rating: Rating, downloads: u64) -> f64 {
    let quant_factor = quant
        .quality_rank()
        .map_or(0.4, |r| (f64::from(r) / 12.0).clamp(0.4, 1.0));
    let quality = (1.0 + params_billions).ln() * quant_factor;
    let fit_bonus = match rating {
        Rating::Good => 1.0,
        Rating::Fair => 0.6,
        Rating::Poor | Rating::WontFit => 0.0,
    };
    quality * fit_bonus * (downloads.max(3) as f64).ln()
}

/// Pacing of the background refresh of recommended repositories (issue #15).
///
/// Defaults: wait 30 s after the screen opens, then refresh at most 6 repositories (2 calls
/// each) one every 10 s, i.e. about 0.2 call/s against the 500 calls / 300 s anonymous `api`
/// window, and always through `pace_background` so a low observed budget slows it further.
#[derive(Debug, Clone, Copy)]
pub struct RefreshPolicy {
    /// Whether `recommendations` starts a background pass at all.
    pub enabled: bool,
    /// Delay before the first request of a pass.
    pub initial_delay: Duration,
    /// Pause between two repositories.
    pub spacing: Duration,
    /// Repositories refreshed per pass (stalest first).
    pub max_repos_per_pass: usize,
}

impl Default for RefreshPolicy {
    fn default() -> Self {
        Self {
            enabled: true,
            initial_delay: Duration::from_secs(30),
            spacing: Duration::from_secs(10),
            max_repos_per_pass: 6,
        }
    }
}

/// Outcome of one background refresh pass.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RefreshReport {
    /// Repositories whose details were refreshed.
    pub refreshed: usize,
    /// True when the pass stopped early (rate limit, offline, budget).
    pub aborted: bool,
}

/// Releases the single-flight flag when a pass ends, however it ends.
struct RefreshGuard<'a>(&'a AtomicBool);

impl Drop for RefreshGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

fn top_downloads_query() -> SearchQuery {
    SearchQuery {
        sort: SearchSort::Downloads,
        task: Some("text-generation".into()),
        limit: Some(40),
        ..SearchQuery::default()
    }
}

impl CatalogService {
    /// Seed repositories plus the non-seed repositories of the cached "top downloads" list
    /// (any age, never fetched here).
    async fn recommendation_pool(&self) -> Vec<(String, Category)> {
        let mut pool: Vec<(String, Category)> = Vec::new();
        let seeds = seeds();
        for (list, cat) in [
            (&seeds.general, Category::General),
            (&seeds.coding, Category::Coding),
            (&seeds.small_fast, Category::SmallFast),
            (&seeds.reasoning, Category::Reasoning),
        ] {
            pool.extend(list.iter().map(|r| (r.clone(), cat)));
        }
        let known: HashSet<String> = pool.iter().map(|(r, _)| r.to_lowercase()).collect();
        let key = Self::search_key(&top_downloads_query());
        if let Ok(Some(entry)) = self.cache().get::<CachedPage>(&key).await {
            pool.extend(
                entry
                    .value
                    .items
                    .into_iter()
                    .filter(|m| !m.gated && !known.contains(&m.repo_id.to_lowercase()))
                    .take(MAX_TOP_DOWNLOADS)
                    .map(|m| {
                        let cat = infer_category(&m.name, &m.tags, m.size_billions);
                        (m.repo_id, cat)
                    }),
            );
        }
        pool
    }

    /// Details from the local cache (any age), else the bundled snapshot. Never touches the
    /// network.
    async fn local_details(&self, repo_id: &str) -> Option<ModelDetails> {
        if let Ok(Some(entry)) = self
            .cache()
            .get::<ModelDetails>(&format!("details:{repo_id}"))
            .await
        {
            let mut details = entry.value;
            details.stale = false;
            return Some(details);
        }
        self.inner.snapshot.get(repo_id).cloned()
    }

    /// `get_recommendations`: sections tailored to this Mac, built from the local cache and
    /// the bundled snapshot with no network request, so the first open is instant and the
    /// screen works offline. A slow background pass then refreshes stale repositories within
    /// the rate-limit budget (see [`RefreshPolicy`]); its results show up on the next open.
    pub async fn recommendations(
        &self,
        context_length: u32,
    ) -> Result<Vec<RecommendationSection>, CatalogError> {
        let env = self.env().await?;
        let pool = self.recommendation_pool().await;
        let mut candidates = Vec::new();
        for (repo, cat) in &pool {
            if let Some(c) = self
                .evaluate_local(repo, *cat, context_length, &env)
                .await?
            {
                candidates.push(c);
            }
        }
        self.spawn_background_refresh();
        Ok(build_sections(dedupe(candidates)))
    }

    fn spawn_background_refresh(&self) {
        let policy = self.inner.refresh;
        if !policy.enabled || self.inner.refreshing.load(Ordering::SeqCst) {
            return;
        }
        let svc = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(policy.initial_delay).await;
            let _ = svc.refresh_recommendations().await;
        });
    }

    /// One slow background pass: refreshes the stalest recommended repositories (missing or
    /// expired details, jittered TTL), one at a time, waiting `spacing` between repositories
    /// and going through `pace_background` before each request. Stops at the first transient
    /// error (rate limit, offline) instead of retrying. At most one pass runs at a time.
    pub async fn refresh_recommendations(&self) -> RefreshReport {
        let policy = self.inner.refresh;
        let mut report = RefreshReport::default();
        if self.inner.refreshing.swap(true, Ordering::SeqCst) {
            return report;
        }
        let _guard = RefreshGuard(&self.inner.refreshing);
        let cache = self.cache();
        let now = cache.now_ms();
        // Age of each pool entry: `i64::MAX` when never cached (served from the snapshot).
        let mut due: Vec<(i64, String)> = Vec::new();
        for (repo, _) in self.recommendation_pool().await {
            let key = format!("details:{repo}");
            let ttl = jittered_ttl_ms(DETAILS_TTL_MS, &key);
            match cache.get::<ModelDetails>(&key).await {
                Ok(Some(e)) if e.is_fresh(ttl, now) => {}
                Ok(Some(e)) => due.push((now.saturating_sub(e.fetched_at), repo)),
                _ => due.push((i64::MAX, repo)),
            }
        }
        due.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        due.truncate(policy.max_repos_per_pass);
        for (i, (_, repo)) in due.iter().enumerate() {
            if i > 0 {
                tokio::time::sleep(policy.spacing).await;
            }
            self.hf().pace_background("api").await;
            match self.core_details(repo).await {
                Ok(d) if !d.stale => report.refreshed += 1,
                // Stale means the fetch failed transiently: stop, do not hammer.
                Ok(_) => {
                    report.aborted = true;
                    return report;
                }
                Err(CatalogError::Hf(e)) if e.is_transient() => {
                    report.aborted = true;
                    return report;
                }
                // A repository that vanished or is unavailable must not block the others.
                Err(_) => {}
            }
        }
        // The "top downloads" list itself: one call when expired, only with budget to spare.
        let query = top_downloads_query();
        if !self.hf().background_budget_low("api") {
            let key = Self::search_key(&query);
            let expired = !matches!(
                cache.get::<CachedPage>(&key).await,
                Ok(Some(e)) if e.is_fresh(SEARCH_TTL_MS, now)
            );
            if expired {
                self.hf().pace_background("api").await;
                let _ = self.search(&query).await;
            }
        }
        report
    }

    /// Capture tool for the bundled snapshot: fetches every seed repository from the
    /// configured Hugging Face base URL, one at a time. Used by `nido-cli snapshot`, never by
    /// tests.
    pub async fn capture_snapshot(&self, spacing: Duration) -> Result<SnapshotFile, CatalogError> {
        let mut entries = Vec::new();
        let s = seeds();
        for repo in s
            .general
            .iter()
            .chain(&s.coding)
            .chain(&s.small_fast)
            .chain(&s.reasoning)
        {
            self.hf().pace_background("api").await;
            let mut details = self.core_details(repo).await?;
            details.readme_markdown = None;
            details.stale = false;
            entries.push(details);
            tokio::time::sleep(spacing).await;
        }
        Ok(SnapshotFile {
            generated_at: String::new(),
            entries,
        })
    }

    /// Evaluates one repository from local data: its best variant against the usable memory
    /// budget. `Ok(None)` when nothing is known locally, or it is gated, has no variants or
    /// is worse than Fair.
    async fn evaluate_local(
        &self,
        repo_id: &str,
        category: Category,
        context_length: u32,
        env: &EstimateEnv,
    ) -> Result<Option<Candidate>, CatalogError> {
        let Some(details) = self.local_details(repo_id).await else {
            return Ok(None);
        };
        if details.summary.gated || details.variants.is_empty() {
            return Ok(None);
        }
        let params_billions = infer_params_billions(
            details.parameter_count,
            details.summary.size_billions,
            &details.variants,
        );
        let exact = self.cached_metadata(repo_id, &details.variants).await;
        let approximate = exact.is_none();
        let meta = exact.unwrap_or_else(|| approximate_metadata(params_billions));
        let all = variant_estimates(&meta, approximate, &details.variants, context_length, env)?;
        let Some(best) = all.into_iter().find(|v| v.recommended) else {
            return Ok(None);
        };
        let score = score(
            params_billions,
            &best.quant,
            best.estimate.rating,
            details.summary.downloads,
        );
        Ok(Some(Candidate {
            category,
            quant: best.quant,
            estimate: best.estimate,
            params_billions,
            score,
            details,
        }))
    }
}

fn infer_category(name: &str, tags: &[String], size_billions: Option<f64>) -> Category {
    let lower = name.to_lowercase();
    if lower.contains("coder") || lower.contains("code") {
        Category::Coding
    } else if lower.contains("thinking")
        || lower.contains("reason")
        || lower.contains("-r1")
        || tags.iter().any(|t| t == "reasoning")
    {
        Category::Reasoning
    } else if size_billions.is_some_and(|b| b <= SMALL_MODEL_MAX_BILLIONS) {
        Category::SmallFast
    } else {
        Category::General
    }
}

/// Keeps the best-scoring repository per base model.
fn dedupe(mut candidates: Vec<Candidate>) -> Vec<Candidate> {
    candidates.sort_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then_with(|| a.details.summary.repo_id.cmp(&b.details.summary.repo_id))
    });
    let mut seen = HashSet::new();
    candidates.retain(|c| seen.insert(c.base_key()));
    candidates
}

fn build_sections(candidates: Vec<Candidate>) -> Vec<RecommendationSection> {
    let stale = candidates.iter().any(|c| c.details.stale);
    let take = |mut list: Vec<&Candidate>| -> Vec<RecommendedModel> {
        list.truncate(SECTION_SIZE);
        list.into_iter()
            .cloned()
            .map(Candidate::into_model)
            .collect()
    };
    // `candidates` is sorted by score, best first.
    let best = take(candidates.iter().collect());

    let mut fast: Vec<&Candidate> = candidates
        .iter()
        .filter(|c| {
            c.category == Category::SmallFast || c.params_billions <= SMALL_MODEL_MAX_BILLIONS
        })
        .collect();
    fast.sort_by(|a, b| {
        let speed = |c: &Candidate| c.estimate.tokens_per_second.unwrap_or(0.0);
        speed(b)
            .total_cmp(&speed(a))
            .then(b.score.total_cmp(&a.score))
    });

    let coding: Vec<&Candidate> = candidates
        .iter()
        .filter(|c| c.category == Category::Coding)
        .collect();

    let mut capable: Vec<&Candidate> = candidates.iter().collect();
    capable.sort_by(|a, b| {
        b.params_billions
            .total_cmp(&a.params_billions)
            .then(b.score.total_cmp(&a.score))
    });

    [
        (SectionId::BestForThisMac, best),
        (SectionId::FastAndLight, take(fast)),
        (SectionId::Coding, take(coding)),
        (SectionId::MostCapable, take(capable)),
    ]
    .into_iter()
    .filter(|(_, items)| !items.is_empty())
    .map(|(id, items)| RecommendationSection { id, items, stale })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seed_list_is_valid_and_unique() {
        let s = seeds();
        assert!(!s.general.is_empty());
        assert!(!s.coding.is_empty());
        assert!(!s.small_fast.is_empty());
        assert!(!s.reasoning.is_empty());
        let all: Vec<&String> = s
            .general
            .iter()
            .chain(&s.coding)
            .chain(&s.small_fast)
            .chain(&s.reasoning)
            .collect();
        let unique: HashSet<String> = all.iter().map(|r| r.to_lowercase()).collect();
        assert_eq!(unique.len(), all.len(), "duplicate seed");
        assert!(
            all.iter().all(|r| r.matches('/').count() == 1),
            "repo ids are author/name"
        );
    }

    #[test]
    fn score_orders_by_fit_size_and_quant() {
        let q4 = Quant::new("Q4_K_M");
        let q8 = Quant::new("Q8_0");
        let good = score(8.0, &q4, Rating::Good, 100_000);
        let fair = score(8.0, &q4, Rating::Fair, 100_000);
        assert!(good > fair);
        assert!(score(14.0, &q4, Rating::Good, 100_000) > good);
        assert!(score(8.0, &q8, Rating::Good, 100_000) > good);
        assert!(score(8.0, &q4, Rating::Good, 1_000_000) > good);
        assert_eq!(score(8.0, &q4, Rating::WontFit, 100_000), 0.0);
    }

    #[test]
    fn category_inference() {
        assert_eq!(
            infer_category("Qwen3-Coder-30B", &[], Some(30.0)),
            Category::Coding
        );
        assert_eq!(
            infer_category("X-Thinking-GGUF", &[], None),
            Category::Reasoning
        );
        assert_eq!(
            infer_category("Tiny-1B", &[], Some(1.0)),
            Category::SmallFast
        );
        assert_eq!(
            infer_category("Big-70B", &[], Some(70.0)),
            Category::General
        );
    }
}
