//! Catalog commands (SPEC §5.3): thin wrappers over `nido_core::catalog`.

use nido_core::catalog::{
    ModelDetails, ModelSummary, Page, QuickRating, RecommendationSection, SearchQuery,
    VariantEstimate,
};
use nido_core::error::AppError;
use nido_core::estimate::{Estimate, Quant};
use tauri::State;

use crate::state::AppState;

/// Context length for estimates: the explicit one, else the "estimate context" setting.
async fn context_length(state: &AppState, requested: Option<u32>) -> Result<u32, AppError> {
    match requested {
        Some(c) if c > 0 => Ok(c),
        _ => Ok(state.settings.get().await?.engine.estimate_context_length),
    }
}

/// Searches Hugging Face repositories by model format.
#[tauri::command]
pub async fn search_models(
    state: State<'_, AppState>,
    query: SearchQuery,
) -> Result<Page<ModelSummary>, AppError> {
    Ok(state.catalog.search(&query).await?)
}

/// Returns repository details (variants, README, license).
#[tauri::command]
pub async fn get_model_details(
    state: State<'_, AppState>,
    repo_id: String,
) -> Result<ModelDetails, AppError> {
    Ok(state.catalog.details(&repo_id).await?)
}

/// Exact estimate of one variant.
#[tauri::command]
pub async fn estimate_variant(
    state: State<'_, AppState>,
    repo_id: String,
    quant: Quant,
    context_length: Option<u32>,
) -> Result<Estimate, AppError> {
    let ctx = self::context_length(&state, context_length).await?;
    Ok(state
        .catalog
        .estimate_variant(&repo_id, &quant, ctx)
        .await?)
}

/// Exact estimates of every variant of a repository (addition to SPEC §5.3: one call
/// instead of one per row of the variant table, sharing a single GGUF header read).
#[tauri::command]
pub async fn estimate_variants(
    state: State<'_, AppState>,
    repo_id: String,
    context_length: Option<u32>,
) -> Result<Vec<VariantEstimate>, AppError> {
    let ctx = self::context_length(&state, context_length).await?;
    Ok(state.catalog.estimate_variants(&repo_id, ctx).await?)
}

/// Approximate rating of the best variant, for cards.
#[tauri::command]
pub async fn quick_rating(
    state: State<'_, AppState>,
    repo_id: String,
) -> Result<QuickRating, AppError> {
    let ctx = self::context_length(&state, None).await?;
    Ok(state.catalog.quick_rating(&repo_id, ctx).await?)
}

/// Recommendation sections for this Mac.
#[tauri::command]
pub async fn get_recommendations(
    state: State<'_, AppState>,
) -> Result<Vec<RecommendationSection>, AppError> {
    let ctx = self::context_length(&state, None).await?;
    Ok(state.catalog.recommendations(ctx).await?)
}
