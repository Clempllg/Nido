//! Tests against responses recorded from the real Hugging Face
//! (`Qwen/Qwen2.5-0.5B-Instruct-GGUF`, recorded 2026-12-18).

use std::io::Cursor;
use std::path::PathBuf;

use nido_core::estimate::{
    best_variant, estimate, EstimateEnv, EstimateInput, KvCacheType, Quant, Rating,
};
use nido_core::gguf::{read_metadata, read_metadata_from_url};
use nido_core::hf::parse_tree;
use wiremock::matchers::method;
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

fn fixture(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

const GIB: u64 = 1024 * 1024 * 1024;

#[test]
fn real_gguf_header_parses() {
    let bytes = fixture("qwen2.5-0.5b-q4_k_m.head.gguf");
    let m = read_metadata(&mut Cursor::new(bytes)).unwrap();
    assert_eq!(m.architecture, "qwen2");
    assert_eq!(m.size_label.as_deref(), Some("630M"));
    assert_eq!(m.block_count, 24);
    assert_eq!(m.embedding_length, 896);
    assert_eq!(m.head_count, 14);
    assert_eq!(m.head_count_kv, 2);
    assert_eq!(m.context_length, Some(32768));
    assert_eq!(m.file_type, Some(15)); // MOSTLY_Q4_K_M
}

#[test]
fn real_tree_groups_quants() {
    let json = String::from_utf8(fixture("hf_tree_qwen2.5-0.5b.json")).unwrap();
    let groups = parse_tree(&json).unwrap();
    let q4 = groups
        .iter()
        .find(|g| g.quant == Quant::new("Q4_K_M"))
        .unwrap();
    assert_eq!(q4.total_size, 491_400_032);
    assert_eq!(q4.files[0].path, "qwen2.5-0.5b-instruct-q4_k_m.gguf");
    assert!(q4.files[0].sha256.as_deref().is_some_and(|s| s.len() == 64));
    let f16 = groups
        .iter()
        .find(|g| g.quant == Quant::new("F16"))
        .unwrap();
    assert_eq!(f16.total_size, 1_266_425_696);
    assert!(groups.len() >= 6);
}

#[test]
fn real_model_json_has_expected_shape() {
    let json: serde_json::Value =
        serde_json::from_slice(&fixture("hf_model_qwen2.5-0.5b.json")).unwrap();
    assert_eq!(json["id"], "Qwen/Qwen2.5-0.5B-Instruct-GGUF");
    assert_eq!(json["gguf"]["architecture"], "qwen2");
    assert_eq!(json["gguf"]["context_length"], 8192);
}

#[test]
fn real_estimate_end_to_end() {
    let meta = read_metadata(&mut Cursor::new(fixture("qwen2.5-0.5b-q4_k_m.head.gguf"))).unwrap();
    let json = String::from_utf8(fixture("hf_tree_qwen2.5-0.5b.json")).unwrap();
    let groups = parse_tree(&json).unwrap();
    let env = EstimateEnv {
        budget_bytes: 8 * GIB,
        bandwidth_gbps: Some(100.0),
    };
    let q4 = groups
        .iter()
        .find(|g| g.quant == Quant::new("Q4_K_M"))
        .unwrap();
    let e = estimate(
        &EstimateInput {
            metadata: &meta,
            weights_bytes: q4.total_size,
            context_length: 8192,
            kv_cache_type: KvCacheType::F16,
            is_approximate: false,
        },
        &env,
    )
    .unwrap();
    // 24 layers * 2 kv heads * 8192 ctx * (64 + 64) * 2 bytes
    assert_eq!(e.kv_cache_bytes, 24 * 2 * 8192 * 128 * 2);
    assert_eq!(e.rating, Rating::Good);

    let inputs: Vec<_> = groups.iter().map(|g| g.as_variant_input()).collect();
    let (i, best) = best_variant(&meta, &inputs, 8192, KvCacheType::F16, &env)
        .unwrap()
        .unwrap();
    // On 8 GiB everything fits; the best is the highest-quality one (F16).
    assert_eq!(inputs[i].quant, Quant::new("F16"));
    assert_ne!(best.rating, Rating::WontFit);
}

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

#[tokio::test(flavor = "multi_thread")]
async fn real_header_through_range_reader() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ServeBytes(fixture("qwen2.5-0.5b-q4_k_m.head.gguf")))
        .mount(&server)
        .await;
    let url = format!("{}/model.gguf", server.uri());
    let m = tokio::task::spawn_blocking(move || read_metadata_from_url(&url, "test", None))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(m.architecture, "qwen2");
}
