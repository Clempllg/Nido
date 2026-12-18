//! Developer CLI to exercise `nido-core`.
//!
//! Commands:
//! - `nido-cli hardware`
//! - `nido-cli inspect <path | repo_id/file.gguf>`
//! - `nido-cli estimate <repo_id> [--quant Q4_K_M] [--ctx 8192]`
//!
//! Only public repositories are supported: no Hugging Face token is read here.

use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail, Context, Result};
use nido_core::estimate::{
    best_variant, estimate, EstimateEnv, EstimateInput, KvCacheType, Quant, DEFAULT_CONTEXT_LENGTH,
};
use nido_core::gguf::{self, GgufMetadata};
use nido_core::hardware::{HardwareProfile, HardwareService, MemorySnapshot};
use nido_core::hf::{HfClient, QuantFiles};

const USAGE: &str = "usage:
  nido-cli hardware
  nido-cli inspect <path | repo_id/file.gguf>
  nido-cli estimate <repo_id> [--quant Q4_K_M] [--ctx 8192]";

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("hardware") => cmd_hardware().await,
        Some("inspect") => {
            let target = args.get(1).ok_or_else(|| anyhow!("{USAGE}"))?;
            cmd_inspect(target).await
        }
        Some("estimate") => cmd_estimate(&args[1..]).await,
        Some("--version" | "-V") => {
            println!("nido-cli {}", nido_core::version());
            Ok(())
        }
        _ => bail!("{USAGE}"),
    }
}

fn gib(bytes: u64) -> String {
    format!("{:.2} GiB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
}

async fn detect_hardware() -> Result<HardwareProfile> {
    let service = HardwareService::system();
    let profile = service
        .profile()
        .await
        .context("hardware detection failed")?;
    Ok((*profile).clone())
}

async fn cmd_hardware() -> Result<()> {
    let p = detect_hardware().await?;
    let snap = MemorySnapshot::current();
    println!(
        "Machine:            {} ({})",
        p.machine_name, p.model_identifier
    );
    println!("Chip:               {}", p.chip_name);
    match p.chip {
        Some(c) => println!(
            "  parsed:           generation {} / {:?}",
            c.generation, c.tier
        ),
        None => println!("  parsed:           unknown chip"),
    }
    println!(
        "CPU cores:          {} performance + {} efficiency",
        p.cpu_performance_cores, p.cpu_efficiency_cores
    );
    match p.gpu_cores {
        Some(n) => println!("GPU cores:          {n}"),
        None => println!("GPU cores:          unknown"),
    }
    println!("macOS:              {}", p.macos_version);
    match p.memory_bandwidth_gbps {
        Some(b) => println!("Memory bandwidth:   {b} GB/s"),
        None => println!("Memory bandwidth:   unknown (ratings use memory only)"),
    }
    println!("Total memory:       {}", gib(p.total_memory_bytes));
    println!(
        "GPU working set:    {}  (usable budget)",
        gib(p.gpu_working_set_bytes)
    );
    println!("Available now:      {}", gib(snap.available_bytes));
    println!("Used now:           {}", gib(snap.used_bytes));
    println!(
        "Effective budget:   {}  (min(usable, available), no model loaded)",
        gib(p.effective_budget(&snap, 0))
    );
    Ok(())
}

/// Splits `owner/repo/path/to/file.gguf` into `(owner/repo, path/to/file.gguf)`.
fn split_remote(target: &str) -> Option<(&str, &str)> {
    let mut it = target.splitn(3, '/');
    let (owner, repo, path) = (it.next()?, it.next()?, it.next()?);
    if owner.is_empty() || repo.is_empty() || path.is_empty() {
        return None;
    }
    let repo_len = owner.len() + 1 + repo.len();
    Some((&target[..repo_len], path))
}

async fn cmd_inspect(target: &str) -> Result<()> {
    let local = Path::new(target);
    let meta = if local.exists() {
        gguf::inspect_path(PathBuf::from(local)).await?
    } else {
        let (repo, path) = split_remote(target)
            .filter(|(_, p)| p.to_ascii_lowercase().ends_with(".gguf"))
            .ok_or_else(|| {
                anyhow!("`{target}` is neither an existing file nor `repo_id/file.gguf`")
            })?;
        let hf = HfClient::new(None)?;
        let url = hf.resolve_url(repo, path);
        println!("Reading {url} with HTTP Range requests");
        gguf::inspect_url(url, hf.user_agent().to_string(), None).await?
    };
    print_metadata(&meta);
    Ok(())
}

fn print_metadata(m: &GgufMetadata) {
    let opt = |v: Option<u32>| v.map_or("-".to_string(), |v| v.to_string());
    println!("architecture:     {}", m.architecture);
    println!("name:             {}", m.name.as_deref().unwrap_or("-"));
    println!(
        "size_label:       {}",
        m.size_label.as_deref().unwrap_or("-")
    );
    println!("file_type:        {}", opt(m.file_type));
    println!("context_length:   {}", opt(m.context_length));
    println!("block_count:      {}", m.block_count);
    println!("embedding_length: {}", m.embedding_length);
    println!("head_count:       {}", m.head_count);
    println!("head_count_kv:    {}", m.head_count_kv);
    println!("key_length:       {}", opt(m.key_length));
    println!("value_length:     {}", opt(m.value_length));
    println!("sliding_window:   {}", opt(m.sliding_window));
    println!(
        "has_chat_template: {} (only reliable on a full parse; tokenizer keys are not read)",
        m.has_chat_template
    );
}

async fn cmd_estimate(args: &[String]) -> Result<()> {
    let mut repo: Option<&str> = None;
    let mut quant: Option<Quant> = None;
    let mut ctx = DEFAULT_CONTEXT_LENGTH;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--quant" => {
                quant = Some(Quant::new(
                    it.next().ok_or_else(|| anyhow!("--quant needs a value"))?,
                ))
            }
            "--ctx" => {
                ctx = it
                    .next()
                    .ok_or_else(|| anyhow!("--ctx needs a value"))?
                    .parse()
                    .context("--ctx must be a positive integer")?;
            }
            other if other.starts_with("--") => bail!("unknown option {other}\n{USAGE}"),
            other => repo = Some(other),
        }
    }
    let repo = repo.ok_or_else(|| anyhow!("{USAGE}"))?;

    let hw = detect_hardware().await?;
    let hf = HfClient::new(None)?;
    let groups = hf.list_quants(repo).await?;
    if groups.is_empty() {
        bail!("no GGUF files found in {repo}");
    }
    let env = EstimateEnv {
        budget_bytes: hw.usable_bytes(),
        bandwidth_gbps: hw.memory_bandwidth_gbps,
    };

    let chosen: &QuantFiles = match &quant {
        Some(q) => groups.iter().find(|g| &g.quant == q).ok_or_else(|| {
            let available: Vec<_> = groups.iter().map(|g| g.quant.to_string()).collect();
            anyhow!("quant {q} not found; available: {}", available.join(", "))
        })?,
        None => {
            let first = groups[0]
                .metadata_file()
                .ok_or_else(|| anyhow!("empty group"))?;
            let meta = fetch_metadata(&hf, repo, &first.path).await?;
            let inputs: Vec<_> = groups.iter().map(QuantFiles::as_variant_input).collect();
            let (i, _) = best_variant(&meta, &inputs, ctx, KvCacheType::F16, &env)?
                .ok_or_else(|| anyhow!("no recommendable variant fits this Mac"))?;
            println!(
                "No --quant given: best variant for this Mac is {}",
                groups[i].quant
            );
            &groups[i]
        }
    };

    let file = chosen
        .metadata_file()
        .ok_or_else(|| anyhow!("empty group"))?;
    let meta = fetch_metadata(&hf, repo, &file.path).await?;
    let e = estimate(
        &EstimateInput {
            metadata: &meta,
            weights_bytes: chosen.total_size,
            context_length: ctx,
            kv_cache_type: KvCacheType::F16,
            is_approximate: false,
        },
        &env,
    )?;

    println!("Repo:            {repo}");
    println!(
        "Variant:         {} ({} file(s), metadata from {})",
        chosen.quant,
        chosen.files.len(),
        file.path
    );
    println!(
        "Model:           {} / {} / {}",
        meta.architecture,
        meta.name.as_deref().unwrap_or("-"),
        meta.size_label.as_deref().unwrap_or("-")
    );
    println!(
        "Context:         {} (requested {ctx}, model max {:?})",
        e.context_length, meta.context_length
    );
    println!("Weights:         {}", gib(e.weights_bytes));
    println!("KV cache (f16):  {}", gib(e.kv_cache_bytes));
    println!("Overhead:        {}", gib(e.overhead_bytes));
    println!("Total:           {}", gib(e.total_bytes));
    println!(
        "Budget:          {} on {} ({:.0}% used)",
        gib(e.budget_bytes),
        hw.chip_name,
        f64::from(e.memory_ratio) * 100.0
    );
    match (e.tokens_per_second, hw.memory_bandwidth_gbps) {
        (Some(t), Some(b)) => {
            println!("Speed:           ~{t:.1} tokens/s (bandwidth {b} GB/s x 0.65)")
        }
        _ => println!("Speed:           unknown (no bandwidth for this chip)"),
    }
    println!("Rating:          {:?}", e.rating);
    Ok(())
}

async fn fetch_metadata(hf: &HfClient, repo: &str, path: &str) -> Result<GgufMetadata> {
    let url = hf.resolve_url(repo, path);
    Ok(gguf::inspect_url(
        url,
        hf.user_agent().to_string(),
        hf.token().map(str::to_string),
    )
    .await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_remote_targets() {
        assert_eq!(
            split_remote("Qwen/Qwen2.5-0.5B-Instruct-GGUF/model-q4.gguf"),
            Some(("Qwen/Qwen2.5-0.5B-Instruct-GGUF", "model-q4.gguf"))
        );
        assert_eq!(
            split_remote("a/b/sub/dir/m.gguf"),
            Some(("a/b", "sub/dir/m.gguf"))
        );
        assert_eq!(split_remote("a/b"), None);
        assert_eq!(split_remote("m.gguf"), None);
    }
}
