use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

use super::testing::FakeLauncher;
use super::*;
use crate::error::ErrorCode;
use crate::options::GenerationOptions;

fn runtime(launcher: &FakeLauncher) -> Runtime {
    Runtime::new(
        Arc::new(launcher.clone()),
        RuntimeConfig {
            health_interval: Duration::from_millis(10),
            health_timeout: Duration::from_secs(5),
            stop_grace: Duration::from_millis(200),
            default_read_bytes_per_second: 1_000_000_000,
        },
    )
}

fn req(id: &str) -> LoadRequest {
    LoadRequest {
        model_id: id.into(),
        model_path: format!("/m/{id}.gguf").into(),
        mmproj_path: None,
        weights_bytes: 100,
        options: LoadOptions::default(),
        resolved_gpu_layers: None,
    }
}

fn chat_request(text: &str) -> ChatRequest {
    ChatRequest {
        messages: vec![ChatMessage {
            role: "user".into(),
            content: text.into(),
            images: None,
        }],
        options: GenerationOptions::default(),
        model: None,
    }
}

async fn collect(stream: &mut ChatStream) -> (String, String, Option<StreamItem>) {
    let (mut content, mut reasoning, mut done) = (String::new(), String::new(), None);
    while let Some(item) = stream.next().await.unwrap() {
        match item {
            StreamItem::Content(t) => content.push_str(&t),
            StreamItem::Reasoning(t) => reasoning.push_str(&t),
            StreamItem::TokenProgress(_) => {}
            d @ StreamItem::Done { .. } => done = Some(d),
        }
    }
    (content, reasoning, done)
}

#[tokio::test]
async fn load_reaches_ready_after_health_and_reports_loading_first() {
    let fake = FakeLauncher::default();
    *fake.script.health_delay.lock().unwrap() = Duration::from_millis(120);
    let rt = runtime(&fake);
    let mut rx = rt.subscribe();
    let loading = tokio::spawn({
        let rt = rt.clone();
        async move { rt.load_model(req("a:Q4")).await }
    });
    rx.changed().await.unwrap();
    assert!(matches!(&*rx.borrow(), RuntimeState::Loading { model_id, .. } if model_id == "a:Q4"));
    loading.await.unwrap().unwrap();
    assert!(matches!(rt.state(), RuntimeState::Ready { model_id, .. } if model_id == "a:Q4"));
    assert!(rt.ready_endpoint().is_some());
}

#[tokio::test]
async fn streams_content_reasoning_and_server_timings() {
    let fake = FakeLauncher::default();
    *fake.script.reasoning.lock().unwrap() = vec!["think".into()];
    let rt = runtime(&fake);
    rt.load_model(req("a:Q4")).await.unwrap();
    let mut stream = rt.chat_stream(&chat_request("hi")).await.unwrap();
    let (content, reasoning, done) = collect(&mut stream).await;
    assert_eq!(content, "Hello world");
    assert_eq!(reasoning, "think");
    assert_eq!(
        done,
        Some(StreamItem::Done {
            tokens_per_second: Some(42.5),
            token_count: Some(3),
            prompt_token_count: None,
            generated_token_count: Some(3)
        })
    );
    assert_eq!(fake.script.requests.lock().unwrap()[0]["stream"], true);
}

#[tokio::test]
async fn dropping_the_stream_cancels_generation() {
    let fake = FakeLauncher::default();
    *fake.script.hang_after_tokens.lock().unwrap() = true;
    let rt = runtime(&fake);
    rt.load_model(req("a:Q4")).await.unwrap();
    let mut stream = rt.chat_stream(&chat_request("hi")).await.unwrap();
    assert!(matches!(
        stream.next().await.unwrap(),
        Some(StreamItem::Content(_))
    ));
    drop(stream);
    for _ in 0..100 {
        if fake.script.disconnects.load(Ordering::SeqCst) == 1 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("server never noticed the disconnect");
}

#[tokio::test]
async fn switching_models_stops_the_previous_server() {
    let fake = FakeLauncher::default();
    let rt = runtime(&fake);
    rt.load_model(req("a:Q4")).await.unwrap();
    rt.load_model(req("b:Q4")).await.unwrap();
    assert!(matches!(rt.state(), RuntimeState::Ready { model_id, .. } if model_id == "b:Q4"));
    assert_eq!(fake.script.alive.load(Ordering::SeqCst), 1);
    assert_eq!(fake.script.launches.lock().unwrap().len(), 2);
    rt.unload().await;
    assert_eq!(rt.state(), RuntimeState::Idle);
    assert_eq!(fake.script.alive.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn latest_load_wins_and_stale_loads_abort_silently() {
    let fake = FakeLauncher::default();
    *fake.script.health_delay.lock().unwrap() = Duration::from_millis(300);
    let rt = runtime(&fake);
    let first = tokio::spawn({
        let rt = rt.clone();
        async move { rt.load_model(req("a:Q4")).await }
    });
    tokio::time::sleep(Duration::from_millis(60)).await;
    let second = tokio::spawn({
        let rt = rt.clone();
        async move { rt.load_model(req("b:Q4")).await }
    });
    assert!(matches!(
        first.await.unwrap(),
        Err(RuntimeError::Superseded)
    ));
    second.await.unwrap().unwrap();
    assert!(matches!(rt.state(), RuntimeState::Ready { model_id, .. } if model_id == "b:Q4"));
    assert_eq!(fake.script.alive.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn failed_load_falls_back_to_the_previous_model() {
    let fake = FakeLauncher::default();
    let rt = runtime(&fake);
    rt.load_model(req("a:Q4")).await.unwrap();
    fake.script.fail_next_launches.store(1, Ordering::SeqCst);
    let err = rt.load_model(req("b:Q4")).await.unwrap_err();
    assert!(matches!(err, RuntimeError::LoadFailed(_)));
    assert!(matches!(rt.state(), RuntimeState::Ready { model_id, .. } if model_id == "a:Q4"));
    assert_eq!(fake.script.alive.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn failed_load_without_previous_model_is_an_error_state() {
    let fake = FakeLauncher::default();
    *fake.script.fail_stderr.lock().unwrap() =
        "ggml_metal: failed to allocate buffer, out of memory".into();
    fake.script.fail_next_launches.store(1, Ordering::SeqCst);
    let rt = runtime(&fake);
    let err = rt.load_model(req("a:Q4")).await.unwrap_err();
    assert!(matches!(err, RuntimeError::OutOfMemory(_)));
    match rt.state() {
        RuntimeState::Error { error, model_id } => {
            assert_eq!(error.code, ErrorCode::OutOfMemory);
            assert_eq!(model_id.as_deref(), Some("a:Q4"));
        }
        other => panic!("unexpected state {other:?}"),
    }
}

#[tokio::test]
async fn health_timeout_is_a_load_failure() {
    let fake = FakeLauncher::default();
    *fake.script.health_delay.lock().unwrap() = Duration::from_secs(60);
    let rt = Runtime::new(
        Arc::new(fake.clone()),
        RuntimeConfig {
            health_interval: Duration::from_millis(10),
            health_timeout: Duration::from_millis(200),
            stop_grace: Duration::from_millis(100),
            default_read_bytes_per_second: 1_000_000_000,
        },
    );
    let err = rt.load_model(req("a:Q4")).await.unwrap_err();
    assert!(matches!(err, RuntimeError::LoadFailed(_)));
    assert_eq!(fake.script.alive.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn crash_is_reported_and_a_reload_recovers() {
    let fake = FakeLauncher::default();
    let rt = runtime(&fake);
    rt.load_model(req("a:Q4")).await.unwrap();
    let mut epoch = rt.epoch();
    let mut rx = rt.subscribe();
    rx.borrow_and_update();
    fake.script.crash.notify_waiters();
    tokio::time::timeout(Duration::from_secs(3), rx.changed())
        .await
        .unwrap()
        .unwrap();
    match rt.state() {
        RuntimeState::Error { error, .. } => assert_eq!(error.code, ErrorCode::RuntimeCrashed),
        other => panic!("unexpected state {other:?}"),
    }
    assert!(epoch.has_changed().unwrap());
    assert!(rt.ready_endpoint().is_none());
    assert!(matches!(
        rt.chat_stream(&chat_request("x")).await,
        Err(RuntimeError::NotReady)
    ));
    rt.load_model(req("a:Q4")).await.unwrap();
    let mut stream = rt.chat_stream(&chat_request("again")).await.unwrap();
    assert_eq!(collect(&mut stream).await.0, "Hello world");
    epoch.borrow_and_update();
}

#[tokio::test]
async fn load_options_reach_the_launcher() {
    let fake = FakeLauncher::default();
    let rt = runtime(&fake);
    let mut r = req("a:Q4");
    r.options.context_length = 4096;
    rt.load_model(r).await.unwrap();
    assert_eq!(
        fake.script.launches.lock().unwrap()[0]
            .load_options
            .context_length,
        4096
    );
    assert!(matches!(
        rt.state(),
        RuntimeState::Ready { load_options, .. } if load_options.context_length == 4096
    ));
}

#[tokio::test]
async fn a_port_bind_failure_is_retried_with_a_new_launch() {
    let fake = FakeLauncher::default();
    *fake.script.fail_stderr.lock().unwrap() = "srv main: couldn't bind HTTP server socket".into();
    fake.script.fail_next_launches.store(2, Ordering::SeqCst);
    let rt = runtime(&fake);
    rt.load_model(req("a:Q4")).await.unwrap();
    assert_eq!(fake.script.launches.lock().unwrap().len(), 3);
    assert!(matches!(rt.state(), RuntimeState::Ready { .. }));
}

#[tokio::test]
async fn bind_failures_are_retried_a_bounded_number_of_times() {
    let fake = FakeLauncher::default();
    *fake.script.fail_stderr.lock().unwrap() = "couldn't bind HTTP server socket".into();
    fake.script.fail_next_launches.store(100, Ordering::SeqCst);
    let rt = runtime(&fake);
    assert!(rt.load_model(req("a:Q4")).await.is_err());
    assert_eq!(fake.script.launches.lock().unwrap().len(), 4);
}
