//! Catalog service tests against wiremock, replaying responses recorded from the real
//! Hugging Face (`tests/fixtures/`).

use std::path::PathBuf;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use nido_core::catalog::{
    CatalogCache, CatalogService, HfClient, HfError, RetryPolicy, SearchQuery, SectionId,
    SEARCH_TTL_MS,
};
use nido_core::error::{AppError, ErrorCode};
use nido_core::estimate::{Quant, Rating};
use nido_core::hardware::{HardwareDetector, HardwareError, HardwareProfile, HardwareService};
use nido_core::storage::Database;
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

const GIB: u64 = 1024 * 1024 * 1024;
const REPO: &str = "Qwen/Qwen2.5-0.5B-Instruct-GGUF";

fn fixture(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

struct FakeMac;

impl HardwareDetector for FakeMac {
    fn detect(&self) -> Result<HardwareProfile, HardwareError> {
        Ok(HardwareProfile {
            machine_name: "Test Mac".into(),
            model_identifier: "Mac0,0".into(),
            chip_name: "Apple Test".into(),
            chip: None,
            cpu_performance_cores: 6,
            cpu_efficiency_cores: 6,
            gpu_cores: Some(18),
            total_memory_bytes: 18 * GIB,
            gpu_working_set_bytes: 12 * GIB,
            memory_bandwidth_gbps: Some(150.0),
            macos_version: "15.0".into(),
        })
    }
}

fn hardware() -> Arc<HardwareService> {
    Arc::new(HardwareService::new(Arc::new(FakeMac)))
}

fn fast_retry() -> RetryPolicy {
    RetryPolicy {
        max_retries: 2,
        base_delay: Duration::from_millis(1),
    }
}

fn service_for(base: &str, db: &Arc<Database>) -> CatalogService {
    let hf = HfClient::with_base_url(base, None)
        .unwrap()
        .with_retry_policy(fast_retry());
    CatalogService::new(Arc::clone(db), hardware(), hf)
}

/// Serves the first bytes of the recorded GGUF header for `Range` requests.
struct ServeBytes(Vec<u8>);

impl Respond for ServeBytes {
    fn respond(&self, req: &Request) -> ResponseTemplate {
        let (start, end) = req
            .headers
            .get("range")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("bytes="))
            .and_then(|v| v.split_once('-'))
            .and_then(|(a, b)| Some((a.parse::<usize>().ok()?, b.parse::<usize>().ok()?)))
            .unwrap_or((0, 0));
        let end = end.min(self.0.len() - 1);
        ResponseTemplate::new(206)
            .insert_header(
                "Content-Range",
                format!("bytes {start}-{end}/{}", self.0.len()),
            )
            .set_body_bytes(self.0[start..=end].to_vec())
    }
}

async fn mount_repo(server: &MockServer) {
    let api = format!("/api/models/{REPO}");
    Mock::given(method("GET"))
        .and(path(api.clone()))
        .respond_with(
            ResponseTemplate::new(200).set_body_bytes(fixture("hf_model_qwen2.5-0.5b.json")),
        )
        .mount(server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("{api}/tree/main")))
        .respond_with(
            ResponseTemplate::new(200).set_body_bytes(fixture("hf_tree_qwen2.5-0.5b.json")),
        )
        .mount(server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("/{REPO}/raw/main/README.md")))
        .respond_with(
            ResponseTemplate::new(200).set_body_string("---\nlicense: apache-2.0\n---\n# Readme\n"),
        )
        .mount(server)
        .await;
    Mock::given(method("GET"))
        .and(path_regex_resolve())
        .respond_with(ServeBytes(fixture("qwen2.5-0.5b-q4_k_m.head.gguf")))
        .mount(server)
        .await;
}

fn path_regex_resolve() -> wiremock::matchers::PathRegexMatcher {
    wiremock::matchers::path_regex(r"^/Qwen/Qwen2\.5-0\.5B-Instruct-GGUF/resolve/main/.+\.gguf$")
}

async fn mount_search(server: &MockServer) {
    Mock::given(method("GET"))
        .and(path("/api/models"))
        .and(query_param("filter", "gguf"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_bytes(fixture("hf_search_qwen.json"))
                .insert_header(
                    "link",
                    "<https://huggingface.co/api/models?limit=5&cursor=eyJhIjoxfQ%3D%3D>; rel=\"next\"",
                ),
        )
        .mount(server)
        .await;
}

fn qwen_query() -> SearchQuery {
    SearchQuery {
        query: "qwen".into(),
        limit: Some(5),
        ..SearchQuery::default()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn search_parses_the_recorded_response_and_cursor() {
    let server = MockServer::start().await;
    mount_search(&server).await;
    let db = Arc::new(Database::open_in_memory().unwrap());
    let svc = service_for(&server.uri(), &db);
    let page = svc.search(&qwen_query()).await.unwrap();
    assert_eq!(page.items.len(), 5);
    assert!(!page.stale);
    assert_eq!(page.next_cursor.as_deref(), Some("eyJhIjoxfQ=="));
    let first = &page.items[0];
    assert_eq!(first.repo_id, "unsloth/Qwen4-35B-A3B-GGUF");
    assert_eq!(first.author, "unsloth");
    assert_eq!(first.size_label.as_deref(), Some("35B"));
    assert!(first.downloads > 1_000_000);
    assert!(!first.gated);

    // The request carries the expanded fields and our user agent.
    let reqs = server.received_requests().await.unwrap();
    let url = reqs[0].url.to_string();
    assert!(
        url.contains("search=qwen") && url.contains("sort=downloads"),
        "{url}"
    );
    assert!(url.contains("expand%5B%5D=gated"), "{url}");
    let ua = reqs[0].headers.get("user-agent").unwrap().to_str().unwrap();
    assert!(ua.starts_with("Nido/"), "{ua}");
}

#[tokio::test(flavor = "multi_thread")]
async fn search_is_served_from_cache_within_ttl_then_refetched() {
    let server = MockServer::start().await;
    mount_search(&server).await;
    let db = Arc::new(Database::open_in_memory().unwrap());
    let now = Arc::new(AtomicI64::new(1_000_000));
    let clock = Arc::clone(&now);
    let cache = CatalogCache::with_clock(
        Arc::clone(&db),
        Arc::new(move || clock.load(Ordering::SeqCst)),
    );
    let hf = HfClient::with_base_url(&server.uri(), None).unwrap();
    let svc = CatalogService::with_cache(cache, hardware(), hf);

    svc.search(&qwen_query()).await.unwrap();
    now.fetch_add(SEARCH_TTL_MS - 1, Ordering::SeqCst);
    svc.search(&qwen_query()).await.unwrap();
    assert_eq!(
        server.received_requests().await.unwrap().len(),
        1,
        "fresh cache hit"
    );
    now.fetch_add(2, Ordering::SeqCst);
    svc.search(&qwen_query()).await.unwrap();
    assert_eq!(
        server.received_requests().await.unwrap().len(),
        2,
        "expired entry refetched"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn offline_serves_expired_cache_flagged_stale() {
    let server = MockServer::start().await;
    mount_search(&server).await;
    mount_repo(&server).await;
    let db = Arc::new(Database::open_in_memory().unwrap());
    let now = Arc::new(AtomicI64::new(0));
    let clock = Arc::clone(&now);
    let make = |base: &str, clock: &Arc<AtomicI64>| {
        let clock = Arc::clone(clock);
        let cache = CatalogCache::with_clock(
            Arc::clone(&db),
            Arc::new(move || clock.load(Ordering::SeqCst)),
        );
        let hf = HfClient::with_base_url(base, None).unwrap();
        CatalogService::with_cache(cache, hardware(), hf)
    };
    let online = make(&server.uri(), &clock);
    let warm_page = online.search(&qwen_query()).await.unwrap();
    let warm_details = online.details(REPO).await.unwrap();
    let warm_est = online.estimate_variants(REPO, 8192).await.unwrap();
    drop(server);

    // Everything is now expired and the network is gone (connection refused).
    now.store(10 * 24 * 60 * 60 * 1000, Ordering::SeqCst);
    let offline = make("http://127.0.0.1:1", &clock);
    let page = offline.search(&qwen_query()).await.unwrap();
    assert!(page.stale);
    assert_eq!(page.items, warm_page.items);
    let details = offline.details(REPO).await.unwrap();
    assert!(details.stale);
    assert_eq!(details.variants, warm_details.variants);
    assert_eq!(details.readme_markdown.as_deref(), Some("# Readme\n"));
    // GGUF metadata is cached forever, so exact estimates keep working offline.
    let est = offline.estimate_variants(REPO, 8192).await.unwrap();
    assert_eq!(est, warm_est);
    assert!(est.iter().all(|e| !e.estimate.is_approximate));

    // A query that was never cached cannot be served offline.
    let err = offline
        .search(&SearchQuery {
            query: "never-seen".into(),
            ..SearchQuery::default()
        })
        .await
        .unwrap_err();
    assert_eq!(AppError::from(err).code, ErrorCode::NetworkUnavailable);
}

#[tokio::test(flavor = "multi_thread")]
async fn details_strip_front_matter_and_expose_variants() {
    let server = MockServer::start().await;
    mount_repo(&server).await;
    let db = Arc::new(Database::open_in_memory().unwrap());
    let svc = service_for(&server.uri(), &db);
    let d = svc.details(REPO).await.unwrap();
    assert_eq!(d.summary.repo_id, REPO);
    assert_eq!(d.license.as_deref(), Some("apache-2.0"));
    assert_eq!(d.base_model.as_deref(), Some("Qwen/Qwen2.5-0.5B-Instruct"));
    assert_eq!(d.architecture.as_deref(), Some("qwen2"));
    assert_eq!(d.readme_markdown.as_deref(), Some("# Readme\n"));
    assert_eq!(d.summary.size_label.as_deref(), Some("0.5B"));
    // Best quality first.
    assert_eq!(d.variants[0].quant, Quant::new("F16"));
    assert!(d
        .variants
        .iter()
        .any(|v| v.quant == Quant::new("Q4_K_M") && v.total_size == 491_400_032));
}

#[tokio::test(flavor = "multi_thread")]
async fn exact_estimates_use_the_gguf_header() {
    let server = MockServer::start().await;
    mount_repo(&server).await;
    let db = Arc::new(Database::open_in_memory().unwrap());
    let svc = service_for(&server.uri(), &db);
    let all = svc.estimate_variants(REPO, 8192).await.unwrap();
    let q4 = all
        .iter()
        .find(|v| v.quant == Quant::new("Q4_K_M"))
        .unwrap();
    assert!(!q4.estimate.is_approximate);
    // 24 layers x 2 kv heads x 8192 ctx x (64 + 64) x 2 bytes
    assert_eq!(q4.estimate.kv_cache_bytes, 24 * 2 * 8192 * 128 * 2);
    assert_eq!(q4.estimate.budget_bytes, 12 * GIB);
    assert_eq!(q4.estimate.rating, Rating::Good);
    assert!(q4.estimate.tokens_per_second.unwrap() > 100.0);
    // On 12 GiB everything fits; the best variant is the highest quality one.
    let best: Vec<_> = all.iter().filter(|v| v.recommended).collect();
    assert_eq!(best.len(), 1);
    assert_eq!(best[0].quant, Quant::new("F16"));

    // A larger context costs more memory.
    let big = svc
        .estimate_variant(REPO, &Quant::new("Q4_K_M"), 32768)
        .await
        .unwrap();
    assert_eq!(big.kv_cache_bytes, 4 * q4.estimate.kv_cache_bytes);
    // One header read for the whole table, whatever the number of variants or calls.
    let gguf_reads = server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .filter(|r| r.url.path().contains("/resolve/"))
        .count();
    assert_eq!(gguf_reads, 1);

    let missing = svc.estimate_variant(REPO, &Quant::new("IQ1_S"), 8192).await;
    assert_eq!(
        AppError::from(missing.unwrap_err()).code,
        ErrorCode::NotFound
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn concurrent_estimates_share_one_header_read() {
    let server = MockServer::start().await;
    mount_repo(&server).await;
    let db = Arc::new(Database::open_in_memory().unwrap());
    let svc = service_for(&server.uri(), &db);
    let mut tasks = Vec::new();
    for _ in 0..6 {
        let svc = svc.clone();
        tasks.push(tokio::spawn(async move {
            svc.estimate_variants(REPO, 8192).await
        }));
    }
    for t in tasks {
        t.await.unwrap().unwrap();
    }
    let reads = server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .filter(|r| r.url.path().contains("/resolve/"))
        .count();
    assert_eq!(reads, 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn unreadable_header_falls_back_to_approximate_estimates() {
    let server = MockServer::start().await;
    mount_repo(&server).await;
    // Replace the ranged read with a 401 (gated repositories answer so without a token).
    server.reset().await;
    let api = format!("/api/models/{REPO}");
    Mock::given(method("GET"))
        .and(path(api.clone()))
        .respond_with(
            ResponseTemplate::new(200).set_body_bytes(fixture("hf_model_qwen2.5-0.5b.json")),
        )
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("{api}/tree/main")))
        .respond_with(
            ResponseTemplate::new(200).set_body_bytes(fixture("hf_tree_qwen2.5-0.5b.json")),
        )
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path_regex_resolve())
        .respond_with(ResponseTemplate::new(401))
        .mount(&server)
        .await;
    let db = Arc::new(Database::open_in_memory().unwrap());
    let svc = service_for(&server.uri(), &db);
    let all = svc.estimate_variants(REPO, 8192).await.unwrap();
    assert!(!all.is_empty());
    assert!(all.iter().all(|v| v.estimate.is_approximate));
}

#[tokio::test(flavor = "multi_thread")]
async fn quick_rating_is_approximate_until_metadata_is_cached() {
    let server = MockServer::start().await;
    mount_repo(&server).await;
    let db = Arc::new(Database::open_in_memory().unwrap());
    let svc = service_for(&server.uri(), &db);

    let quick = svc.quick_rating(REPO, 8192).await.unwrap();
    let est = quick.estimate.unwrap();
    assert!(est.is_approximate);
    assert!(!quick.no_variants);
    assert_eq!(quick.quant, Some(Quant::new("F16")));
    assert!(
        server
            .received_requests()
            .await
            .unwrap()
            .iter()
            .all(|r| !r.url.path().contains("/resolve/")),
        "a quick rating never reads GGUF headers"
    );

    svc.estimate_variants(REPO, 8192).await.unwrap();
    let exact = svc
        .quick_rating(REPO, 8192)
        .await
        .unwrap()
        .estimate
        .unwrap();
    assert!(!exact.is_approximate);
}

#[tokio::test(flavor = "multi_thread")]
async fn rate_limit_is_retried_with_backoff_then_reported() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/models"))
        .respond_with(ResponseTemplate::new(429))
        .up_to_n_times(2)
        .mount(&server)
        .await;
    mount_search(&server).await;
    let db = Arc::new(Database::open_in_memory().unwrap());
    let svc = service_for(&server.uri(), &db);
    let page = svc.search(&qwen_query()).await.unwrap();
    assert_eq!(page.items.len(), 5);
    assert_eq!(server.received_requests().await.unwrap().len(), 3);

    let always = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(429))
        .mount(&always)
        .await;
    let db2 = Arc::new(Database::open_in_memory().unwrap());
    let err = service_for(&always.uri(), &db2)
        .search(&qwen_query())
        .await
        .unwrap_err();
    assert!(matches!(
        err,
        nido_core::catalog::CatalogError::Hf(HfError::RateLimited)
    ));
    assert_eq!(AppError::from(err).code, ErrorCode::HfRateLimited);
    assert_eq!(
        always.received_requests().await.unwrap().len(),
        3,
        "1 try + 2 retries"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn at_most_four_requests_run_concurrently() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_string("[]")
                .set_delay(Duration::from_millis(150)),
        )
        .mount(&server)
        .await;
    let db = Arc::new(Database::open_in_memory().unwrap());
    let svc = service_for(&server.uri(), &db);
    let started = std::time::Instant::now();
    let mut tasks = Vec::new();
    for i in 0..8 {
        let svc = svc.clone();
        tasks.push(tokio::spawn(async move {
            svc.search(&SearchQuery {
                query: format!("q{i}"),
                ..SearchQuery::default()
            })
            .await
        }));
    }
    for t in tasks {
        t.await.unwrap().unwrap();
    }
    // 8 requests with 4 permits need two waves of 150 ms; unlimited concurrency would
    // finish in one.
    assert!(
        started.elapsed() >= Duration::from_millis(290),
        "{:?}",
        started.elapsed()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn recommendations_come_from_seeds_and_work_offline_once_cached() {
    let server = MockServer::start().await;
    mount_repo(&server).await;
    // Top downloads: only a gated model (skipped) and the seed itself.
    Mock::given(method("GET"))
        .and(path("/api/models"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(fixture("hf_search_qwen.json")))
        .mount(&server)
        .await;
    let db = Arc::new(Database::open_in_memory().unwrap());
    let svc = service_for(&server.uri(), &db);
    let sections = svc.recommendations(8192).await.unwrap();
    // Only one seed repository exists on the mock server: 0.5B is both best and fast & light.
    let ids: Vec<_> = sections.iter().map(|s| s.id).collect();
    assert!(ids.contains(&SectionId::BestForThisMac));
    assert!(ids.contains(&SectionId::FastAndLight));
    assert!(!ids.contains(&SectionId::Coding));
    let best = &sections[0].items[0];
    assert_eq!(best.summary.repo_id, REPO);
    assert_eq!(best.estimate.rating, Rating::Good);
    assert!(best.estimate.is_approximate);
    assert!(!sections[0].stale);

    drop(server);
    let offline = service_for("http://127.0.0.1:1", &db);
    // Fresh cache entries (< 24 h) are served without touching the network at all.
    let again = offline.recommendations(8192).await.unwrap();
    assert_eq!(again[0].items[0].summary.repo_id, REPO);
}

#[tokio::test(flavor = "multi_thread")]
async fn recommendations_fail_cleanly_when_offline_and_empty() {
    let db = Arc::new(Database::open_in_memory().unwrap());
    let svc = service_for("http://127.0.0.1:1", &db);
    let err = svc.recommendations(8192).await.unwrap_err();
    assert_eq!(AppError::from(err).code, ErrorCode::NetworkUnavailable);
}

#[tokio::test(flavor = "multi_thread")]
async fn gated_repositories_are_flagged() {
    let server = MockServer::start().await;
    let gated = "google/gemma-3-4b-it-qat-q4_0-gguf";
    Mock::given(method("GET"))
        .and(path(format!("/api/models/{gated}")))
        .respond_with(
            ResponseTemplate::new(200).set_body_bytes(fixture("hf_model_gated_gemma3.json")),
        )
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("/api/models/{gated}/tree/main")))
        .respond_with(
            ResponseTemplate::new(200).set_body_bytes(fixture("hf_tree_qwen2.5-0.5b.json")),
        )
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("/{gated}/raw/main/README.md")))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;
    let db = Arc::new(Database::open_in_memory().unwrap());
    let svc = service_for(&server.uri(), &db);
    let d = svc.details(gated).await.unwrap();
    assert!(d.summary.gated);
    assert_eq!(d.license.as_deref(), Some("gemma"));
    assert!(d.readme_markdown.is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn unknown_repository_maps_to_an_app_error() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;
    let db = Arc::new(Database::open_in_memory().unwrap());
    let svc = service_for(&server.uri(), &db);
    let err = svc.details("nope/nope").await.unwrap_err();
    assert_eq!(AppError::from(err).code, ErrorCode::NotFound);
}

#[tokio::test(flavor = "multi_thread")]
async fn detail_and_quick_rating_share_tree_fetch() {
    let server = MockServer::start().await;
    mount_repo(&server).await;
    let db = Arc::new(Database::open_in_memory().unwrap());
    let svc = service_for(&server.uri(), &db);
    let (detail, quick) = tokio::join!(svc.details(REPO), svc.quick_rating(REPO, 8192));
    detail.unwrap();
    quick.unwrap();
    let requests = server.received_requests().await.unwrap();
    assert_eq!(
        requests
            .iter()
            .filter(|r| r.url.path().ends_with("/tree/main"))
            .count(),
        1
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn search_card_ratings_do_not_fetch_trees() {
    let server = MockServer::start().await;
    mount_search(&server).await;
    let db = Arc::new(Database::open_in_memory().unwrap());
    let svc = service_for(&server.uri(), &db);
    let page = svc.search(&qwen_query()).await.unwrap();
    for summary in &page.items {
        let rating = svc.quick_rating_card(summary, 8192).await.unwrap();
        if summary.size_billions.is_some() {
            assert!(rating.estimate.unwrap().is_approximate);
            assert!(rating.quant.is_none());
        }
    }
    assert!(server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .all(|r| !r.url.path().contains("/tree/")));
}

#[tokio::test(flavor = "multi_thread")]
async fn concurrent_tree_misses_share_a_single_fetch() {
    let server = MockServer::start().await;
    mount_repo(&server).await;
    let db = Arc::new(Database::open_in_memory().unwrap());
    let svc = service_for(&server.uri(), &db);
    let mut tasks = Vec::new();
    for i in 0..8 {
        let svc = svc.clone();
        tasks.push(tokio::spawn(async move {
            if i % 2 == 0 {
                svc.details(REPO).await.map(|_| ())
            } else {
                svc.quick_rating(REPO, 8192).await.map(|_| ())
            }
        }));
    }
    for t in tasks {
        t.await.unwrap().unwrap();
    }
    let trees = server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .filter(|r| r.url.path().ends_with("/tree/main"))
        .count();
    assert_eq!(trees, 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn card_without_known_size_or_cache_has_no_estimate() {
    let server = MockServer::start().await;
    mount_search(&server).await;
    let db = Arc::new(Database::open_in_memory().unwrap());
    let svc = service_for(&server.uri(), &db);
    let page = svc.search(&qwen_query()).await.unwrap();
    let mut summary = page.items[0].clone();
    summary.size_billions = None;
    let rating = svc.quick_rating_card(&summary, 8192).await.unwrap();
    assert!(rating.estimate.is_none());
    assert!(rating.quant.is_none());
    assert!(!rating.no_variants);
}

#[tokio::test(flavor = "multi_thread")]
async fn card_rating_uses_cached_exact_tree_with_quant_label() {
    let server = MockServer::start().await;
    mount_search(&server).await;
    mount_repo(&server).await;
    let db = Arc::new(Database::open_in_memory().unwrap());
    let svc = service_for(&server.uri(), &db);
    let page = svc.search(&qwen_query()).await.unwrap();
    svc.details(REPO).await.unwrap();
    let summary = page
        .items
        .iter()
        .find(|m| m.repo_id == REPO)
        .unwrap_or(&page.items[0])
        .clone();
    let mut summary = summary;
    summary.repo_id = REPO.to_string();
    let rating = svc.quick_rating_card(&summary, 8192).await.unwrap();
    assert!(rating.quant.is_some(), "verified variant keeps its label");
}
