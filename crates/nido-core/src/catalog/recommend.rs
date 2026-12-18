//! Recommendations (SPEC §4.4): a curated seed list merged with the most downloaded GGUF
//! repositories, scored against this Mac.

use std::collections::HashSet;
use std::sync::OnceLock;

use serde::Deserialize;
use tokio::task::JoinSet;

use super::approx::{approximate_metadata, infer_params_billions};
use super::models::{
    ModelDetails, RecommendationSection, RecommendedModel, SearchQuery, SearchSort, SectionId,
};
use super::{variant_estimates, CatalogError, CatalogService};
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

impl CatalogService {
    /// `get_recommendations`: sections tailored to this Mac, built from cached repository
    /// data whenever possible (so it keeps working offline once the cache is warm).
    pub async fn recommendations(
        &self,
        context_length: u32,
    ) -> Result<Vec<RecommendationSection>, CatalogError> {
        let env = self.env().await?;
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

        // Top GGUF repositories by downloads (cached like any search).
        let top = self
            .search(&SearchQuery {
                sort: SearchSort::Downloads,
                task: Some("text-generation".into()),
                limit: Some(40),
                ..SearchQuery::default()
            })
            .await
            .ok();
        if let Some(top) = top {
            pool.extend(
                top.items
                    .into_iter()
                    .filter(|m| !m.gated && !known.contains(&m.repo_id.to_lowercase()))
                    .take(MAX_TOP_DOWNLOADS)
                    .map(|m| {
                        let cat = infer_category(&m.name, &m.tags, m.size_billions);
                        (m.repo_id, cat)
                    }),
            );
        }

        let mut set = JoinSet::new();
        for (repo, cat) in pool {
            self.hf().pace_background("api").await;
            let svc = self.clone();
            set.spawn(async move { svc.evaluate(&repo, cat, context_length, &env).await });
        }
        let mut candidates = Vec::new();
        let mut first_error = None;
        while let Some(joined) = set.join_next().await {
            match joined {
                Ok(Ok(Some(c))) => candidates.push(c),
                Ok(Ok(None)) => {}
                Ok(Err(e)) => {
                    first_error.get_or_insert(e);
                }
                Err(e) => {
                    first_error.get_or_insert(CatalogError::Task(e.to_string()));
                }
            }
        }
        if candidates.is_empty() {
            return match first_error {
                Some(e) => Err(e),
                None => Ok(Vec::new()),
            };
        }
        Ok(build_sections(dedupe(candidates)))
    }

    /// Evaluates one repository: its best variant against the usable memory budget.
    /// `Ok(None)` when it is gated, has no variants or is worse than Fair.
    async fn evaluate(
        &self,
        repo_id: &str,
        category: Category,
        context_length: u32,
        env: &EstimateEnv,
    ) -> Result<Option<Candidate>, CatalogError> {
        let details = self.core_details(repo_id).await?;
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
