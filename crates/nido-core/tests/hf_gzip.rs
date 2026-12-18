use nido_core::catalog::{parse_search, HfClient, SearchQuery};
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[tokio::test]
async fn catalog_accepts_and_decodes_gzip_search_response() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/models"))
        .and(header("accept-encoding", "gzip"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-encoding", "gzip")
                .set_body_bytes(include_bytes!("fixtures/hf/api/a1_search.body.gz").to_vec()),
        )
        .expect(1)
        .mount(&server)
        .await;
    let client = HfClient::with_base_url(&server.uri(), None).unwrap();
    let (models, _) = client.search(&SearchQuery::default()).await.unwrap();
    let expected = parse_search(include_str!("fixtures/hf/api/a1_search.body")).unwrap();
    assert!(!models.is_empty());
    assert_eq!(models, expected);
}
