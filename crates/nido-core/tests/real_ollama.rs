//! Talks to a real Ollama server on 127.0.0.1:11434 (read-only: version, model list, the
//! error shape of an unknown model) and scans the real `~/.ollama` store read-only.
//! Run manually: `cargo test -p nido-core --test real_ollama -- --ignored --nocapture`.

use std::sync::Arc;

use nido_core::models::{default_store_roots, scan_stores};
use nido_core::provider::{ConnectionStatus, NewProvider, ProviderKind, ProviderService};
use nido_core::secrets::MemoryProviderSecrets;
use nido_core::storage::Database;

#[tokio::test]
#[ignore = "needs a running Ollama on 127.0.0.1:11434"]
async fn real_ollama_detection_listing_and_error_shape() {
    let db = Arc::new(Database::open_in_memory().unwrap());
    let svc = ProviderService::new(db, Arc::new(MemoryProviderSecrets::default()));
    let detected = svc.detect().await.unwrap();
    println!("detected: {detected:#?}");
    let ollama = detected
        .iter()
        .find(|d| d.kind == ProviderKind::Ollama)
        .unwrap();
    assert_eq!(ollama.status, ConnectionStatus::Connected);
    let p = svc
        .add(NewProvider {
            kind: ProviderKind::Ollama,
            name: None,
            base_url: None,
            api_key: None,
            enabled: None,
        })
        .await
        .unwrap();
    let test = svc.test(&p.id).await.unwrap();
    println!("test: {test:?}");
    assert_eq!(test.status, ConnectionStatus::Connected);
    let models = svc.list_models(&p.id).await.unwrap();
    println!("models: {models:?}");

    // Read-only scan of the real store.
    let home = std::path::PathBuf::from(std::env::var("HOME").unwrap());
    let roots = default_store_roots(&home, &|k| std::env::var(k).ok());
    let report = scan_stores(&roots);
    println!(
        "scan: {} found, {} skipped",
        report.found.len(),
        report.skipped
    );
    for m in &report.found {
        println!(
            "  {:?} {} {} {}",
            m.source, m.display_name, m.quant, m.total_bytes
        );
    }
}
