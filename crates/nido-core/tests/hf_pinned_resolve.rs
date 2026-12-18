//! `HfClient::resolve_pinned`: one `/resolve` request, no redirect followed to the CDN,
//! headers read from the recorded audit fixtures (`tests/fixtures/hf/download/d1_*`).

use std::path::PathBuf;

use nido_core::catalog::{HfClient, HfError};
use wiremock::matchers::{header, header_exists, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const REPO: &str = "Qwen/Qwen2.5-0.5B-Instruct-GGUF";
const FILE: &str = "qwen2.5-0.5b-instruct-q2_k.gguf";

/// Value of header `name` in a recorded HTTP/2 header dump.
fn recorded(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/hf/download/d1_resolve_range0.headers.txt");
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.eq_ignore_ascii_case(name).then(|| v.trim().to_string())
        })
        .unwrap_or_else(|| panic!("{name} missing from the fixture"))
}

/// A `/resolve` answer shaped like the recorded one, pointing at `location`.
fn recorded_redirect(location: &str) -> ResponseTemplate {
    ResponseTemplate::new(302)
        .insert_header("location", location)
        .insert_header("x-repo-commit", recorded("x-repo-commit").as_str())
        .insert_header("x-linked-size", recorded("x-linked-size").as_str())
        .insert_header("x-linked-etag", recorded("x-linked-etag").as_str())
}

fn cdn_url(server: &MockServer) -> String {
    // Another host name, hence another origin.
    format!(
        "http://localhost:{}/xet-bridge-us/abc?X-Amz-Signature=secret",
        server.address().port()
    )
}

#[tokio::test]
async fn reads_commit_size_and_hash_without_following_the_cdn_redirect() {
    let server = MockServer::start().await;
    let commit = recorded("x-repo-commit");
    Mock::given(method("GET"))
        .and(path(format!("/{REPO}/resolve/{commit}/{FILE}")))
        .and(header("range", "bytes=0-0"))
        .and(header("accept-encoding", "identity"))
        .respond_with(recorded_redirect(&cdn_url(&server)))
        .expect(1)
        .mount(&server)
        .await;
    let client = HfClient::with_base_url(&server.uri(), Some("hf_secret".into())).unwrap();

    let resolved = client.resolve_pinned(REPO, &commit, FILE).await.unwrap();
    assert_eq!(resolved.commit, commit);
    assert_eq!(resolved.size, Some(415_182_688));
    assert_eq!(
        resolved.sha256.as_deref(),
        Some("9ee36184e616dfc76df4f5dd66f908dbde6979524ae36e6cefb67f532f798cb8")
    );
    assert!(resolved.url().contains("X-Amz-Signature"));
    assert!(!resolved.sends_token(), "the CDN is another origin");
    let debug = format!("{resolved:?}");
    assert!(!debug.contains("X-Amz-Signature") && !debug.contains("localhost"));
    // Only the resolver was called, once: the CDN hop was not followed.
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
}

#[tokio::test]
async fn main_is_resolved_to_the_commit_announced_by_the_first_hop() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(format!("/{REPO}/resolve/main/{FILE}")))
        .respond_with(recorded_redirect(&cdn_url(&server)))
        .mount(&server)
        .await;
    let client = HfClient::with_base_url(&server.uri(), None).unwrap();
    let resolved = client.resolve_pinned(REPO, "main", FILE).await.unwrap();
    assert_eq!(resolved.commit, recorded("x-repo-commit"));
}

#[tokio::test]
async fn same_origin_redirects_keep_the_token_and_are_followed() {
    let server = MockServer::start().await;
    let commit = recorded("x-repo-commit");
    Mock::given(method("GET"))
        .and(path(format!("/{REPO}/resolve/{commit}/{FILE}")))
        .respond_with(
            ResponseTemplate::new(307)
                .insert_header("location", "/renamed/Repo/resolve/main/x.gguf")
                .insert_header("x-repo-commit", commit.as_str()),
        )
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/renamed/Repo/resolve/main/x.gguf"))
        .and(header("authorization", "Bearer hf_secret"))
        .respond_with(recorded_redirect(&cdn_url(&server)))
        .expect(1)
        .mount(&server)
        .await;
    let client = HfClient::with_base_url(&server.uri(), Some("hf_secret".into())).unwrap();
    let resolved = client.resolve_pinned(REPO, &commit, FILE).await.unwrap();
    assert_eq!(resolved.size, Some(415_182_688));
}

#[tokio::test]
async fn invalid_revisions_and_missing_commits_never_pin() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(302).insert_header("location", cdn_url(&server)))
        .mount(&server)
        .await;
    let client = HfClient::with_base_url(&server.uri(), None).unwrap();
    for bad in ["", "../x", "refs/pr/1", "abc", &"g".repeat(40)] {
        assert!(matches!(
            client.resolve_pinned(REPO, bad, FILE).await,
            Err(HfError::Parse(_))
        ));
    }
    // No `X-Repo-Commit` and `main` requested: there is nothing to pin to.
    assert!(matches!(
        client.resolve_pinned(REPO, "main", FILE).await,
        Err(HfError::Parse(_))
    ));
    // Only the last case reached the network.
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
}

#[tokio::test]
async fn errors_are_classified_and_feed_the_resolvers_bucket() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path_regex_any())
        .respond_with(
            ResponseTemplate::new(429)
                .insert_header("retry-after", "7")
                .insert_header("ratelimit", "\"resolvers\";r=0;t=7")
                .insert_header(
                    "ratelimit-policy",
                    "\"fixed window\";\"resolvers\";q=3000;w=300",
                ),
        )
        .mount(&server)
        .await;
    let client = HfClient::with_base_url(&server.uri(), None).unwrap();
    let err = client.resolve_pinned(REPO, "main", FILE).await.unwrap_err();
    assert!(matches!(err, HfError::RateLimited));
    let bucket = client.rate_limits().bucket("resolvers").unwrap();
    assert!(
        bucket.blocked_until.is_some(),
        "the resolvers bucket is blocked"
    );
    assert!(client.rate_limits().bucket("api").is_none());
}

#[tokio::test]
async fn small_files_served_by_the_resolver_itself_are_not_downloaded_twice() {
    let server = MockServer::start().await;
    let commit = recorded("x-repo-commit");
    Mock::given(method("GET"))
        .and(header_exists("range"))
        .respond_with(
            ResponseTemplate::new(206)
                .insert_header("x-repo-commit", commit.as_str())
                .insert_header("content-range", "bytes 0-0/1234")
                .set_body_bytes(b"x".to_vec()),
        )
        .mount(&server)
        .await;
    let client = HfClient::with_base_url(&server.uri(), Some("hf_secret".into())).unwrap();
    let resolved = client.resolve_pinned(REPO, "main", FILE).await.unwrap();
    assert_eq!(resolved.size, Some(1234));
    assert!(resolved.sends_token());
}

fn path_regex_any() -> wiremock::matchers::PathRegexMatcher {
    wiremock::matchers::path_regex(".*")
}
