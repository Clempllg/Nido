use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::*;
use crate::options::{GenerationOptions, Preset};
use crate::runtime::testing::FakeLauncher;
use crate::runtime::RuntimeConfig;
use crate::storage::installed_models_repo::{self, tests::record};

fn test_providers(db: &Arc<Database>) -> crate::provider::ProviderService {
    crate::provider::ProviderService::new(
        Arc::clone(db),
        Arc::new(crate::secrets::MemoryProviderSecrets::default()),
    )
}

struct Fixture {
    service: ChatService,
    fake: FakeLauncher,
    db: Arc<Database>,
}

fn fixture() -> Fixture {
    let db = Arc::new(Database::open_in_memory().unwrap());
    installed_models_repo::upsert(&db, &record("a/b:Q4_K_M", 1)).unwrap();
    let mut other = record("c/d:Q4_K_M", 2);
    other.display_name = "Model D".into();
    installed_models_repo::upsert(&db, &other).unwrap();
    let fake = FakeLauncher::default();
    let runtime = Runtime::new(
        Arc::new(fake.clone()),
        RuntimeConfig {
            health_interval: Duration::from_millis(10),
            health_timeout: Duration::from_secs(5),
            stop_grace: Duration::from_millis(200),
            default_read_bytes_per_second: 1_000_000_000,
        },
    );
    let settings = Arc::new(SettingsService::new(
        Arc::clone(&db),
        std::path::Path::new("/data"),
    ));
    let service = ChatService::new(
        Arc::clone(&db),
        runtime,
        ModelsService::new(Arc::clone(&db)),
        settings,
        test_providers(&db),
    );
    Fixture { service, fake, db }
}

#[derive(Clone, Default)]
struct Events(Arc<Mutex<Vec<GenerationEvent>>>);

impl Events {
    fn sink(&self) -> GenerationSink {
        let events = Arc::clone(&self.0);
        Arc::new(move |e| events.lock().unwrap().push(e))
    }

    async fn wait_end(&self) -> Vec<GenerationEvent> {
        for _ in 0..300 {
            {
                let events = self.0.lock().unwrap();
                if events.iter().any(|e| {
                    matches!(
                        e,
                        GenerationEvent::Finished { .. } | GenerationEvent::Error { .. }
                    )
                }) {
                    return events.clone();
                }
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("generation never ended");
    }
}

#[tokio::test]
async fn sends_a_message_streams_and_persists_everything() {
    let f = fixture();
    let chat = f
        .service
        .create_chat(Some("a/b:Q4_K_M".into()), None)
        .await
        .unwrap();
    f.service.load_model("a/b:Q4_K_M", None).await.unwrap();
    *f.fake.script.reasoning.lock().unwrap() = vec!["hmm".into()];
    let events = Events::default();
    let id = f
        .service
        .send_message(&chat.id, "  Hello   there  ", events.sink())
        .await
        .unwrap();
    let seen = events.wait_end().await;
    assert_eq!(
        seen[0],
        GenerationEvent::Started {
            message_id: id.clone()
        }
    );
    assert_eq!(
        seen[1..3],
        [
            GenerationEvent::ReasoningDelta { text: "hmm".into() },
            GenerationEvent::TokenProgress {
                generated_token_count: 1
            }
        ]
    );
    assert!(seen.contains(&GenerationEvent::ContentDelta {
        text: " world".into()
    }));
    assert!(matches!(
        seen.last().unwrap(),
        GenerationEvent::Finished {
            stopped: false,
            tokens_per_second: Some(_),
            ..
        }
    ));

    let loaded = f.service.get_chat(&chat.id).await.unwrap();
    assert_eq!(loaded.chat.title, "Hello there");
    assert_eq!(loaded.messages.len(), 2);
    assert_eq!(loaded.messages[0].role, MessageRole::User);
    let answer = &loaded.messages[1];
    assert_eq!(answer.id, id);
    assert_eq!(answer.content, "Hello world");
    assert_eq!(answer.reasoning.as_deref(), Some("hmm"));
    assert!(answer.reasoning_ms.is_some(), "thinking time is persisted");
    assert_eq!(answer.status, MessageStatus::Complete);
    assert_eq!(answer.tokens_per_second, Some(42.5));
    assert_eq!(answer.model_id.as_deref(), Some("a/b:Q4_K_M"));
    assert_eq!(answer.options_snapshot.as_ref().unwrap().temperature, 0.7);
    // The sampling options reached the server.
    let body = f.fake.script.requests.lock().unwrap()[0].clone();
    assert_eq!(body["messages"][0]["content"], "Hello   there");
    assert_eq!(body["top_k"], 40);
    assert!(!f.service.is_generating(&chat.id));
}

#[tokio::test]
async fn history_is_sent_with_the_next_request() {
    let f = fixture();
    let chat = f
        .service
        .create_chat(Some("a/b:Q4_K_M".into()), None)
        .await
        .unwrap();
    f.service.load_model("a/b:Q4_K_M", None).await.unwrap();
    for text in ["one", "two"] {
        let events = Events::default();
        f.service
            .send_message(&chat.id, text, events.sink())
            .await
            .unwrap();
        events.wait_end().await;
    }
    let body = f.fake.script.requests.lock().unwrap()[1].clone();
    let roles: Vec<&str> = body["messages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["role"].as_str().unwrap())
        .collect();
    assert_eq!(roles, ["user", "assistant", "user"]);
    assert_eq!(body["messages"][1]["content"], "Hello world");
}

#[tokio::test]
async fn the_local_runtime_rejects_an_overlapping_reply_before_writing_history() {
    let f = fixture();
    f.service.load_model("a/b:Q4_K_M", None).await.unwrap();
    let first = f.service.create_chat(None, None).await.unwrap();
    *f.fake.script.hang_after_tokens.lock().unwrap() = true;
    let events = Events::default();
    f.service
        .send_message(&first.id, "First", events.sink())
        .await
        .unwrap();
    let second = f.service.create_chat(None, None).await.unwrap();
    let error = f
        .service
        .send_message(&second.id, "Second", Events::default().sink())
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidInput);
    assert!(f
        .service
        .get_chat(&second.id)
        .await
        .unwrap()
        .messages
        .is_empty());
    assert!(f.service.is_generating(&first.id));
    f.service.stop_generation(&first.id);
    assert!(matches!(
        events.wait_end().await.last(),
        Some(GenerationEvent::Finished { stopped: true, .. })
    ));
}

#[tokio::test]
async fn stopping_keeps_the_partial_answer() {
    let f = fixture();
    let chat = f
        .service
        .create_chat(Some("a/b:Q4_K_M".into()), None)
        .await
        .unwrap();
    f.service.load_model("a/b:Q4_K_M", None).await.unwrap();
    *f.fake.script.hang_after_tokens.lock().unwrap() = true;
    let events = Events::default();
    f.service
        .send_message(&chat.id, "go", events.sink())
        .await
        .unwrap();
    for _ in 0..200 {
        if events
            .0
            .lock()
            .unwrap()
            .iter()
            .any(|e| matches!(e, GenerationEvent::ContentDelta { .. }))
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(f.service.is_generating(&chat.id));
    f.service.stop_generation(&chat.id);
    let seen = events.wait_end().await;
    assert!(matches!(
        seen.last().unwrap(),
        GenerationEvent::Finished { stopped: true, .. }
    ));
    let loaded = f.service.get_chat(&chat.id).await.unwrap();
    let answer = loaded.messages.last().unwrap();
    assert_eq!(answer.status, MessageStatus::Stopped);
    assert!(!answer.content.is_empty());
    for _ in 0..100 {
        if f.fake.script.disconnects.load(Ordering::SeqCst) == 1 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("the request was not cancelled on the server");
}

#[tokio::test]
async fn switching_model_inserts_a_divider_and_unloads_the_previous_model() {
    let f = fixture();
    let chat = f
        .service
        .create_chat(Some("a/b:Q4_K_M".into()), None)
        .await
        .unwrap();
    // Switching in an empty chat does not add a divider.
    assert!(f
        .service
        .set_chat_model(&chat.id, "c/d:Q4_K_M", None)
        .await
        .unwrap()
        .is_none());
    f.service
        .set_chat_model(&chat.id, "a/b:Q4_K_M", None)
        .await
        .unwrap();
    f.service.load_model("a/b:Q4_K_M", None).await.unwrap();
    let events = Events::default();
    f.service
        .send_message(&chat.id, "hi", events.sink())
        .await
        .unwrap();
    events.wait_end().await;

    let divider = f
        .service
        .set_chat_model(&chat.id, "c/d:Q4_K_M", None)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(divider.role, MessageRole::Event);
    assert_eq!(divider.content, "Model D");
    f.service.load_model("c/d:Q4_K_M", None).await.unwrap();
    assert_eq!(
        f.fake.script.alive.load(Ordering::SeqCst),
        1,
        "previous model unloaded"
    );
    assert_eq!(
        f.service.runtime().current_model_id().as_deref(),
        Some("c/d:Q4_K_M")
    );

    let loaded = f.service.get_chat(&chat.id).await.unwrap();
    assert_eq!(loaded.chat.model_id.as_deref(), Some("c/d:Q4_K_M"));
    assert_eq!(loaded.messages.last().unwrap().role, MessageRole::Event);

    // Event messages are never sent to the model.
    let events = Events::default();
    f.service
        .send_message(&chat.id, "again", events.sink())
        .await
        .unwrap();
    events.wait_end().await;
    let body = f
        .fake
        .script
        .requests
        .lock()
        .unwrap()
        .last()
        .unwrap()
        .clone();
    assert!(body["messages"]
        .as_array()
        .unwrap()
        .iter()
        .all(|m| m["role"] != "event"));
}

#[tokio::test]
async fn refuses_to_send_when_the_chat_model_is_not_loaded() {
    let f = fixture();
    let chat = f
        .service
        .create_chat(Some("a/b:Q4_K_M".into()), None)
        .await
        .unwrap();
    let err = f
        .service
        .send_message(&chat.id, "hi", Events::default().sink())
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::ModelLoadFailed);
    assert!(!f.service.is_generating(&chat.id));
    let empty = f
        .service
        .send_message(&chat.id, "   ", Events::default().sink())
        .await
        .unwrap_err();
    assert_eq!(empty.code, ErrorCode::InvalidInput);
}

#[tokio::test]
async fn a_crash_mid_stream_is_reported_and_the_partial_text_kept() {
    let f = fixture();
    let chat = f
        .service
        .create_chat(Some("a/b:Q4_K_M".into()), None)
        .await
        .unwrap();
    f.service.load_model("a/b:Q4_K_M", None).await.unwrap();
    *f.fake.script.hang_after_tokens.lock().unwrap() = true;
    let events = Events::default();
    f.service
        .send_message(&chat.id, "go", events.sink())
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    f.fake.script.crash.notify_waiters();
    let seen = events.wait_end().await;
    let GenerationEvent::Error { error } = seen.last().unwrap() else {
        panic!("expected an error, got {seen:?}");
    };
    assert_eq!(error.code, ErrorCode::RuntimeCrashed);
    let loaded = f.service.get_chat(&chat.id).await.unwrap();
    assert_eq!(loaded.messages.last().unwrap().status, MessageStatus::Error);
    // Reloading recovers.
    *f.fake.script.hang_after_tokens.lock().unwrap() = false;
    f.service.load_model("a/b:Q4_K_M", None).await.unwrap();
    let events = Events::default();
    f.service
        .send_message(&chat.id, "retry", events.sink())
        .await
        .unwrap();
    assert!(matches!(
        events.wait_end().await.last().unwrap(),
        GenerationEvent::Finished { stopped: false, .. }
    ));
}

#[tokio::test]
async fn option_resolution_chain_and_presets() {
    let f = fixture();
    let chat = f
        .service
        .create_chat(Some("a/b:Q4_K_M".into()), None)
        .await
        .unwrap();
    let base = f.service.get_chat(&chat.id).await.unwrap().options;
    assert_eq!(base.preset, Preset::Balanced);

    // Per-model defaults sit between the global preset and the chat override.
    f.service
        .set_model_defaults(
            "a/b:Q4_K_M",
            ModelDefaults {
                generation: OptionsPatch {
                    preset: Some(Preset::Precise),
                    system_prompt: Some("model prompt".into()),
                    ..Default::default()
                },
                load: Some(LoadOptions {
                    context_length: 2048,
                    ..LoadOptions::default()
                }),
            },
        )
        .await
        .unwrap();
    let r = f.service.get_chat(&chat.id).await.unwrap().options;
    assert_eq!((r.preset, r.options.temperature), (Preset::Precise, 0.2));
    assert_eq!(r.options.system_prompt.as_deref(), Some("model prompt"));

    // Patching merges into the saved defaults instead of replacing them.
    let merged = f
        .service
        .patch_model_defaults(
            "a/b:Q4_K_M",
            OptionsPatch {
                max_tokens: Some(99),
                ..Default::default()
            },
            None,
        )
        .await
        .unwrap();
    assert_eq!(
        merged.generation.system_prompt.as_deref(),
        Some("model prompt")
    );
    assert_eq!(merged.generation.max_tokens, Some(99));
    assert_eq!(merged.load.unwrap().context_length, 2048);

    // Chat override wins; presets apply instantly; editing a value goes Custom.
    let r = f
        .service
        .set_chat_options(
            &chat.id,
            OptionsPatch {
                preset: Some(Preset::Creative),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!((r.preset, r.options.top_k), (Preset::Creative, 100));
    assert_eq!(r.options.system_prompt.as_deref(), Some("model prompt"));
    let r = f
        .service
        .set_chat_options(
            &chat.id,
            OptionsPatch {
                temperature: Some(0.3),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(r.preset, Preset::Custom);
    assert_eq!(r.options.top_k, 100);
    let r = f.service.reset_chat_options(&chat.id).await.unwrap();
    assert_eq!(r.preset, Preset::Precise);

    // Saved load options are used when no explicit options are given.
    f.service.load_model("a/b:Q4_K_M", None).await.unwrap();
    assert!(matches!(
        f.service.runtime().state(),
        RuntimeState::Ready { load_options, .. } if load_options.context_length == 2048
    ));
    // Changing the context reloads with the explicit options.
    f.service
        .load_model(
            "a/b:Q4_K_M",
            Some(LoadOptions {
                context_length: 16384,
                ..LoadOptions::default()
            }),
        )
        .await
        .unwrap();
    assert!(matches!(
        f.service.runtime().state(),
        RuntimeState::Ready { load_options, .. } if load_options.context_length == 16384
    ));
    assert_eq!(f.fake.script.alive.load(Ordering::SeqCst), 1);
    let _ = GenerationOptions::default();
}

#[tokio::test]
async fn chats_survive_a_restart_and_empty_chats_are_pruned() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nido.db");
    let chat_id;
    {
        let db = Arc::new(Database::open(&path).unwrap());
        installed_models_repo::upsert(&db, &record("a/b:Q4_K_M", 1)).unwrap();
        let fake = FakeLauncher::default();
        let runtime = Runtime::new(
            Arc::new(fake.clone()),
            RuntimeConfig {
                health_interval: Duration::from_millis(10),
                ..RuntimeConfig::default()
            },
        );
        let settings = Arc::new(SettingsService::new(Arc::clone(&db), dir.path()));
        let service = ChatService::new(
            Arc::clone(&db),
            runtime,
            ModelsService::new(Arc::clone(&db)),
            settings,
            test_providers(&db),
        );
        let chat = service
            .create_chat(Some("a/b:Q4_K_M".into()), None)
            .await
            .unwrap();
        chat_id = chat.id.clone();
        service.load_model("a/b:Q4_K_M", None).await.unwrap();
        let events = Events::default();
        service
            .send_message(&chat.id, "remember me", events.sink())
            .await
            .unwrap();
        events.wait_end().await;
        service
            .set_chat_options(
                &chat.id,
                OptionsPatch {
                    system_prompt: Some("sys".into()),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        // An empty chat that is never used.
        let empty = service.create_chat(None, None).await.unwrap();
        assert!(service
            .list_chats()
            .await
            .unwrap()
            .iter()
            .all(|c| c.id != empty.id));
        service.unload_model().await;
    }
    // "Restart": a new database handle on the same file.
    let db = Arc::new(Database::open(&path).unwrap());
    let runtime = Runtime::new(Arc::new(FakeLauncher::default()), RuntimeConfig::default());
    let settings = Arc::new(SettingsService::new(Arc::clone(&db), dir.path()));
    let service = ChatService::new(
        Arc::clone(&db),
        runtime,
        ModelsService::new(Arc::clone(&db)),
        settings,
        test_providers(&db),
    );
    assert_eq!(service.prune_empty().await.unwrap(), 1);
    let list = service.list_chats().await.unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].title, "remember me");
    let chat = service.get_chat(&chat_id).await.unwrap();
    assert_eq!(chat.messages.len(), 2);
    assert_eq!(chat.messages[1].content, "Hello world");
    assert_eq!(chat.options.options.system_prompt.as_deref(), Some("sys"));

    service.rename_chat(&chat_id, "  Renamed  ").await.unwrap();
    assert_eq!(service.list_chats().await.unwrap()[0].title, "Renamed");
    assert_eq!(
        service.rename_chat(&chat_id, " ").await.unwrap_err().code,
        ErrorCode::InvalidInput
    );
    service.delete_chat(&chat_id).await.unwrap();
    assert!(service.list_chats().await.unwrap().is_empty());
    assert_eq!(
        service.get_chat(&chat_id).await.unwrap_err().code,
        ErrorCode::NotFound
    );
}

#[tokio::test]
async fn new_chats_pick_the_loaded_then_most_recent_model() {
    let f = fixture();
    let first = f.service.create_chat(None, None).await.unwrap();
    assert!(first.model_id.is_some());
    f.service.load_model("c/d:Q4_K_M", None).await.unwrap();
    let chat = f.service.create_chat(None, None).await.unwrap();
    assert_eq!(chat.model_id.as_deref(), Some("c/d:Q4_K_M"));
    assert_eq!(
        f.service
            .create_chat(Some("nope".into()), None)
            .await
            .unwrap_err()
            .code,
        ErrorCode::NotFound
    );
    let _ = &f.db;
}

#[test]
fn titles_are_truncated_to_fifty_characters() {
    assert_eq!(title_from("a\n\n b"), "a b");
    assert_eq!(title_from(&"é".repeat(80)).chars().count(), 50);
}

#[test]
fn long_titles_end_on_a_whole_word_with_an_ellipsis() {
    let title = title_from("Explain how quantization affects model quality on a Mac, in detail");
    assert_eq!(title, "Explain how quantization affects model quality on…");
    assert!(title.chars().count() <= 50);
    assert_eq!(
        title_from("Short question, kept whole"),
        "Short question, kept whole"
    );
    // A trailing comma before the cut is dropped.
    assert_eq!(
        title_from("Compare these two options carefully, then explain why one wins"),
        "Compare these two options carefully, then explain…"
    );
}

async fn chat_with_answer(f: &Fixture, text: &str) -> (String, String) {
    let chat = f
        .service
        .create_chat(Some("a/b:Q4_K_M".into()), None)
        .await
        .unwrap();
    f.service.load_model("a/b:Q4_K_M", None).await.unwrap();
    let events = Events::default();
    let id = f
        .service
        .send_message(&chat.id, text, events.sink())
        .await
        .unwrap();
    events.wait_end().await;
    (chat.id, id)
}

#[tokio::test]
async fn regenerating_replaces_the_answer_with_the_same_history() {
    let f = fixture();
    let (chat_id, old) = chat_with_answer(&f, "Tell me a story").await;
    let events = Events::default();
    let new = f
        .service
        .regenerate(&old, None, None, events.sink())
        .await
        .unwrap();
    events.wait_end().await;
    assert_ne!(new, old);
    let loaded = f.service.get_chat(&chat_id).await.unwrap();
    assert_eq!(loaded.messages.len(), 2, "old answer removed");
    assert_eq!(loaded.messages[1].id, new);
    let body = f
        .fake
        .script
        .requests
        .lock()
        .unwrap()
        .last()
        .unwrap()
        .clone();
    let sent = body["messages"].as_array().unwrap();
    assert_eq!(sent.len(), 1, "only the user message is sent again");
    assert_eq!(sent[0]["content"], "Tell me a story");
    // Users' messages cannot be regenerated.
    let user = loaded.messages[0].id.clone();
    assert!(f
        .service
        .regenerate(&user, None, None, Events::default().sink())
        .await
        .is_err());
}

#[tokio::test]
async fn regenerating_with_another_model_switches_the_chat() {
    let f = fixture();
    let (chat_id, old) = chat_with_answer(&f, "hi").await;
    // The other model must be loaded first.
    let early = f
        .service
        .regenerate(
            &old,
            Some("c/d:Q4_K_M".into()),
            None,
            Events::default().sink(),
        )
        .await;
    assert!(early.is_err());
    assert_eq!(
        f.service.get_chat(&chat_id).await.unwrap().messages.len(),
        2,
        "nothing is deleted when the model is not ready"
    );
    f.service.load_model("c/d:Q4_K_M", None).await.unwrap();
    let events = Events::default();
    let new = f
        .service
        .regenerate(&old, Some("c/d:Q4_K_M".into()), None, events.sink())
        .await
        .unwrap();
    events.wait_end().await;
    let loaded = f.service.get_chat(&chat_id).await.unwrap();
    assert_eq!(loaded.chat.model_id.as_deref(), Some("c/d:Q4_K_M"));
    let roles: Vec<_> = loaded.messages.iter().map(|m| m.role).collect();
    assert_eq!(
        roles,
        [
            MessageRole::User,
            MessageRole::Event,
            MessageRole::Assistant
        ]
    );
    assert_eq!(loaded.messages[2].id, new);
    assert_eq!(loaded.messages[2].model_id.as_deref(), Some("c/d:Q4_K_M"));
}

#[tokio::test]
async fn exports_markdown_and_searches_messages() {
    let f = fixture();
    let (chat_id, _) = chat_with_answer(&f, "Explain Rust lifetimes").await;
    let md = f.service.export_chat_markdown(&chat_id).await.unwrap();
    assert!(md.starts_with("# Explain Rust lifetimes\n"));
    assert!(md.contains("## You\n\nExplain Rust lifetimes"));
    assert!(md.contains("## Assistant (B)"), "{md}");

    let hits = f.service.search_chats("LIFETIMES").await.unwrap();
    assert_eq!(hits.len(), 2, "title and the user message");
    assert!(hits[0].message_id.is_none());
    assert!(hits[1].message_id.is_some());
    assert!(hits[1].snippet.contains("lifetimes"));
    assert!(f.service.search_chats("   ").await.unwrap().is_empty());
    assert!(f.service.search_chats("100%_").await.unwrap().is_empty());
    assert!(f.service.search_chats("zebra").await.unwrap().is_empty());
}

#[tokio::test]
async fn a_negative_seed_clears_an_inherited_seed() {
    let f = fixture();
    let chat = f
        .service
        .create_chat(Some("a/b:Q4_K_M".into()), None)
        .await
        .unwrap();
    f.service
        .patch_model_defaults(
            "a/b:Q4_K_M",
            OptionsPatch {
                seed: Some(7),
                ..Default::default()
            },
            None,
        )
        .await
        .unwrap();
    let inherited = f.service.get_chat(&chat.id).await.unwrap().options;
    assert_eq!(inherited.options.seed, Some(7));
    let cleared = f
        .service
        .set_chat_options(
            &chat.id,
            OptionsPatch {
                seed: Some(-1),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(cleared.options.seed, None);
    assert_eq!(
        f.service
            .get_chat(&chat.id)
            .await
            .unwrap()
            .options
            .options
            .seed,
        None
    );
}

// ---- External providers -------------------------------------------------------------------

use crate::provider::{NewProvider, ProviderKind};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const OLLAMA_STREAM: &str = include_str!("../../tests/fixtures/ollama_chat_stream_docs_shape.sse");

/// A one-connection HTTP server that streams `events` (one per `pause`) and records the request
/// body and whether the client hung up before the end.
struct FakeStreamServer {
    url: String,
    body: Arc<Mutex<Option<serde_json::Value>>>,
    hung_up: Arc<std::sync::atomic::AtomicBool>,
}

async fn fake_stream_server(events: Vec<String>, pause: Duration) -> FakeStreamServer {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let body = Arc::new(Mutex::new(None));
    let hung_up = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (b, h) = (Arc::clone(&body), Arc::clone(&hung_up));
    tokio::spawn(async move {
        let (mut sock, _) = listener.accept().await.unwrap();
        let mut buf = Vec::new();
        let mut tmp = [0u8; 4096];
        let header_end = loop {
            let n = sock.read(&mut tmp).await.unwrap();
            buf.extend_from_slice(&tmp[..n]);
            if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                break i + 4;
            }
        };
        let head = String::from_utf8_lossy(&buf[..header_end]).to_ascii_lowercase();
        let len: usize = head
            .lines()
            .find_map(|l| l.strip_prefix("content-length:"))
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(0);
        while buf.len() < header_end + len {
            let n = sock.read(&mut tmp).await.unwrap();
            buf.extend_from_slice(&tmp[..n]);
        }
        *b.lock().unwrap() = serde_json::from_slice(&buf[header_end..header_end + len]).ok();
        sock.write_all(
            b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\n\r\n",
        )
        .await
        .unwrap();
        for ev in events {
            let chunk = format!("{:x}\r\n{ev}\r\n", ev.len());
            if sock.write_all(chunk.as_bytes()).await.is_err() {
                h.store(true, Ordering::SeqCst);
                return;
            }
            tokio::time::sleep(pause).await;
        }
        let _ = sock.write_all(b"0\r\n\r\n").await;
    });
    FakeStreamServer { url, body, hung_up }
}

fn sse_events(raw: &str) -> Vec<String> {
    raw.split("\n\n")
        .filter(|e| !e.trim().is_empty())
        .map(|e| format!("{e}\n\n"))
        .collect()
}

async fn add_ollama(f: &Fixture, url: &str) -> String {
    f.service
        .inner
        .providers
        .add(NewProvider {
            kind: ProviderKind::Ollama,
            name: None,
            base_url: Some(url.into()),
            api_key: None,
            enabled: None,
        })
        .await
        .unwrap()
        .id
}

#[tokio::test]
async fn a_chat_on_an_external_provider_streams_and_remembers_provider_and_model() {
    let f = fixture();
    let server = fake_stream_server(sse_events(OLLAMA_STREAM), Duration::from_millis(1)).await;
    let provider = add_ollama(&f, &server.url).await;
    let chat = f
        .service
        .create_chat(Some("qwen3:0.6b".into()), Some(provider.clone()))
        .await
        .unwrap();
    assert_eq!(chat.provider_id.as_deref(), Some(provider.as_str()));
    // No Nido model is loaded: external chats do not need one.
    let events = Events::default();
    f.service
        .send_message(&chat.id, "hi", events.sink())
        .await
        .unwrap();
    let seen = events.wait_end().await;
    assert!(seen.contains(&GenerationEvent::ReasoningDelta {
        text: "Okay".into()
    }));
    let GenerationEvent::Finished {
        token_count,
        prompt_token_count,
        generated_token_count,
        stopped,
        ..
    } = seen.last().unwrap().clone()
    else {
        panic!("not finished: {seen:?}");
    };
    assert!(!stopped);
    assert_eq!(token_count, Some(9), "usage.completion_tokens is used");
    assert_eq!(prompt_token_count, Some(12));
    assert_eq!(generated_token_count, Some(9));

    let loaded = f.service.get_chat(&chat.id).await.unwrap();
    assert_eq!(loaded.chat.provider_id.as_deref(), Some(provider.as_str()));
    let answer = &loaded.messages[1];
    assert_eq!(answer.content, "Hello there!");
    assert_eq!(answer.prompt_token_count, Some(12));
    assert_eq!(answer.generated_token_count, Some(9));
    assert_eq!(answer.reasoning.as_deref(), Some("Okay, greet."));
    assert_eq!(answer.model_id.as_deref(), Some("qwen3:0.6b"));
    let body = server.body.lock().unwrap().clone().unwrap();
    assert_eq!(body["model"], "qwen3:0.6b");
    assert_eq!(body["stream"], true);
    assert_eq!(body["stream_options"]["include_usage"], true);
    assert!(body.get("chat_template_kwargs").is_none());
    assert_eq!(
        f.fake.script.requests.lock().unwrap().len(),
        0,
        "Nido's runtime was not used"
    );
}

#[tokio::test]
async fn stopping_an_external_generation_closes_the_http_stream() {
    let f = fixture();
    let many: Vec<String> = (0..200)
        .map(|i| {
            format!(
                "data: {{\"choices\":[{{\"index\":0,\"delta\":{{\"content\":\"w{i} \"}},\"finish_reason\":null}}]}}\n\n"
            )
        })
        .collect();
    let server = fake_stream_server(many, Duration::from_millis(20)).await;
    let provider = add_ollama(&f, &server.url).await;
    let chat = f
        .service
        .create_chat(Some("m".into()), Some(provider))
        .await
        .unwrap();
    let events = Events::default();
    f.service
        .send_message(&chat.id, "go", events.sink())
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(150)).await;
    f.service.stop_generation(&chat.id);
    let seen = events.wait_end().await;
    assert!(matches!(
        seen.last().unwrap(),
        GenerationEvent::Finished { stopped: true, .. }
    ));
    for _ in 0..100 {
        if server.hung_up.load(Ordering::SeqCst) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(
        server.hung_up.load(Ordering::SeqCst),
        "the connection was closed"
    );
    let loaded = f.service.get_chat(&chat.id).await.unwrap();
    assert_eq!(loaded.messages[1].status, MessageStatus::Stopped);
    assert!(
        !loaded.messages[1].content.is_empty(),
        "partial answer kept"
    );
}

#[tokio::test]
async fn switching_provider_adds_a_divider_like_switching_model() {
    let f = fixture();
    let provider = add_ollama(&f, "http://127.0.0.1:9").await;
    let chat = f
        .service
        .create_chat(Some("a/b:Q4_K_M".into()), None)
        .await
        .unwrap();
    // Nothing to divide yet: no history.
    assert!(f
        .service
        .set_chat_model(&chat.id, "llama3.2:3b", Some(provider.clone()))
        .await
        .unwrap()
        .is_none());
    f.service
        .set_chat_model(&chat.id, "a/b:Q4_K_M", None)
        .await
        .unwrap();
    f.service.load_model("a/b:Q4_K_M", None).await.unwrap();
    let events = Events::default();
    f.service
        .send_message(&chat.id, "hello", events.sink())
        .await
        .unwrap();
    events.wait_end().await;
    let divider = f
        .service
        .set_chat_model(&chat.id, "llama3.2:3b", Some(provider.clone()))
        .await
        .unwrap()
        .expect("divider");
    assert_eq!(divider.role, MessageRole::Event);
    assert_eq!(divider.content, "Ollama \u{b7} llama3.2:3b");
    // Same provider and model again: no new divider.
    assert!(f
        .service
        .set_chat_model(&chat.id, "llama3.2:3b", Some(provider))
        .await
        .unwrap()
        .is_none());
    // Back to Nido with the same model name is a change of provider.
    assert!(f
        .service
        .set_chat_model(&chat.id, "a/b:Q4_K_M", None)
        .await
        .unwrap()
        .is_some());
}

#[tokio::test]
async fn an_unreachable_provider_fails_the_generation_with_a_clear_code() {
    let f = fixture();
    let port = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let provider = add_ollama(&f, &format!("http://127.0.0.1:{port}")).await;
    let chat = f
        .service
        .create_chat(Some("m".into()), Some(provider))
        .await
        .unwrap();
    let events = Events::default();
    f.service
        .send_message(&chat.id, "hi", events.sink())
        .await
        .unwrap();
    let seen = events.wait_end().await;
    let GenerationEvent::Error { error } = seen.last().unwrap() else {
        panic!("expected an error: {seen:?}");
    };
    assert_eq!(error.code, crate::error::ErrorCode::ProviderUnreachable);
}

#[tokio::test]
async fn local_images_are_rejected_without_vision_then_stored_and_replayed_with_vision() {
    const IMAGE: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+aLpQAAAAASUVORK5CYII=";
    let f = fixture();
    let model = "a/b:Q4_K_M";
    let chat = f
        .service
        .create_chat(Some(model.into()), None)
        .await
        .unwrap();
    f.service.load_model(model, None).await.unwrap();
    let error = f
        .service
        .send_message_with_images(&chat.id, "", vec![IMAGE.into()], Events::default().sink())
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::VisionUnavailable);
    assert!(f
        .service
        .get_chat(&chat.id)
        .await
        .unwrap()
        .messages
        .is_empty());
    assert!(f.fake.script.requests.lock().unwrap().is_empty());

    f.fake.script.vision.store(true, Ordering::SeqCst);
    let events = Events::default();
    let answer = f
        .service
        .send_message_with_images(&chat.id, "", vec![IMAGE.into()], events.sink())
        .await
        .unwrap();
    events.wait_end().await;
    let loaded = f.service.get_chat(&chat.id).await.unwrap();
    assert_eq!(loaded.chat.title, "Image chat");
    assert_eq!(loaded.messages[0].images, Some(vec![IMAGE.into()]));

    f.fake.script.vision.store(false, Ordering::SeqCst);
    let error = f
        .service
        .regenerate(&answer, None, None, Events::default().sink())
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::VisionUnavailable);
    assert_eq!(
        f.service.get_chat(&chat.id).await.unwrap().messages[1].id,
        answer
    );

    f.fake.script.vision.store(true, Ordering::SeqCst);
    let events = Events::default();
    f.service
        .send_message(&chat.id, "What color is it?", events.sink())
        .await
        .unwrap();
    events.wait_end().await;
    let requests = f.fake.script.requests.lock().unwrap();
    for request in requests.iter() {
        let content = &request["messages"][0]["content"];
        assert_eq!(
            content,
            &serde_json::json!([{"type":"image_url", "image_url":{"url":IMAGE}}])
        );
    }
    assert_eq!(requests[1]["messages"][2]["content"], "What color is it?");
}

#[tokio::test]
async fn deleting_a_generating_chat_ends_quietly() {
    let f = fixture();
    let chat = f
        .service
        .create_chat(Some("a/b:Q4_K_M".into()), None)
        .await
        .unwrap();
    f.service.load_model("a/b:Q4_K_M", None).await.unwrap();
    *f.fake.script.hang_after_tokens.lock().unwrap() = true;
    let events = Events::default();
    f.service
        .send_message(&chat.id, "go", events.sink())
        .await
        .unwrap();
    for _ in 0..200 {
        if events
            .0
            .lock()
            .unwrap()
            .iter()
            .any(|e| matches!(e, GenerationEvent::ContentDelta { .. }))
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    f.service.delete_chat(&chat.id).await.unwrap();
    let seen = events.wait_end().await;
    assert!(!seen
        .iter()
        .any(|e| matches!(e, GenerationEvent::Error { .. })));
    assert!(!f.service.is_generating(&chat.id));
    assert!(f.service.get_chat(&chat.id).await.is_err());
}

fn user_with_images(text: &str, images: Vec<String>) -> Message {
    Message {
        id: uuid_v7(),
        chat_id: "c".into(),
        role: MessageRole::User,
        content: text.into(),
        images: Some(images),
        documents: None,
        reasoning: None,
        model_id: None,
        options_snapshot: None,
        tokens_per_second: None,
        token_count: None,
        prompt_token_count: None,
        generated_token_count: None,
        status: MessageStatus::Complete,
        created_at: 0,
        reasoning_ms: None,
    }
}

#[test]
fn history_images_are_capped_newest_first_and_revalidated() {
    const PNG: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+aLpQAAAAASUVORK5CYII=";
    let history: Vec<Message> = (0..5)
        .map(|i| user_with_images(&format!("m{i}"), vec![PNG.to_string(); 3]))
        .collect();
    let sent = super::history_messages(&history);
    let kept: usize = sent
        .iter()
        .map(|m| m.images.as_ref().map_or(0, Vec::len))
        .sum();
    assert_eq!(kept, 8, "at most 8 images are replayed");
    assert!(
        sent[4].images.as_ref().unwrap().len() == 3,
        "newest message keeps its images"
    );
    assert!(sent[0].images.is_none());
    assert!(sent[0].content.contains("omitted"));

    let bad = vec![user_with_images(
        "hi",
        vec![
            "data:image/svg+xml;base64,PHN2Zz4=".into(),
            "data:image/png;base64,not base64!".into(),
            PNG.into(),
        ],
    )];
    let sent = super::history_messages(&bad);
    assert_eq!(sent[0].images.as_ref().unwrap().len(), 1);
    assert!(sent[0].content.starts_with("[2 earlier image(s) omitted]"));
}

#[tokio::test]
async fn document_context_is_retrieved_again_and_stays_with_nido() {
    let f = fixture();
    let provider = add_ollama(&f, "http://127.0.0.1:9").await;
    let chat = f.service.create_chat(None, None).await.unwrap();
    let model = chat.model_id.as_deref().unwrap();
    f.service.load_model(model, None).await.unwrap();
    let documents = vec![ChatDocument {
        name: "reference.pdf".into(),
        sections: vec![
            DocumentSection {
                page: Some(1),
                text: "Introduction. ".repeat(600),
            },
            DocumentSection {
                page: Some(2),
                text: "The replacement filter requires recalibration.".into(),
            },
        ],
    }];
    let events = Events::default();
    let answer = f
        .service
        .send_message_with_attachments(&chat.id, "", Vec::new(), documents.clone(), events.sink())
        .await
        .unwrap();
    events.wait_end().await;
    let stored = f.service.get_chat(&chat.id).await.unwrap();
    assert_eq!(stored.messages[0].documents.as_ref(), Some(&documents));
    assert!(stored.messages[0].content.is_empty());

    assert_eq!(
        f.service
            .set_chat_model(&chat.id, "external", Some(provider.clone()))
            .await
            .unwrap_err()
            .code,
        ErrorCode::DocumentsLocalOnly
    );
    assert_eq!(
        f.service
            .regenerate(
                &answer,
                Some("external".into()),
                Some(provider),
                events.sink()
            )
            .await
            .unwrap_err()
            .code,
        ErrorCode::DocumentsLocalOnly
    );
    assert_eq!(f.service.get_chat(&chat.id).await.unwrap(), stored);

    let events = Events::default();
    let answer = f
        .service
        .send_message(&chat.id, "What requires recalibration?", events.sink())
        .await
        .unwrap();
    events.wait_end().await;
    let events = Events::default();
    f.service
        .regenerate(&answer, None, None, events.sink())
        .await
        .unwrap();
    events.wait_end().await;
    let stored = f.service.get_chat(&chat.id).await.unwrap();
    let sources = stored.messages.last().unwrap().documents.as_ref().unwrap();
    assert_eq!(sources[0].name, "reference.pdf");
    assert_eq!(sources[0].sections[0].page, Some(2));
    let requests = f.fake.script.requests.lock().unwrap();
    assert!(requests[0]["messages"][0]["content"]
        .as_str()
        .unwrap()
        .contains("Summarize the attached documents."));
    for request in &requests[1..] {
        assert_eq!(
            request["messages"][0]["content"],
            "Summarize the attached documents."
        );
        let content = request["messages"][2]["content"].as_str().unwrap();
        assert!(content.contains("[reference.pdf, p. 2]\nThe replacement filter"));
        assert!(content.find("p. 2") < content.find("p. 1"));
    }
}

fn folder_with_notes() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("maintenance")).unwrap();
    std::fs::write(
        dir.path().join("maintenance/pump.md"),
        "The pump needs fresh oil every week.",
    )
    .unwrap();
    std::fs::write(dir.path().join("recipes.txt"), "Lemon cake with sugar.").unwrap();
    dir
}

#[tokio::test]
async fn folder_files_reach_the_prompt_as_cited_sources() {
    let f = fixture();
    let folder = folder_with_notes();
    let chat = f
        .service
        .create_chat(Some("a/b:Q4_K_M".into()), None)
        .await
        .unwrap();
    let summary = f
        .service
        .set_chat_folder(&chat.id, Some(folder.path().to_string_lossy().into_owned()))
        .await
        .unwrap()
        .unwrap();
    assert_eq!((summary.files, summary.skipped), (2, 0));
    assert_eq!(
        f.service.chat_folder_summary(&chat.id).await.unwrap(),
        Some(summary)
    );
    f.service.load_model("a/b:Q4_K_M", None).await.unwrap();
    let events = Events::default();
    f.service
        .send_message(&chat.id, "How often does the pump need oil?", events.sink())
        .await
        .unwrap();
    events.wait_end().await;

    let body = f.fake.script.requests.lock().unwrap()[0].clone();
    let content = body["messages"][0]["content"].as_str().unwrap();
    let source = std::path::Path::new("maintenance").join("pump.md");
    assert!(content.contains(&format!(
        "[{}]\nThe pump needs fresh oil every week.",
        source.display()
    )));
    assert!(!content.contains("Lemon cake"), "unrelated files stay out");
    assert!(content.ends_with("How often does the pump need oil?"));
    let stored = f.service.get_chat(&chat.id).await.unwrap();
    assert_eq!(
        stored.chat.context_folder.as_deref(),
        folder.path().to_str()
    );
    let sources = stored.messages.last().unwrap().documents.as_ref().unwrap();
    assert_eq!(std::path::Path::new(&sources[0].name), source.as_path());
}

#[tokio::test]
async fn folder_chats_stay_on_nido_and_can_be_detached() {
    let f = fixture();
    let folder = folder_with_notes();
    let provider = add_ollama(&f, "http://127.0.0.1:9").await;
    let chat = f
        .service
        .create_chat(Some("a/b:Q4_K_M".into()), None)
        .await
        .unwrap();
    f.service
        .set_chat_folder(&chat.id, Some(folder.path().to_string_lossy().into_owned()))
        .await
        .unwrap();
    assert_eq!(
        f.service
            .set_chat_model(&chat.id, "external", Some(provider.clone()))
            .await
            .unwrap_err()
            .code,
        ErrorCode::DocumentsLocalOnly
    );
    assert_eq!(
        f.service.set_chat_folder(&chat.id, None).await.unwrap(),
        None
    );
    assert_eq!(f.service.chat_folder_summary(&chat.id).await.unwrap(), None);
    f.service
        .set_chat_model(&chat.id, "external", Some(provider))
        .await
        .unwrap();
    assert_eq!(
        f.service
            .set_chat_folder(&chat.id, Some(folder.path().to_string_lossy().into_owned()))
            .await
            .unwrap_err()
            .code,
        ErrorCode::DocumentsLocalOnly
    );
}

#[tokio::test]
async fn a_missing_folder_fails_the_turn_without_storing_the_message() {
    let f = fixture();
    let folder = folder_with_notes();
    let chat = f
        .service
        .create_chat(Some("a/b:Q4_K_M".into()), None)
        .await
        .unwrap();
    f.service
        .set_chat_folder(&chat.id, Some(folder.path().to_string_lossy().into_owned()))
        .await
        .unwrap();
    drop(folder);
    f.service.load_model("a/b:Q4_K_M", None).await.unwrap();
    let events = Events::default();
    let error = f
        .service
        .send_message(&chat.id, "Any news?", events.sink())
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::FolderUnavailable);
    assert!(f
        .service
        .get_chat(&chat.id)
        .await
        .unwrap()
        .messages
        .is_empty());
    assert!(f.fake.script.requests.lock().unwrap().is_empty());
}

fn gpu_offload_fixture(topology: Option<MemoryTopology>) -> Fixture {
    use crate::hardware::{HardwareDetector, HardwareError, HardwareProfile, HardwareService};
    struct Detector(MemoryTopology);
    impl HardwareDetector for Detector {
        fn detect(&self) -> Result<HardwareProfile, HardwareError> {
            Ok(HardwareProfile {
                memory_topology: self.0.clone(),
                machine_name: String::new(),
                model_identifier: String::new(),
                chip_name: String::new(),
                cpu_performance_cores: 4,
                cpu_efficiency_cores: 0,
                gpu_devices: vec![],
                gpu_cores: None,
                memory_bandwidth_gbps: None,
                system_memory_bandwidth_gbps: None,
                os_name: String::new(),
                os_version: String::new(),
            })
        }
    }
    let db = Arc::new(Database::open_in_memory().unwrap());
    let mut model = record("a/b:Q4_K_M", 1);
    model.total_bytes = 8 << 30;
    model.metadata.block_count = 32;
    installed_models_repo::upsert(&db, &model).unwrap();
    let fake = FakeLauncher::default();
    let runtime = Runtime::new(Arc::new(fake.clone()), RuntimeConfig::default());
    let service = ChatService::new_with_hardware(
        Arc::clone(&db),
        runtime,
        ModelsService::new(Arc::clone(&db)),
        Arc::new(SettingsService::new(
            Arc::clone(&db),
            std::path::Path::new("/data"),
        )),
        test_providers(&db),
        topology.map(|topology| Arc::new(HardwareService::new(Arc::new(Detector(topology))))),
    );
    Fixture { service, fake, db }
}

#[tokio::test]
async fn automatic_gpu_offload_reaches_launcher_and_explicit_values_win() {
    let Fixture { service, fake, .. } = gpu_offload_fixture(Some(MemoryTopology::Discrete {
        ram_bytes: 32 << 30,
        vram_bytes: 5 << 30,
    }));
    for value in [GpuLayers::Auto, GpuLayers::Count(7), GpuLayers::All] {
        service
            .load_model(
                "a/b:Q4_K_M",
                Some(LoadOptions {
                    gpu_layers: value,
                    ..Default::default()
                }),
            )
            .await
            .unwrap();
        if value == GpuLayers::Auto {
            assert!(
                matches!(service.runtime().state(), RuntimeState::Ready { load_options, .. } if load_options.gpu_layers == GpuLayers::Auto)
            );
        }
    }
    let launches = fake.script.launches.lock().unwrap();
    assert!(matches!(launches[0].load_options.gpu_layers, GpuLayers::Count(n) if n > 0 && n < 32));
    assert_eq!(launches[1].load_options.gpu_layers, GpuLayers::Count(7));
    assert_eq!(launches[2].load_options.gpu_layers, GpuLayers::All);
}

#[tokio::test]
async fn auto_offload_uses_all_for_full_fit_and_preserves_auto_without_vram_or_hardware() {
    let cases = [
        (
            Some(MemoryTopology::Discrete {
                ram_bytes: 32 << 30,
                vram_bytes: 32 << 30,
            }),
            GpuLayers::All,
            "all",
        ),
        (
            Some(MemoryTopology::Unified {
                total_bytes: 32 << 30,
                usable_bytes: 24 << 30,
            }),
            GpuLayers::All,
            "all",
        ),
        (
            Some(MemoryTopology::Discrete {
                ram_bytes: 32 << 30,
                vram_bytes: 0,
            }),
            GpuLayers::Auto,
            "auto",
        ),
        (None, GpuLayers::Auto, "auto"),
    ];
    for (topology, expected, arg) in cases {
        let Fixture { service, fake, .. } = gpu_offload_fixture(topology.clone());
        service.load_model("a/b:Q4_K_M", None).await.unwrap();
        let launches = fake.script.launches.lock().unwrap();
        let options = &launches[0].load_options;
        assert_eq!(options.gpu_layers, expected, "{topology:?}");
        assert!(options
            .to_args(None)
            .windows(2)
            .any(|pair| pair == ["-ngl", arg]));
    }
}
