//! JSON cache on top of the `catalog_cache` table (SPEC §4.4): search 6 h, repository
//! details 24 h, GGUF metadata forever.

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::de::DeserializeOwned;
use serde::Serialize;

use super::CatalogError;
use crate::storage::catalog_cache_repo;
use crate::storage::Database;

/// Time-to-live of search results.
pub const SEARCH_TTL_MS: i64 = 6 * 60 * 60 * 1000;
/// Time-to-live of repository details, file listings and READMEs.
pub const DETAILS_TTL_MS: i64 = 24 * 60 * 60 * 1000;
/// Time-to-live of recommendations.
pub const RECOMMENDATIONS_TTL_MS: i64 = 6 * 60 * 60 * 1000;
/// GGUF metadata never changes for a given file hash.
pub const FOREVER_MS: i64 = i64::MAX;

/// A cached value with its age.
#[derive(Debug, Clone)]
pub struct Entry<T> {
    /// Decoded value.
    pub value: T,
    /// Fetch time in unix milliseconds.
    pub fetched_at: i64,
}

impl<T> Entry<T> {
    /// Whether the entry is still within `ttl_ms` at `now_ms`.
    pub fn is_fresh(&self, ttl_ms: i64, now_ms: i64) -> bool {
        ttl_ms == FOREVER_MS || now_ms.saturating_sub(self.fetched_at) < ttl_ms
    }
}

/// Clock returning unix milliseconds; replaceable in tests.
pub type Clock = Arc<dyn Fn() -> i64 + Send + Sync>;

/// Async facade over the cache repository (SQLite calls run on a blocking thread).
#[derive(Clone)]
pub struct CatalogCache {
    db: Arc<Database>,
    clock: Clock,
}

impl CatalogCache {
    /// Creates a cache backed by the system clock.
    pub fn new(db: Arc<Database>) -> Self {
        Self::with_clock(db, Arc::new(system_now_ms))
    }

    /// Creates a cache with a custom clock (tests).
    pub fn with_clock(db: Arc<Database>, clock: Clock) -> Self {
        Self { db, clock }
    }

    /// Current time in unix milliseconds.
    pub fn now_ms(&self) -> i64 {
        (self.clock)()
    }

    /// Reads and decodes an entry of any age. Undecodable entries are treated as missing.
    pub async fn get<T: DeserializeOwned + Send + 'static>(
        &self,
        key: &str,
    ) -> Result<Option<Entry<T>>, CatalogError> {
        let db = Arc::clone(&self.db);
        let key = key.to_string();
        let row = blocking(move || catalog_cache_repo::get(&db, &key)).await?;
        Ok(row.and_then(|r| {
            serde_json::from_str(&r.value).ok().map(|value| Entry {
                value,
                fetched_at: r.fetched_at,
            })
        }))
    }

    /// Stores a value with the current time.
    pub async fn put<T: Serialize>(&self, key: &str, value: &T) -> Result<(), CatalogError> {
        let json = serde_json::to_string(value)?;
        let db = Arc::clone(&self.db);
        let key = key.to_string();
        let now = self.now_ms();
        blocking(move || catalog_cache_repo::put(&db, &key, &json, now)).await
    }
}

fn system_now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

async fn blocking<T, F>(f: F) -> Result<T, CatalogError>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, crate::storage::StorageError> + Send + 'static,
{
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| CatalogError::Task(e.to_string()))?
        .map_err(CatalogError::Storage)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicI64, Ordering};

    use super::*;

    #[tokio::test]
    async fn roundtrip_and_ttl() {
        let db = Arc::new(Database::open_in_memory().unwrap());
        let now = Arc::new(AtomicI64::new(1_000));
        let clock = Arc::clone(&now);
        let cache = CatalogCache::with_clock(db, Arc::new(move || clock.load(Ordering::SeqCst)));
        assert!(cache.get::<Vec<u32>>("k").await.unwrap().is_none());
        cache.put("k", &vec![1u32, 2]).await.unwrap();
        now.store(1_000 + SEARCH_TTL_MS - 1, Ordering::SeqCst);
        let e = cache.get::<Vec<u32>>("k").await.unwrap().unwrap();
        assert_eq!(e.value, vec![1, 2]);
        assert!(e.is_fresh(SEARCH_TTL_MS, cache.now_ms()));
        now.store(1_000 + SEARCH_TTL_MS, Ordering::SeqCst);
        assert!(!e.is_fresh(SEARCH_TTL_MS, cache.now_ms()));
        assert!(e.is_fresh(FOREVER_MS, cache.now_ms()));
    }

    #[tokio::test]
    async fn undecodable_entries_are_missing() {
        let db = Arc::new(Database::open_in_memory().unwrap());
        let cache = CatalogCache::new(Arc::clone(&db));
        cache.put("k", &"text").await.unwrap();
        assert!(cache.get::<Vec<u32>>("k").await.unwrap().is_none());
    }
}
