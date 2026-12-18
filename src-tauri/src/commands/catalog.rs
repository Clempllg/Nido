//! Catalog commands (SPEC §5.3): thin wrappers over `nido_core::catalog`.

use nido_core::catalog::{
    ModelDetails, ModelSummary, Page, QuickRating, RecommendationSection, SearchQuery,
    VariantEstimate,
};
use nido_core::error::{AppError, ErrorCode};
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

/// Searches GGUF repositories on Hugging Face.
#[tauri::command]
pub async fn search_models(
    state: State<'_, AppState>,
    query: SearchQuery,
) -> Result<Page<ModelSummary>, AppError> {
    run_latest(&state.catalog_search, state.catalog.search(&query)).await
}

/// Replacing the sender cancels and drops the previous search future.
async fn run_latest<T, E>(
    current: &std::sync::Mutex<Option<tokio::sync::oneshot::Sender<()>>>,
    search: impl std::future::Future<Output = Result<T, E>>,
) -> Result<T, AppError>
where
    AppError: From<E>,
{
    let (cancel, cancelled) = tokio::sync::oneshot::channel();
    {
        let mut current = current.lock().expect("catalog search mutex poisoned");
        if let Some(previous) = current.replace(cancel) {
            let _ = previous.send(());
        }
    }
    tokio::select! {
        result = search => result.map_err(AppError::from),
        _ = cancelled => Err(AppError::new(ErrorCode::Cancelled, "Search superseded")),
    }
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
    summary: ModelSummary,
) -> Result<QuickRating, AppError> {
    let ctx = self::context_length(&state, None).await?;
    Ok(state.catalog.quick_rating_card(&summary, ctx).await?)
}

/// Recommendation sections for this Mac.
#[tauri::command]
pub async fn get_recommendations(
    state: State<'_, AppState>,
) -> Result<Vec<RecommendationSection>, AppError> {
    let ctx = self::context_length(&state, None).await?;
    Ok(state.catalog.recommendations(ctx).await?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    };

    #[tokio::test]
    async fn replacing_search_drops_the_in_flight_future() {
        struct Dropped(Arc<AtomicBool>);
        impl Drop for Dropped {
            fn drop(&mut self) {
                self.0.store(true, Ordering::SeqCst);
            }
        }
        let current = Mutex::new(None);
        let dropped = Arc::new(AtomicBool::new(false));
        let guard = Dropped(Arc::clone(&dropped));
        let first = run_latest(&current, async move {
            let _guard = guard;
            std::future::pending::<Result<(), AppError>>().await
        });
        let second = async {
            tokio::task::yield_now().await;
            run_latest(&current, async { Ok::<_, AppError>(()) })
                .await
                .unwrap();
        };
        let (result, ()) = tokio::join!(first, second);
        assert_eq!(result.unwrap_err().code, ErrorCode::Cancelled);
        assert!(dropped.load(Ordering::SeqCst));
    }
}

/// Seconds until the catalog API bucket becomes available.
#[tauri::command]
pub fn hf_retry_after_seconds(state: State<'_, AppState>) -> u64 {
    state
        .catalog
        .hf()
        .rate_limits()
        .bucket("api")
        .and_then(|b| b.blocked_until)
        .and_then(|d| d.checked_duration_since(std::time::Instant::now()))
        .map_or(0, |d| {
            d.as_secs().saturating_add(u64::from(d.subsec_nanos() > 0))
        })
}
