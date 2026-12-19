//! End-to-end check of the runtime against a REAL llama-server and real GGUF models.
//!
//! Ignored by default. Run with:
//!
//! ```text
//! NIDO_LLAMA_SERVER=src-tauri/binaries/llama-server-aarch64-apple-darwin \
//! NIDO_TEST_MODEL_A=/path/qwen2.5-0.5b-instruct-q4_k_m.gguf \
//! NIDO_TEST_MODEL_B=/path/Qwen3-0.6B-Q8_0.gguf \
//! cargo test -p nido-core --test real_runtime -- --ignored --nocapture
//! ```

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use nido_core::chats::{ChatService, GenerationEvent, GenerationSink, MessageRole, MessageStatus};
use nido_core::error::ErrorCode;
use nido_core::estimate::Quant;
use nido_core::gguf::GgufMetadata;
use nido_core::models::{InstalledFile, InstalledRecord, ModelsService};
use nido_core::options::{LoadOptions, OptionsPatch};
use nido_core::runtime::{ProcessLauncher, Runtime, RuntimeConfig, RuntimeState};
use nido_core::settings::SettingsService;
use nido_core::storage::{installed_models_repo, Database};

fn env_path(name: &str) -> PathBuf {
    PathBuf::from(std::env::var(name).unwrap_or_else(|_| panic!("{name} must be set")))
}

fn record(id: &str, path: &PathBuf, name: &str) -> InstalledRecord {
    let size = std::fs::metadata(path).unwrap().len();
    InstalledRecord {
        id: id.into(),
        repo_id: id.split(':').next().unwrap().into(),
        quant: Quant::new("Q4_K_M"),
        display_name: name.into(),
        files: vec![InstalledFile {
            path: path.to_string_lossy().into_owned(),
            size,
            sha256: None,
        }],
        total_bytes: size,
        metadata: GgufMetadata {
            architecture: "qwen2".into(),
            name: None,
            size_label: None,
            file_type: None,
            context_length: Some(32768),
            block_count: 24,
            embedding_length: 896,
            head_count: 14,
            head_count_kv: 2,
            key_length: None,
            value_length: None,
            sliding_window: None,
            has_chat_template: true,
        },
        available: true,
        installed_at: 1,
        last_used_at: None,
        source: nido_core::models::ModelSource::Nido,
    }
}

#[derive(Clone, Default)]
struct Events(Arc<Mutex<Vec<GenerationEvent>>>);

impl Events {
    fn sink(&self) -> GenerationSink {
        let events = Arc::clone(&self.0);
        Arc::new(move |e| events.lock().unwrap().push(e))
    }

    fn snapshot(&self) -> Vec<GenerationEvent> {
        self.0.lock().unwrap().clone()
    }

    async fn wait_end(&self) -> Vec<GenerationEvent> {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(120) {
            let seen = self.snapshot();
            if seen.iter().any(|e| {
                matches!(
                    e,
                    GenerationEvent::Finished { .. } | GenerationEvent::Error { .. }
                )
            }) {
                return seen;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("generation never ended");
    }
}

fn text_of(events: &[GenerationEvent], reasoning: bool) -> String {
    events
        .iter()
        .filter_map(|e| match (e, reasoning) {
            (GenerationEvent::ContentDelta { text }, false) => Some(text.as_str()),
            (GenerationEvent::ReasoningDelta { text }, true) => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

fn process_alive(pid: u32) -> bool {
    std::process::Command::new("/bin/ps")
        .args(["-p", &pid.to_string()])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

#[tokio::test]
#[ignore = "needs a built llama-server and GGUF models (see module docs)"]
async fn real_llama_server_end_to_end() {
    let sidecar = env_path("NIDO_LLAMA_SERVER");
    let (a_path, b_path) = (env_path("NIDO_TEST_MODEL_A"), env_path("NIDO_TEST_MODEL_B"));
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("nido.db");
    let pid_file = dir.path().join("llama-server.pid");
    let (a, b) = ("qwen/a:Q4_K_M", "qwen/b:Q4_K_M");

    let build = |db: Arc<Database>| {
        let launcher =
            ProcessLauncher::new(sidecar.clone(), nido_core::hardware::performance_cores())
                .with_pid_file(pid_file.clone());
        let runtime = Runtime::new(Arc::new(launcher), RuntimeConfig::default());
        let settings = Arc::new(SettingsService::new(Arc::clone(&db), dir.path()));
        let providers = nido_core::provider::ProviderService::new(
            Arc::clone(&db),
            Arc::new(nido_core::secrets::MemoryProviderSecrets::default()),
        );
        ChatService::new(
            Arc::clone(&db),
            runtime,
            ModelsService::new(db),
            settings,
            providers,
        )
    };
    let db = Arc::new(Database::open(&db_path).unwrap());
    installed_models_repo::upsert(&db, &record(a, &a_path, "Qwen2.5 0.5B")).unwrap();
    installed_models_repo::upsert(&db, &record(b, &b_path, "Qwen3 0.6B")).unwrap();
    let service = build(Arc::clone(&db));
    let runtime = service.runtime().clone();

    // 1. Load.
    let t = Instant::now();
    let chat = service.create_chat(Some(a.into()), None).await.unwrap();
    service
        .load_model(
            a,
            Some(LoadOptions {
                context_length: 4096,
                ..LoadOptions::default()
            }),
        )
        .await
        .unwrap();
    println!(
        "[load] {a} ready in {:?}: {:?}",
        t.elapsed(),
        runtime.state()
    );
    let pid_a = runtime.server_pid().expect("a real process");
    assert!(pid_file.exists(), "PID file written");
    assert_eq!(
        std::fs::read_to_string(&pid_file).unwrap().trim(),
        pid_a.to_string()
    );

    // 2. Stream a completion.
    let events = Events::default();
    service
        .send_message(&chat.id, "Say hello in five words.", events.sink())
        .await
        .unwrap();
    let seen = events.wait_end().await;
    let answer = text_of(&seen, false);
    println!(
        "[stream] {} events, answer = {answer:?}, end = {:?}",
        seen.len(),
        seen.last().unwrap()
    );
    assert!(!answer.is_empty());
    assert!(matches!(
        seen.last().unwrap(),
        GenerationEvent::Finished {
            stopped: false,
            tokens_per_second: Some(_),
            token_count: Some(_),
            prompt_token_count: Some(_),
            generated_token_count: Some(_)
        }
    ));

    // 3. Stop mid-stream.
    let events = Events::default();
    service
        .send_message(
            &chat.id,
            "Write a very long story about a dragon, at least 800 words.",
            events.sink(),
        )
        .await
        .unwrap();
    // A small model can finish a short answer before a fixed character threshold.
    tokio::time::timeout(Duration::from_secs(30), async {
        while text_of(&events.snapshot(), false).is_empty() {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    })
    .await
    .expect("first generated text before stopping");
    service.stop_generation(&chat.id);
    let seen = events.wait_end().await;
    let partial = text_of(&seen, false);
    println!(
        "[stop] stopped after {} chars, end = {:?}",
        partial.chars().count(),
        seen.last().unwrap()
    );
    assert!(matches!(
        seen.last().unwrap(),
        GenerationEvent::Finished { stopped: true, .. }
    ));
    let loaded = service.get_chat(&chat.id).await.unwrap();
    let last = loaded.messages.last().unwrap();
    assert_eq!(last.status, MessageStatus::Stopped);
    assert_eq!(last.content, partial);
    // The server is still usable after a stop.
    let events = Events::default();
    service
        .send_message(&chat.id, "Reply with the single word OK.", events.sink())
        .await
        .unwrap();
    assert!(matches!(
        events.wait_end().await.last().unwrap(),
        GenerationEvent::Finished { stopped: false, .. }
    ));

    // 4. Switch model mid-chat: divider, previous server gone.
    let divider = service
        .set_chat_model(&chat.id, b, None)
        .await
        .unwrap()
        .expect("divider");
    assert_eq!(
        (divider.role, divider.content.as_str()),
        (MessageRole::Event, "Qwen3 0.6B")
    );
    service
        .load_model(
            b,
            Some(LoadOptions {
                context_length: 4096,
                ..LoadOptions::default()
            }),
        )
        .await
        .unwrap();
    let pid_b = runtime.server_pid().unwrap();
    println!(
        "[switch] pid {pid_a} -> {pid_b}, previous alive: {}",
        process_alive(pid_a)
    );
    assert_ne!(pid_a, pid_b);
    assert!(
        !process_alive(pid_a),
        "previous model's server must be unloaded"
    );

    // 5. Thinking toggle on a reasoning model: reasoning_content is parsed.
    service
        .set_chat_options(
            &chat.id,
            OptionsPatch {
                thinking: Some(true),
                max_tokens: Some(200),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    let events = Events::default();
    service
        .send_message(&chat.id, "What is 17 + 25?", events.sink())
        .await
        .unwrap();
    let seen = events.wait_end().await;
    let (think, answer) = (text_of(&seen, true), text_of(&seen, false));
    println!(
        "[thinking on] reasoning chars = {}, answer = {answer:?}",
        think.chars().count()
    );
    assert!(!think.is_empty(), "reasoning_content deltas expected");
    service
        .set_chat_options(
            &chat.id,
            OptionsPatch {
                thinking: Some(false),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    let events = Events::default();
    service
        .send_message(&chat.id, "What is 17 + 25?", events.sink())
        .await
        .unwrap();
    let seen = events.wait_end().await;
    println!(
        "[thinking off] reasoning chars = {}, answer = {:?}",
        text_of(&seen, true).chars().count(),
        text_of(&seen, false)
    );
    assert!(text_of(&seen, true).is_empty());

    // 6. Change the context length and reload.
    service
        .load_model(
            b,
            Some(LoadOptions {
                context_length: 2048,
                ..LoadOptions::default()
            }),
        )
        .await
        .unwrap();
    let log = runtime.stderr_tail(200);
    let ctx_line = log
        .lines()
        .find(|l| l.contains("n_ctx_slot"))
        .unwrap_or("<no n_ctx line>")
        .to_string();
    println!(
        "[ctx reload] state = {:?}\n             server log: {ctx_line}",
        runtime.state()
    );
    assert!(
        matches!(runtime.state(), RuntimeState::Ready { load_options, .. } if load_options.context_length == 2048)
    );
    assert!(ctx_line.contains("2048"));

    // 7. Failed reload falls back to the previous options (absurd context -> allocation failure).
    let before = runtime.server_pid().unwrap();
    let res = service
        .load_model(
            b,
            Some(LoadOptions {
                context_length: 400_000_000,
                ..LoadOptions::default()
            }),
        )
        .await;
    println!(
        "[bad ctx] result = {:?}; state = {:?}",
        res.as_ref().map_err(|e| (e.code, e.details.clone())),
        runtime.state()
    );
    match res {
        Err(e) => {
            assert!(matches!(
                e.code,
                ErrorCode::OutOfMemory | ErrorCode::ModelLoadFailed
            ));
            assert!(
                matches!(runtime.state(), RuntimeState::Ready { load_options, .. } if load_options.context_length == 2048),
                "fallback restored the previous options"
            );
        }
        Ok(()) => println!("[bad ctx] the machine accepted it; fallback path not exercised"),
    }
    let _ = before;

    // 8. Crash recovery: kill -9 the server.
    service
        .load_model(
            b,
            Some(LoadOptions {
                context_length: 4096,
                ..LoadOptions::default()
            }),
        )
        .await
        .unwrap();
    let victim = runtime.server_pid().unwrap();
    let mut rx = runtime.subscribe();
    rx.borrow_and_update();
    std::process::Command::new("/bin/kill")
        .args(["-KILL", &victim.to_string()])
        .status()
        .unwrap();
    tokio::time::timeout(Duration::from_secs(10), rx.changed())
        .await
        .unwrap()
        .unwrap();
    let state = runtime.state();
    println!("[crash] killed pid {victim}; state = {state:?}");
    assert!(
        matches!(&state, RuntimeState::Error { error, .. } if error.code == ErrorCode::RuntimeCrashed)
    );
    let err = service
        .send_message(&chat.id, "still there?", Events::default().sink())
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::ModelLoadFailed);
    service.load_model(b, None).await.unwrap();
    let events = Events::default();
    service
        .send_message(&chat.id, "Reply with OK.", events.sink())
        .await
        .unwrap();
    assert!(matches!(
        events.wait_end().await.last().unwrap(),
        GenerationEvent::Finished { stopped: false, .. }
    ));
    println!("[crash] recovered, state = {:?}", runtime.state());

    // 9. Persistence across a restart: reopen the database with a new service.
    let final_pid = runtime.server_pid().unwrap();
    service.unload_model().await;
    assert!(!process_alive(final_pid));
    assert!(!pid_file.exists(), "PID file removed after a clean stop");
    drop(service);
    let service = build(Arc::new(Database::open(&db_path).unwrap()));
    let list = service.list_chats().await.unwrap();
    let reloaded = service.get_chat(&chat.id).await.unwrap();
    println!(
        "[restart] {} chat(s); title = {:?}; {} messages; roles = {:?}",
        list.len(),
        reloaded.chat.title,
        reloaded.messages.len(),
        reloaded
            .messages
            .iter()
            .map(|m| m.role.as_str())
            .collect::<Vec<_>>()
    );
    assert_eq!(list.len(), 1);
    assert_eq!(reloaded.chat.title, "Say hello in five words.");
    assert!(reloaded
        .messages
        .iter()
        .any(|m| m.role == MessageRole::Event));
    assert!(reloaded
        .messages
        .iter()
        .any(|m| m.status == MessageStatus::Stopped));
}
