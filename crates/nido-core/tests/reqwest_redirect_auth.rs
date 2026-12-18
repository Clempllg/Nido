//! HF audit D8: does the locked `reqwest` strip `Authorization` when a redirect leaves the
//! original origin? Two local wiremock servers play the Hugging Face host and the CDN. The
//! observed behaviour is asserted so that a `reqwest` upgrade that changes it fails here.
//!
//! The clients are built exactly like the ones in `download/mod.rs` (async) and
//! `gguf/range_reader.rs` (blocking): default redirect policy, no custom `redirect(..)`.

use std::time::Duration;

use reqwest::header::{AUTHORIZATION, RANGE};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const TOKEN: &str = "Bearer hf_test_token_not_real";

/// Mounts `/resolve` on `origin` (redirecting to `target_url`) and `/final` on `target`.
async fn mount(origin: &MockServer, target: &MockServer, target_url: &str) {
    Mock::given(method("GET"))
        .and(path("/resolve"))
        .respond_with(ResponseTemplate::new(302).insert_header("Location", target_url))
        .mount(origin)
        .await;
    Mock::given(method("GET"))
        .and(path("/final"))
        .respond_with(ResponseTemplate::new(200).set_body_string("ok"))
        .mount(target)
        .await;
}

/// `(authorization, range)` seen by the final server.
async fn seen_by_target(target: &MockServer) -> (Option<String>, Option<String>) {
    let reqs = target.received_requests().await.expect("recording enabled");
    let last = reqs.last().expect("the redirect was followed");
    let get = |h: &str| {
        last.headers
            .get(h)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string)
    };
    (get("authorization"), get("range"))
}

async fn send_async(url: &str) {
    // Same builder as `DownloadManager::with_config`.
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(30))
        .build()
        .unwrap();
    let resp = client
        .get(url)
        .header(AUTHORIZATION, TOKEN)
        .header(RANGE, "bytes=5-")
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status().as_u16(), 200);
}

/// Different host name (`127.0.0.1` -> `localhost`): the typical HF -> CDN hop.
#[tokio::test]
async fn async_client_strips_authorization_on_different_host() {
    let (origin, target) = (MockServer::start().await, MockServer::start().await);
    let target_url = format!("http://localhost:{}/final", target.address().port());
    mount(&origin, &target, &target_url).await;
    send_async(&format!("{}/resolve", origin.uri())).await;
    let (auth, range) = seen_by_target(&target).await;
    assert_eq!(auth, None, "Authorization must not reach another host");
    assert_eq!(range.as_deref(), Some("bytes=5-"), "Range survives");
}

/// Same host name, different port: also a different origin.
#[tokio::test]
async fn async_client_strips_authorization_on_different_port() {
    let (origin, target) = (MockServer::start().await, MockServer::start().await);
    let target_url = format!("{}/final", target.uri());
    mount(&origin, &target, &target_url).await;
    send_async(&format!("{}/resolve", origin.uri())).await;
    let (auth, _) = seen_by_target(&target).await;
    // Observed with reqwest 0.13.5, recorded by the assertion below.
    assert_eq!(
        auth, None,
        "different port is treated as a different origin"
    );
}

/// Same origin: the header must be kept (resume through an internal redirect).
#[tokio::test]
async fn async_client_keeps_authorization_on_same_origin() {
    let server = MockServer::start().await;
    let target_url = format!("{}/final", server.uri());
    mount(&server, &server, &target_url).await;
    send_async(&format!("{}/resolve", server.uri())).await;
    let (auth, _) = seen_by_target(&server).await;
    assert_eq!(auth.as_deref(), Some(TOKEN));
}

/// The blocking client of `RangeReader` (sensitive header value, default policy).
#[test]
fn blocking_range_reader_strips_authorization_on_different_host() {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    let (origin, target) = rt.block_on(async {
        let (o, t) = (MockServer::start().await, MockServer::start().await);
        let target_url = format!("http://localhost:{}/final", t.address().port());
        mount(&o, &t, &target_url).await;
        (o, t)
    });
    let url = format!("{}/resolve", origin.uri());
    std::thread::spawn(move || {
        let client = reqwest::blocking::Client::builder().build().unwrap();
        let mut v = reqwest::header::HeaderValue::from_static(TOKEN);
        v.set_sensitive(true);
        let resp = client
            .get(url)
            .header(RANGE, "bytes=0-9")
            .header(AUTHORIZATION, v)
            .send()
            .unwrap();
        assert_eq!(resp.status().as_u16(), 200);
    })
    .join()
    .unwrap();
    let (auth, range) = rt.block_on(seen_by_target(&target));
    assert_eq!(auth, None);
    assert_eq!(range.as_deref(), Some("bytes=0-9"));
}

/// A manual hop (`redirect(Policy::none())`, as one would write to pin the signed URL)
/// leaves the caller in charge: the header is only sent where the caller puts it.
#[tokio::test]
async fn manual_redirect_policy_none_returns_the_302_without_following() {
    let (origin, target) = (MockServer::start().await, MockServer::start().await);
    let target_url = format!("http://localhost:{}/final", target.address().port());
    mount(&origin, &target, &target_url).await;
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    let resp = client
        .get(format!("{}/resolve", origin.uri()))
        .header(AUTHORIZATION, TOKEN)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status().as_u16(), 302);
    assert_eq!(
        resp.headers().get("location").unwrap().to_str().unwrap(),
        target_url
    );
    assert!(target.received_requests().await.unwrap().is_empty());
    // Second hop sent by hand without the token reaches the CDN with no Authorization.
    let second = client.get(&target_url).send().await.unwrap();
    assert_eq!(second.status().as_u16(), 200);
    assert_eq!(seen_by_target(&target).await.0, None);
}
