use std::sync::Arc;

use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;
use crate::secrets::MemoryProviderSecrets;

fn service() -> (ProviderService, Arc<MemoryProviderSecrets>, Arc<Database>) {
    let db = Arc::new(Database::open_in_memory().unwrap());
    let secrets = Arc::new(MemoryProviderSecrets::default());
    let service = ProviderService::new(Arc::clone(&db), secrets.clone());
    (service, secrets, db)
}

fn new_provider(kind: ProviderKind, url: &str) -> NewProvider {
    NewProvider {
        kind,
        name: None,
        base_url: Some(url.into()),
        api_key: None,
        enabled: None,
    }
}

const TAGS: &str = include_str!("../../tests/fixtures/ollama_tags_docs_shape.json");
const VERSION: &str = include_str!("../../tests/fixtures/ollama_version.json");

async fn fake_ollama() -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/version"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(VERSION, "application/json"))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/tags"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(TAGS, "application/json"))
        .mount(&server)
        .await;
    server
}

#[tokio::test]
async fn add_update_remove_roundtrip_keeps_keys_out_of_the_database() {
    let (svc, secrets, db) = service();
    let added = svc
        .add(NewProvider {
            api_key: Some("  sk-secret-123 ".into()),
            ..new_provider(ProviderKind::OpenaiCompatible, "127.0.0.1:1234/v1/")
        })
        .await
        .unwrap();
    assert_eq!(added.base_url, "http://127.0.0.1:1234");
    assert_eq!(added.name, "OpenAI-compatible server");
    assert!(added.has_api_key && added.is_loopback && added.enabled);
    assert_eq!(
        secrets.get(&added.id).unwrap().as_deref(),
        Some("sk-secret-123")
    );
    // The key is nowhere in the SQLite file content.
    {
        let conn = db.lock().unwrap();
        let mut stmt = conn
            .prepare("SELECT id || kind || name || base_url FROM providers")
            .unwrap();
        let dump: Vec<String> = stmt
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert!(dump.iter().all(|row| !row.contains("sk-secret")));
    }

    let updated = svc
        .update(
            &added.id,
            ProviderPatch {
                name: Some("LM Studio".into()),
                base_url: Some("http://192.168.1.9:1234".into()),
                enabled: Some(false),
                clear_api_key: true,
                ..ProviderPatch::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(updated.name, "LM Studio");
    assert!(!updated.enabled && !updated.has_api_key && !updated.is_loopback);
    assert_eq!(secrets.get(&added.id).unwrap(), None);
    assert_eq!(svc.list().await.unwrap(), vec![updated]);

    svc.remove(&added.id).await.unwrap();
    assert!(svc.list().await.unwrap().is_empty());
    assert!(svc.remove(&added.id).await.is_err());
}

#[tokio::test]
async fn rejects_invalid_addresses_and_names() {
    let (svc, _, _) = service();
    assert!(svc
        .add(new_provider(ProviderKind::Ollama, "ftp://nope"))
        .await
        .is_err());
    let long = NewProvider {
        name: Some("x".repeat(100)),
        ..new_provider(ProviderKind::Ollama, "127.0.0.1:11434")
    };
    assert!(svc.add(long).await.is_err());
}

#[tokio::test]
async fn tests_and_lists_models_of_an_ollama_server() {
    let server = fake_ollama().await;
    let (svc, _, _) = service();
    let p = svc
        .add(new_provider(ProviderKind::Ollama, &server.uri()))
        .await
        .unwrap();
    let result = svc.test(&p.id).await.unwrap();
    assert_eq!(result.status, ConnectionStatus::Connected);
    assert_eq!(result.version.as_deref(), Some("0.40.22"));
    assert_eq!(result.model_count, Some(1));
    let models = svc.list_models(&p.id).await.unwrap();
    assert_eq!(models[0].id, "llama3.2:3b");
    let stored = &svc.list().await.unwrap()[0];
    assert_eq!(stored.status, ConnectionStatus::Connected);
    assert!(stored.last_checked_at.is_some());
}

#[tokio::test]
async fn openai_compatible_servers_get_the_bearer_key() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .and(header("authorization", "Bearer k-1"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(
                serde_json::json!({"object":"list","data":[{"id":"m1"},{"id":"m2"}]}),
            ),
        )
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&server)
        .await;
    let (svc, _, _) = service();
    let ok = svc
        .add(NewProvider {
            api_key: Some("k-1".into()),
            ..new_provider(ProviderKind::OpenaiCompatible, &server.uri())
        })
        .await
        .unwrap();
    assert_eq!(svc.test(&ok.id).await.unwrap().model_count, Some(2));
    let anon = svc
        .add(new_provider(ProviderKind::OpenaiCompatible, &server.uri()))
        .await
        .unwrap();
    let denied = svc.test(&anon.id).await.unwrap();
    assert_eq!(denied.status, ConnectionStatus::Unauthorized);
    // A draft being edited reuses the stored key when none is typed.
    let draft = svc
        .test_draft(
            ProviderKind::OpenaiCompatible,
            &server.uri(),
            None,
            Some(ok.id.clone()),
        )
        .await
        .unwrap();
    assert_eq!(draft.status, ConnectionStatus::Connected);
}

#[tokio::test]
async fn unreachable_servers_are_reported_not_raised() {
    let (svc, _, _) = service();
    // Bind then drop a listener to get a port nothing listens on.
    let port = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let p = svc
        .add(new_provider(
            ProviderKind::Ollama,
            &format!("http://127.0.0.1:{port}"),
        ))
        .await
        .unwrap();
    let result = svc.test(&p.id).await.unwrap();
    assert_eq!(result.status, ConnectionStatus::Unreachable);
    assert!(result.message.is_some());
    let err = svc.list_models(&p.id).await.unwrap_err();
    assert_eq!(err.code, ErrorCode::ProviderUnreachable);
    assert_eq!(
        svc.list().await.unwrap()[0].status,
        ConnectionStatus::Unreachable
    );
}

#[tokio::test]
async fn disabled_providers_serve_nothing() {
    let server = fake_ollama().await;
    let (svc, _, _) = service();
    let p = svc
        .add(NewProvider {
            enabled: Some(false),
            ..new_provider(ProviderKind::Ollama, &server.uri())
        })
        .await
        .unwrap();
    assert!(svc.list_models(&p.id).await.is_err());
}

#[test]
fn same_server_treats_localhost_and_loopback_alike() {
    assert!(same_server(
        "http://localhost:11434",
        "http://127.0.0.1:11434"
    ));
    assert!(!same_server(
        "http://127.0.0.1:1234",
        "http://127.0.0.1:11434"
    ));
}

#[tokio::test]
async fn oversized_model_lists_are_rejected() {
    let server = MockServer::start().await;
    let big = format!(
        r#"{{"models":[],"pad":"{}"}}"#,
        "x".repeat(client::MAX_RESPONSE_BYTES + 1)
    );
    Mock::given(method("GET"))
        .and(path("/api/tags"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(big, "application/json"))
        .mount(&server)
        .await;
    let http = reqwest::Client::new();
    let err = client::list_models(&http, ProviderKind::Ollama, &server.uri(), None)
        .await
        .unwrap_err();
    assert!(matches!(err, ProviderError::Unexpected(m) if m.contains("too large")));
}
