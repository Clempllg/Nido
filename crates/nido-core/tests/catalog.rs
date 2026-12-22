//! Catalog service tests against wiremock, replaying responses recorded from the real
//! Hugging Face (`tests/fixtures/`).

use std::path::PathBuf;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use nido_core::catalog::{
    jittered_ttl_ms, CatalogCache, CatalogService, HfClient, HfError, ModelFormat, RefreshPolicy,
    RetryPolicy, SearchQuery, SectionId, Snapshot, DETAILS_TTL_MS, JITTER_FLOOR_PERCENT,
    SEARCH_TTL_MS,
};
use nido_core::error::{AppError, ErrorCode};
use nido_core::estimate::{Quant, Rating};
use nido_core::hardware::{HardwareDetector, HardwareError, HardwareProfile, HardwareService};
use nido_core::storage::Database;
use wiremock::matchers::{method, path, path_regex, query_param};
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

const GIB: u64 = 1024 * 1024 * 1024;
const REPO: &str = "Qwen/Qwen2.5-0.5B-Instruct-GGUF";
/// `sha` of the recorded model-info fixture: trees and READMEs are read at this commit.
const SHA: &str = "9217f5db79a29953eb74d5343926648285ec7e67";
const GATED_SHA: &str = "15f73f5eee9c28f53afefef5723e29680c2fc78a";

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
            cpu_performance_cores: 6,
            cpu_efficiency_cores: 6,
            gpu_devices: Vec::new(),
            gpu_cores: Some(18),
            memory_topology: nido_core::hardware::MemoryTopology::Unified {
                total_bytes: 18 * GIB,
                usable_bytes: 12 * GIB,
            },
            memory_bandwidth_gbps: Some(150.0),
            system_memory_bandwidth_gbps: None,
            os_name: "macOS".into(),
            os_version: "15.0".into(),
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
        .and(path(format!("{api}/tree/{SHA}")))
        .respond_with(
            ResponseTemplate::new(200).set_body_bytes(fixture("hf_tree_qwen2.5-0.5b.json")),
        )
        .mount(server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("/{REPO}/raw/{SHA}/README.md")))
        .respond_with(
            ResponseTemplate::new(200).set_body_string("---\nlicense: apache-2.0\n---\n# Readme\n"),
        )
        .mount(server)
        .await;
    // Like the real service: `/resolve` redirects to a signed URL on another origin.
    Mock::given(method("GET"))
        .and(path_regex_resolve())
        .respond_with(
            ResponseTemplate::new(302)
                .insert_header("location", cdn_url(server))
                .insert_header("x-repo-commit", SHA),
        )
        .mount(server)
        .await;
    Mock::given(method("GET"))
        .and(path_regex(r"^/cdn/.+\.gguf$"))
        .respond_with(ServeBytes(fixture("qwen2.5-0.5b-q4_k_m.head.gguf")))
        .mount(server)
        .await;
}

/// A signed link on `localhost`, a different origin than the mock's `127.0.0.1`.
fn cdn_url(server: &MockServer) -> String {
    format!(
        "http://localhost:{}/cdn/model.gguf?X-Amz-Signature=sig-secret",
        server.address().port()
    )
}

fn count_path(requests: &[Request], needle: &str) -> usize {
    requests
        .iter()
        .filter(|r| r.url.path().contains(needle))
        .count()
}

fn path_regex_resolve() -> wiremock::matchers::PathRegexMatcher {
    wiremock::matchers::path_regex(
        r"^/Qwen/Qwen2\.5-0\.5B-Instruct-GGUF/resolve/9217f5db79a29953eb74d5343926648285ec7e67/.+\.gguf$",
    )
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
async fn search_separates_gguf_and_mlx_cache_entries() {
    let server = MockServer::start().await;
    mount_search(&server).await;
    Mock::given(method("GET"))
        .and(path("/api/models"))
        .and(query_param("filter", "mlx"))
        .and(query_param("pipeline_tag", "text-generation"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(fixture("hf_search_mlx.json")))
        .expect(1)
        .mount(&server)
        .await;

    let db = Arc::new(Database::open_in_memory().unwrap());
    let svc = service_for(&server.uri(), &db);
    let mut query = SearchQuery {
        task: Some("text-generation".into()),
        ..SearchQuery::default()
    };
    let gguf = svc.search(&query).await.unwrap();
    query.format = ModelFormat::Mlx;
    let mlx = svc.search(&query).await.unwrap();

    let first = &mlx.items[0];
    assert_eq!(first.repo_id, "prism-ml/Ternary-Bonsai-27B-mlx-2bit");
    assert_eq!(first.size_label.as_deref(), Some("27B"));
    assert!(first.tags.iter().any(|tag| tag == "mlx"));
    assert_ne!(gguf.items[0].repo_id, first.repo_id);
    assert_eq!(svc.search(&query).await.unwrap(), mlx);
    assert_eq!(server.received_requests().await.unwrap().len(), 2);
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
        .and(path(format!("{api}/tree/{SHA}")))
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

/// A service whose recommendation data is the bundled snapshot, with instant refresh pacing.
fn service_with_policy(base: &str, db: &Arc<Database>, policy: RefreshPolicy) -> CatalogService {
    service_for(base, db).with_recommendation_options(Snapshot::bundled().clone(), policy)
}

fn instant_refresh(max_repos_per_pass: usize) -> RefreshPolicy {
    RefreshPolicy {
        enabled: true,
        initial_delay: Duration::ZERO,
        spacing: Duration::ZERO,
        max_repos_per_pass,
    }
}

fn requests_to(requests: &[Request], needle: &str) -> usize {
    requests
        .iter()
        .filter(|r| r.url.path().contains(needle))
        .count()
}

#[tokio::test(flavor = "multi_thread")]
async fn first_open_serves_the_bundled_snapshot_with_zero_requests() {
    let server = MockServer::start().await;
    let db = Arc::new(Database::open_in_memory().unwrap());
    // Default policy: the background pass waits 30 s, far longer than this test.
    let svc = service_with_policy(&server.uri(), &db, RefreshPolicy::default());
    let sections = svc.recommendations(8192).await.unwrap();
    let ids: Vec<_> = sections.iter().map(|s| s.id).collect();
    assert!(ids.contains(&SectionId::BestForThisMac));
    assert!(ids.contains(&SectionId::Coding));
    assert!(sections.iter().all(|s| !s.stale && !s.items.is_empty()));
    assert!(sections[0].items.iter().all(|m| m.estimate.is_approximate));
    assert_eq!(
        server.received_requests().await.unwrap().len(),
        0,
        "no network request on first open"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn first_open_works_offline_and_empty_cache() {
    let db = Arc::new(Database::open_in_memory().unwrap());
    let svc = service_with_policy("http://127.0.0.1:1", &db, RefreshPolicy::default());
    let sections = svc.recommendations(8192).await.unwrap();
    assert!(!sections.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn an_empty_snapshot_and_cache_yield_no_sections_and_no_error() {
    let db = Arc::new(Database::open_in_memory().unwrap());
    let svc = service_for("http://127.0.0.1:1", &db)
        .with_recommendation_options(Snapshot::empty(), RefreshPolicy::default());
    assert!(svc.recommendations(8192).await.unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn cached_details_take_precedence_over_the_snapshot() {
    let server = MockServer::start().await;
    mount_repo(&server).await;
    let db = Arc::new(Database::open_in_memory().unwrap());
    let svc = service_for(&server.uri(), &db)
        .with_recommendation_options(Snapshot::empty(), RefreshPolicy::default());
    svc.details(REPO).await.unwrap();
    let before = server.received_requests().await.unwrap().len();
    let sections = svc.recommendations(8192).await.unwrap();
    assert_eq!(sections[0].items[0].summary.repo_id, REPO);
    assert_eq!(server.received_requests().await.unwrap().len(), before);
}

#[tokio::test(flavor = "multi_thread")]
async fn background_pass_is_capped_and_stops_at_the_per_pass_limit() {
    let server = MockServer::start().await; // every repository answers 404
    let db = Arc::new(Database::open_in_memory().unwrap());
    let svc = service_with_policy(&server.uri(), &db, instant_refresh(3));
    let report = svc.refresh_recommendations().await;
    assert!(!report.aborted);
    let requests = server.received_requests().await.unwrap();
    // The tree is read at the commit model_info announces, so a repository that answers 404
    // costs one request, not two: 3 x model_info + the top-downloads search. (A healthy
    // repository still costs model_info + tree, see the next test.)
    assert_eq!(requests_to(&requests, "/tree/"), 0, "{requests:?}");
    assert_eq!(requests_to(&requests, "/api/models/"), 3, "{requests:?}");
    assert_eq!(requests.len(), 4);
}

#[tokio::test(flavor = "multi_thread")]
async fn background_pass_refreshes_stalest_first_then_leaves_fresh_entries_alone() {
    let server = MockServer::start().await;
    mount_repo(&server).await;
    let db = Arc::new(Database::open_in_memory().unwrap());
    // `Qwen/Qwen2.5-0.5B-Instruct-GGUF` sorts first among the never-cached seeds.
    let svc = service_with_policy(&server.uri(), &db, instant_refresh(1));
    let report = svc.refresh_recommendations().await;
    assert_eq!(report.refreshed, 1);
    let first = server.received_requests().await.unwrap();
    assert_eq!(requests_to(&first, REPO), 2);
    // The refreshed repository is now cached and fresh: the next pass moves on.
    svc.refresh_recommendations().await;
    let second = server.received_requests().await.unwrap();
    assert_eq!(requests_to(&second, REPO), 2, "fresh entry not refetched");
    assert!(second.len() > first.len());
}

#[tokio::test(flavor = "multi_thread")]
async fn background_pass_waits_between_repositories() {
    let server = MockServer::start().await;
    let db = Arc::new(Database::open_in_memory().unwrap());
    let policy = RefreshPolicy {
        spacing: Duration::from_millis(60),
        ..instant_refresh(3)
    };
    let svc = service_with_policy(&server.uri(), &db, policy);
    let started = std::time::Instant::now();
    svc.refresh_recommendations().await;
    assert!(
        started.elapsed() >= Duration::from_millis(120),
        "{:?}",
        started.elapsed()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn background_pass_aborts_on_rate_limit_instead_of_hammering() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(429).insert_header("retry-after", "1"))
        .mount(&server)
        .await;
    let db = Arc::new(Database::open_in_memory().unwrap());
    let svc = service_with_policy(&server.uri(), &db, instant_refresh(6));
    let report = svc.refresh_recommendations().await;
    assert!(report.aborted);
    assert_eq!(report.refreshed, 0);
    let n = server.received_requests().await.unwrap().len();
    // Only the first repository was attempted (two parallel calls, each retried a bounded
    // number of times), not the other five.
    assert!(n <= 6, "{n} requests");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn recommendations_start_a_single_background_pass() {
    let server = MockServer::start().await;
    // Keep the first repository request in flight until the second open returns. This
    // tests overlapping passes without depending on scheduler timing.
    let (started_tx, started_rx) = tokio::sync::oneshot::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
    let started_tx = std::sync::Mutex::new(Some(started_tx));
    let release_rx = std::sync::Mutex::new(release_rx);
    Mock::given(method("GET"))
        .and(path(format!("/api/models/{REPO}")))
        .respond_with(move |_: &Request| {
            if let Some(tx) = started_tx.lock().unwrap().take() {
                let _ = tx.send(());
                let _ = release_rx
                    .lock()
                    .unwrap()
                    .recv_timeout(Duration::from_secs(10));
            }
            ResponseTemplate::new(404)
        })
        .mount(&server)
        .await;
    let db = Arc::new(Database::open_in_memory().unwrap());
    let svc = service_with_policy(&server.uri(), &db, instant_refresh(2));
    svc.recommendations(8192).await.unwrap();
    tokio::time::timeout(Duration::from_secs(10), started_rx)
        .await
        .expect("first refresh did not start")
        .unwrap();
    svc.recommendations(8192).await.unwrap();
    release_tx.send(()).unwrap();

    let requests = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let requests = server.received_requests().await.unwrap();
            // Two 404 model-info requests, then the top-downloads search.
            if requests.len() >= 3 {
                break requests;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("background pass did not finish its requests");
    let repo_paths: std::collections::HashSet<_> = requests
        .iter()
        .map(|r| r.url.path())
        .filter(|path| path.starts_with("/api/models/"))
        .collect();
    assert_eq!(repo_paths.len(), 2, "{requests:?}");
    assert!(repo_paths.contains(format!("/api/models/{REPO}").as_str()));
    assert_eq!(
        requests
            .iter()
            .filter(|r| r.url.path() == "/api/models")
            .count(),
        1,
        "{requests:?}"
    );
    assert_eq!(requests_to(&requests, "/tree/"), 0, "{requests:?}");
    assert_eq!(requests.len(), 3, "{requests:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn detail_ttl_is_jittered_per_repository_and_never_exceeds_24h() {
    let server = MockServer::start().await;
    mount_repo(&server).await;
    let db = Arc::new(Database::open_in_memory().unwrap());
    let now = Arc::new(AtomicI64::new(1_000_000));
    let clock = Arc::clone(&now);
    let cache = CatalogCache::with_clock(
        Arc::clone(&db),
        Arc::new(move || clock.load(Ordering::SeqCst)),
    );
    let hf = HfClient::with_base_url(&server.uri(), None).unwrap();
    let svc = CatalogService::with_cache(cache, hardware(), hf);
    svc.details(REPO).await.unwrap();
    let n = server.received_requests().await.unwrap().len();

    let ttl = jittered_ttl_ms(DETAILS_TTL_MS, &format!("details:{REPO}"));
    assert!((DETAILS_TTL_MS / 100 * JITTER_FLOOR_PERCENT..=DETAILS_TTL_MS).contains(&ttl));
    now.fetch_add(ttl - 1, Ordering::SeqCst);
    svc.details(REPO).await.unwrap();
    assert_eq!(server.received_requests().await.unwrap().len(), n);
    // Past the (jittered) TTL of the details entry the repository is refetched.
    now.fetch_add(DETAILS_TTL_MS, Ordering::SeqCst);
    svc.details(REPO).await.unwrap();
    assert!(server.received_requests().await.unwrap().len() > n);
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
        .and(path(format!("/api/models/{gated}/tree/{GATED_SHA}")))
        .respond_with(
            ResponseTemplate::new(200).set_body_bytes(fixture("hf_tree_qwen2.5-0.5b.json")),
        )
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("/{gated}/raw/{GATED_SHA}/README.md")))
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
            .filter(|r| r.url.path().ends_with(&format!("/tree/{SHA}")))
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
        .filter(|r| r.url.path().ends_with(&format!("/tree/{SHA}")))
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

/// Serves the recorded model info with a `sha` that tests can change.
struct MovingHead(std::sync::Mutex<String>);

impl Respond for MovingHead {
    fn respond(&self, _req: &Request) -> ResponseTemplate {
        let body = String::from_utf8(fixture("hf_model_qwen2.5-0.5b.json"))
            .unwrap()
            .replace(SHA, &self.0.lock().unwrap());
        ResponseTemplate::new(200).set_body_string(body)
    }
}

fn tree_requests(requests: &[Request]) -> Vec<String> {
    requests
        .iter()
        .filter(|r| r.url.path().contains("/tree/"))
        .map(|r| r.url.path().rsplit('/').next().unwrap().to_string())
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn tree_readme_and_header_reads_are_pinned_to_the_commit() {
    let server = MockServer::start().await;
    mount_repo(&server).await;
    let db = Arc::new(Database::open_in_memory().unwrap());
    let svc = service_for(&server.uri(), &db);
    svc.details(REPO).await.unwrap();
    svc.estimate_variants(REPO, 8192).await.unwrap();
    let requests = server.received_requests().await.unwrap();
    let paths: Vec<_> = requests.iter().map(|r| r.url.path().to_string()).collect();
    assert!(paths.iter().any(|p| p.ends_with(&format!("/tree/{SHA}"))));
    assert!(paths
        .iter()
        .any(|p| p.ends_with(&format!("/raw/{SHA}/README.md"))));
    assert!(paths
        .iter()
        .any(|p| p.contains(&format!("/resolve/{SHA}/")) && p.ends_with(".gguf")));
    assert!(
        paths
            .iter()
            .all(|p| !p.contains("/main/") && !p.ends_with("/tree/main")),
        "nothing is read from a moving branch: {paths:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn caches_are_keyed_by_commit_and_accept_64_digit_ids() {
    const C2: &str = "2222222222222222222222222222222222222222";
    let c3 = "3".repeat(64);
    let server = MockServer::start().await;
    let head = Arc::new(MovingHead(std::sync::Mutex::new(SHA.to_string())));
    struct Shared(Arc<MovingHead>);
    impl Respond for Shared {
        fn respond(&self, req: &Request) -> ResponseTemplate {
            self.0.respond(req)
        }
    }
    Mock::given(method("GET"))
        .and(path(format!("/api/models/{REPO}")))
        .respond_with(Shared(Arc::clone(&head)))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(wiremock::matchers::path_regex(format!(
            r"^/api/models/{}/tree/[0-9a-f]+$",
            REPO.replace('.', r"\.")
        )))
        .respond_with(
            ResponseTemplate::new(200).set_body_bytes(fixture("hf_tree_qwen2.5-0.5b.json")),
        )
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(wiremock::matchers::path_regex(
            r"/raw/[0-9a-f]+/README\.md$",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_string("# Readme\n"))
        .mount(&server)
        .await;

    let db = Arc::new(Database::open_in_memory().unwrap());
    let now = Arc::new(AtomicI64::new(0));
    let clock = Arc::clone(&now);
    let cache = CatalogCache::with_clock(
        Arc::clone(&db),
        Arc::new(move || clock.load(Ordering::SeqCst)),
    );
    let svc = CatalogService::with_cache(
        cache,
        hardware(),
        HfClient::with_base_url(&server.uri(), None).unwrap(),
    );
    let day = 25 * 60 * 60 * 1000;
    let set = |sha: &str| *head.0.lock().unwrap() = sha.to_string();
    let trees = || async { tree_requests(&server.received_requests().await.unwrap()) };

    svc.details(REPO).await.unwrap();
    assert_eq!(trees().await, vec![SHA.to_string()]);

    // Details are fresh: neither the tree nor the listing is requested again.
    svc.details(REPO).await.unwrap();
    assert_eq!(trees().await.len(), 1);

    // The repository moves on: a new commit means a new tree.
    set(C2);
    now.store(day, Ordering::SeqCst);
    svc.details(REPO).await.unwrap();
    assert_eq!(trees().await, vec![SHA.to_string(), C2.to_string()]);

    // A 64-digit (SHA-256) commit id is accepted.
    set(&c3);
    now.store(2 * day, Ordering::SeqCst);
    svc.details(REPO).await.unwrap();
    assert_eq!(trees().await.last(), Some(&c3));

    // Back to a commit seen before: its tree is still cached, no new tree request.
    set(SHA);
    now.store(3 * day, Ordering::SeqCst);
    let details = svc.details(REPO).await.unwrap();
    assert!(!details.stale);
    assert_eq!(trees().await.len(), 3);
}

/// A CDN that answers 403 to the first `failures` range requests, then serves the header.
struct ExpiringCdn {
    bytes: ServeBytes,
    failures: usize,
    seen: std::sync::atomic::AtomicUsize,
}

impl Respond for ExpiringCdn {
    fn respond(&self, req: &Request) -> ResponseTemplate {
        if self.seen.fetch_add(1, Ordering::SeqCst) < self.failures {
            return ResponseTemplate::new(403);
        }
        self.bytes.respond(req)
    }
}

async fn mount_repo_with_cdn(server: &MockServer, failures: usize) {
    let api = format!("/api/models/{REPO}");
    Mock::given(method("GET"))
        .and(path(api.clone()))
        .respond_with(
            ResponseTemplate::new(200).set_body_bytes(fixture("hf_model_qwen2.5-0.5b.json")),
        )
        .mount(server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("{api}/tree/{SHA}")))
        .respond_with(
            ResponseTemplate::new(200).set_body_bytes(fixture("hf_tree_qwen2.5-0.5b.json")),
        )
        .mount(server)
        .await;
    Mock::given(method("GET"))
        .and(path_regex_resolve())
        .respond_with(
            ResponseTemplate::new(302)
                .insert_header("location", cdn_url(server))
                .insert_header("x-repo-commit", SHA),
        )
        .mount(server)
        .await;
    Mock::given(method("GET"))
        .and(path_regex(r"^/cdn/.+\.gguf$"))
        .respond_with(ExpiringCdn {
            bytes: ServeBytes(fixture("qwen2.5-0.5b-q4_k_m.head.gguf")),
            failures,
            seen: std::sync::atomic::AtomicUsize::new(0),
        })
        .mount(server)
        .await;
}

fn service_with_token(base: &str, db: &Arc<Database>) -> CatalogService {
    let hf = HfClient::with_base_url(base, Some("hf_secret".into()))
        .unwrap()
        .with_retry_policy(fast_retry());
    CatalogService::new(Arc::clone(db), hardware(), hf)
}

#[tokio::test(flavor = "multi_thread")]
async fn detail_header_read_is_one_resolve_then_ranges_on_the_cdn_without_credentials() {
    let server = MockServer::start().await;
    mount_repo(&server).await;
    let db = Arc::new(Database::open_in_memory().unwrap());
    let svc = service_with_token(&server.uri(), &db);
    let all = svc.estimate_variants(REPO, 8192).await.unwrap();
    assert!(all.iter().all(|v| !v.estimate.is_approximate));
    let reqs = server.received_requests().await.unwrap();
    assert_eq!(count_path(&reqs, "/resolve/"), 1);
    let ranges: Vec<_> = reqs
        .iter()
        .filter(|r| r.url.path().starts_with("/cdn/"))
        .collect();
    assert!(!ranges.is_empty());
    assert!(
        reqs.iter().all(|r| r.method.as_str() != "HEAD"),
        "no HEAD request"
    );
    // The token goes to the Hugging Face origin only.
    assert!(reqs
        .iter()
        .filter(|r| r.url.path().contains("/resolve/"))
        .all(|r| r.headers.contains_key("authorization")));
    assert!(ranges
        .iter()
        .all(|r| !r.headers.contains_key("authorization")));
    assert!(ranges.iter().all(|r| r.url.host_str() == Some("localhost")));
    // Same bytes, same parse as reading the file directly.
    let direct = nido_core::gguf::read_metadata_from_path(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/qwen2.5-0.5b-q4_k_m.head.gguf"),
    )
    .unwrap();
    let q4 = all
        .iter()
        .find(|v| v.quant == Quant::new("Q4_K_M"))
        .unwrap();
    assert_eq!(
        q4.estimate.kv_cache_bytes,
        u64::from(direct.block_count)
            * u64::from(direct.head_count_kv)
            * 8192
            * (u64::from(direct.key_length.unwrap_or(64))
                + u64::from(direct.value_length.unwrap_or(64)))
            * 2
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn cached_or_card_paths_never_resolve_or_range() {
    let server = MockServer::start().await;
    mount_repo(&server).await;
    let db = Arc::new(Database::open_in_memory().unwrap());
    let svc = service_for(&server.uri(), &db);
    svc.estimate_variants(REPO, 8192).await.unwrap();
    let before = server.received_requests().await.unwrap().len();
    // Cached exact metadata: no header request of any kind.
    svc.estimate_variants(REPO, 16384).await.unwrap();
    svc.quick_rating(REPO, 8192).await.unwrap();
    assert_eq!(server.received_requests().await.unwrap().len(), before);

    // A card with only the search summary makes no request at all.
    let fresh = MockServer::start().await;
    let db2 = Arc::new(Database::open_in_memory().unwrap());
    let svc2 = service_for(&fresh.uri(), &db2);
    let page = {
        let s = MockServer::start().await;
        mount_search(&s).await;
        service_for(&s.uri(), &db2)
            .search(&qwen_query())
            .await
            .unwrap()
    };
    for card in &page.items {
        svc2.quick_rating_card(card, 8192).await.unwrap();
    }
    assert!(fresh.received_requests().await.unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn an_expired_signed_url_is_resolved_again_exactly_once() {
    let server = MockServer::start().await;
    mount_repo_with_cdn(&server, 1).await;
    let db = Arc::new(Database::open_in_memory().unwrap());
    let svc = service_for(&server.uri(), &db);
    let all = svc.estimate_variants(REPO, 8192).await.unwrap();
    assert!(all.iter().all(|v| !v.estimate.is_approximate));
    let reqs = server.received_requests().await.unwrap();
    assert_eq!(count_path(&reqs, "/resolve/"), 2);
    assert!(reqs.iter().all(|r| r.method.as_str() != "HEAD"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_persistently_forbidden_cdn_is_not_resolved_more_than_twice() {
    let server = MockServer::start().await;
    mount_repo_with_cdn(&server, usize::MAX).await;
    let db = Arc::new(Database::open_in_memory().unwrap());
    let svc = service_for(&server.uri(), &db);
    let all = svc.estimate_variants(REPO, 8192).await.unwrap();
    assert!(all.iter().all(|v| v.estimate.is_approximate));
    let reqs = server.received_requests().await.unwrap();
    assert_eq!(count_path(&reqs, "/resolve/"), 2);
    assert_eq!(count_path(&reqs, "/cdn/"), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn header_read_errors_never_contain_the_signed_url() {
    let server = MockServer::start().await;
    mount_repo_with_cdn(&server, usize::MAX).await;
    let url = cdn_url(&server);
    let err = nido_core::gguf::inspect_resolved_url(url, "test".into(), None)
        .await
        .unwrap_err();
    assert_eq!(err.http_status(), Some(403));
    for text in [err.to_string(), format!("{err:?}")] {
        assert!(
            !text.contains("sig-secret") && !text.contains("X-Amz"),
            "{text}"
        );
    }
    // A connection failure (reqwest embeds the URL by default) is clean too.
    let dead = "http://localhost:1/cdn/m.gguf?X-Amz-Signature=sig-secret".to_string();
    let err = nido_core::gguf::inspect_resolved_url(dead, "test".into(), None)
        .await
        .unwrap_err();
    for text in [err.to_string(), format!("{err:?}")] {
        assert!(
            !text.contains("sig-secret") && !text.contains("X-Amz"),
            "{text}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn opening_a_card_loads_model_info_and_tree_once() {
    let server = MockServer::start().await;
    mount_repo(&server).await;
    let db = Arc::new(Database::open_in_memory().unwrap());
    let svc = service_for(&server.uri(), &db);
    let (detail, estimates) = tokio::join!(svc.details(REPO), svc.estimate_variants(REPO, 8192));
    detail.unwrap();
    estimates.unwrap();
    let requests = server.received_requests().await.unwrap();
    let info = requests
        .iter()
        .filter(|r| r.url.path() == format!("/api/models/{REPO}"))
        .count();
    assert_eq!(info, 1, "model_info must be requested once");
    assert_eq!(count_path(&requests, &format!("/tree/{SHA}")), 1);
}
