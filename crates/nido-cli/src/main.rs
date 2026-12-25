//! Developer CLI to exercise `nido-core`.
//!
//! Commands:
//! - `nido-cli hardware`
//! - `nido-cli inspect <path | repo_id/file.gguf>`
//! - `nido-cli estimate <repo_id> [--quant Q4_K_M] [--ctx 8192]`
//! - `nido-cli search <query> [--sort downloads|trending|updated] [--limit 10] [catalog options]`
//! - `nido-cli details <repo_id> [--ctx 8192] [catalog options]`
//! - `nido-cli recommend [--ctx 8192] [catalog options]`
//! - `nido-cli download <repo_id> <quant> --dir <path> [--pause-at-mb N [--corrupt]] [catalog options]`
//!
//! Catalog options: `--db <path>` (cache database, default in the temp dir; never the app's
//! database) and `--base-url <url>` (e.g. an unreachable URL to test offline behaviour).
//!
//! Only public repositories are supported: no Hugging Face token is read here.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{anyhow, bail, Context, Result};
use nido_core::catalog::{
    CatalogService, HfClient, QuantVariant, RefreshPolicy, SearchQuery, SearchSort, Snapshot,
    HF_BASE_URL,
};
use nido_core::download::{DownloadJob, DownloadManager, DownloadState};
use nido_core::estimate::{
    best_variant, estimate, EstimateEnv, EstimateInput, KvCacheType, Quant, DEFAULT_CONTEXT_LENGTH,
    EFFICIENCY,
};
use nido_core::gguf::{self, GgufMetadata};
use nido_core::hardware::{HardwareProfile, HardwareService, MemorySnapshot};
use nido_core::storage::Database;

const USAGE: &str = "usage:
  nido-cli hardware
  nido-cli inspect <path | repo_id/file.gguf>
  nido-cli estimate <repo_id> [--quant Q4_K_M] [--ctx 8192]
  nido-cli search <query> [--sort downloads|trending|updated] [--limit 10] [--db P] [--base-url U]
  nido-cli details <repo_id> [--ctx 8192] [--db P] [--base-url U]
  nido-cli recommend [--ctx 8192] [--refresh [--spacing-ms N]] [--db P] [--base-url U]
  nido-cli snapshot --out <file.json> --date <YYYY-MM-DD> [--spacing-ms 500] [--db P] [--base-url U]
  nido-cli download <repo_id> <quant> --dir <path> [--pause-at-mb N [--corrupt]] [--db P] [--base-url U]";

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
        Some("search") => cmd_search(&args[1..]).await,
        Some("details") => cmd_details(&args[1..]).await,
        Some("recommend") => cmd_recommend(&args[1..]).await,
        Some("snapshot") => cmd_snapshot(&args[1..]).await,
        Some("download") => cmd_download(&args[1..]).await,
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
    if cfg!(windows) {
        println!("Inference threads:  {}", p.cpu_performance_cores);
        println!("Memory topology:    {:?}", p.memory_topology);
        for gpu in &p.gpu_devices {
            let memory = if gpu.dedicated { "dedicated" } else { "shared" };
            println!(
                "GPU:                {} ({} total, {} reported free, {memory})",
                gpu.name,
                gib(gpu.total_bytes),
                gib(gpu.free_bytes)
            );
        }
    } else {
        match nido_core::hardware::parse_chip_name(&p.chip_name) {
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
    }
    println!("{:<20}{}", format!("{}:", p.os_name), p.os_version);
    match p.memory_bandwidth_gbps {
        Some(b) => println!("Memory bandwidth:   {b} GB/s"),
        None => println!("Memory bandwidth:   unknown (ratings use memory only)"),
    }
    if let Some(bandwidth) = p.system_memory_bandwidth_gbps {
        println!("System RAM bandwidth: {bandwidth:.2} GB/s");
    }
    println!("Total memory:       {}", gib(p.total_memory_bytes()));
    println!("Usable budget:      {}", gib(p.usable_bytes()));
    println!("Available now:      {}", gib(snap.available_bytes));
    println!("Used now:           {}", gib(snap.used_bytes));
    println!(
        "Effective budget:   {}  (no model loaded)",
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
    let env = EstimateEnv::from_profile(&hw, None, 0);

    let chosen: &QuantVariant = match &quant {
        Some(q) => groups.iter().find(|g| &g.quant == q).ok_or_else(|| {
            let available: Vec<_> = groups.iter().map(|g| g.quant.to_string()).collect();
            anyhow!("quant {q} not found; available: {}", available.join(", "))
        })?,
        None => {
            let first = groups[0]
                .metadata_file()
                .ok_or_else(|| anyhow!("empty group"))?;
            let meta = fetch_metadata(&hf, repo, &first.path).await?;
            let inputs: Vec<_> = groups.iter().map(QuantVariant::as_variant_input).collect();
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
    match e.tokens_per_second {
        Some(t) => println!(
            "Speed:           ~{t:.1} tokens/s ({})",
            speed_basis(&env, e.gpu_layers, meta.block_count)
        ),
        None => println!("Speed:           unknown (no bandwidth for this chip)"),
    }
    println!("Rating:          {:?}", e.rating);
    Ok(())
}

/// Bandwidth and coefficient of each memory tier behind a speed estimate.
fn speed_basis(env: &EstimateEnv, gpu_layers: Option<u32>, blocks: u32) -> String {
    let tier = |label: &str, bandwidth: Option<f64>, efficiency: f64| {
        bandwidth.map(|b| format!("{label}bandwidth {b} GB/s x {efficiency}"))
    };
    let tiers = match env.discrete {
        Some(gpu) => {
            let layers = gpu_layers.unwrap_or(0);
            [
                (layers > 0)
                    .then(|| tier("GPU ", gpu.bandwidth_gbps, EFFICIENCY))
                    .flatten(),
                (layers < blocks || blocks == 0)
                    .then(|| tier("RAM ", env.bandwidth_gbps, env.efficiency))
                    .flatten(),
            ]
        }
        None => [tier("", env.bandwidth_gbps, env.efficiency), None],
    };
    tiers.into_iter().flatten().collect::<Vec<_>>().join(", ")
}

async fn fetch_metadata(hf: &HfClient, repo: &str, path: &str) -> Result<GgufMetadata> {
    let url = hf.resolve_url(repo, path);
    Ok(gguf::inspect_url(url, hf.user_agent().to_string(), hf.token()).await?)
}

/// Value of `--name <value>` in `args`.
fn flag<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}

fn catalog_service(args: &[String]) -> Result<CatalogService> {
    let db_path = flag(args, "--db").map_or_else(
        || std::env::temp_dir().join("nido-cli-catalog.db"),
        PathBuf::from,
    );
    let db = Arc::new(Database::open(&db_path).context("cannot open the cache database")?);
    let hf = HfClient::with_base_url(flag(args, "--base-url").unwrap_or(HF_BASE_URL), None)?;
    Ok(CatalogService::new(
        db,
        Arc::new(HardwareService::system()),
        hf,
    ))
}

fn ctx_flag(args: &[String]) -> Result<u32> {
    flag(args, "--ctx").map_or(Ok(DEFAULT_CONTEXT_LENGTH), |v| {
        v.parse().context("--ctx must be a number")
    })
}

fn describe_estimate(e: &nido_core::estimate::Estimate) -> String {
    let tilde = if e.is_approximate { "~" } else { "" };
    let speed = e
        .tokens_per_second
        .map_or("   ?  t/s".to_string(), |t| format!("{t:>5.1} t/s"));
    format!(
        "{tilde}{:<8} {:>9}  {speed}",
        format!("{:?}", e.rating),
        gib(e.total_bytes)
    )
}

/// Downloads one quantization into `--dir`, optionally pausing part-way and simulating an
/// app restart (new database connection and manager on the same folder) before resuming.
/// With `--corrupt`, one byte of the partial file is flipped before resuming, which must end
/// in `ChecksumMismatch`. Never touches the app's own database or models folder.
async fn cmd_download(args: &[String]) -> Result<()> {
    let (repo, quant) = match (args.first(), args.get(1)) {
        (Some(r), Some(q)) if !r.starts_with("--") && !q.starts_with("--") => (r.as_str(), q),
        _ => bail!("{USAGE}"),
    };
    let quant = Quant::new(quant);
    let dir = PathBuf::from(flag(args, "--dir").ok_or_else(|| anyhow!("--dir is required"))?);
    let models_dir = dir.join("models");
    let db_path = dir.join("nido-cli.db");
    let pause_at: Option<u64> = flag(args, "--pause-at-mb")
        .map(|v| v.parse::<u64>().context("--pause-at-mb must be a number"))
        .transpose()?
        .map(|mb| mb * 1024 * 1024);
    let corrupt = args.iter().any(|a| a == "--corrupt");

    let mut forwarded = args.to_vec();
    if flag(args, "--db").is_none() {
        forwarded.push("--db".into());
        forwarded.push(db_path.to_string_lossy().into_owned());
    }
    let catalog = catalog_service(&forwarded)?;
    let files = catalog.download_files(repo, &quant).await?;
    let total: u64 = files.iter().map(|f| f.size).sum();
    println!("{repo} {quant}: {} file(s), {}", files.len(), gib(total));
    for f in &files {
        println!(
            "  {} {} sha256={}",
            f.path,
            f.size,
            f.sha256.as_deref().unwrap_or("-")
        );
    }
    let db = Arc::new(Database::open(&db_path)?);
    let mut manager = DownloadManager::new(db, catalog.hf().clone(), models_dir.clone(), 1)?;
    let id = manager.start(repo, &quant, files).await?;
    let mut restarted = pause_at.is_none();
    let started = std::time::Instant::now();
    loop {
        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        let Some(job) = manager.list().into_iter().find(|j| j.id == id) else {
            bail!("job disappeared");
        };
        print_job(&job, started.elapsed().as_secs_f64());
        match &job.state {
            DownloadState::Downloading { downloaded, .. } if !restarted => {
                if pause_at.is_some_and(|p| *downloaded >= p) {
                    manager.pause(&id).await?;
                    wait_paused(&manager, &id).await?;
                    println!("-- paused; simulating an app restart --");
                    drop(manager);
                    let db = Arc::new(Database::open(&db_path)?);
                    manager =
                        DownloadManager::new(db, catalog.hf().clone(), models_dir.clone(), 1)?;
                    manager.restore().await?;
                    let restored = manager.list();
                    println!(
                        "-- restored after restart: {:?}",
                        restored.first().map(|j| &j.state)
                    );
                    if corrupt {
                        corrupt_part(&models_dir, &id)?;
                    }
                    manager.resume(&id).await?;
                    restarted = true;
                }
            }
            DownloadState::Completed => {
                println!("completed in {:.1}s", started.elapsed().as_secs_f64());
                break;
            }
            DownloadState::Failed { error } => {
                println!("FAILED: code={:?} message={}", error.code, error.message);
                if let Some(d) = &error.details {
                    println!("  details: {d}");
                }
                return Ok(());
            }
            _ => {}
        }
    }
    let svc = nido_core::models::ModelsService::new(Arc::new(Database::open(&db_path)?));
    for m in svc.list(None, DEFAULT_CONTEXT_LENGTH).await? {
        println!(
            "installed: {} ({} bytes, arch {})",
            m.id, m.total_bytes, m.architecture
        );
        for f in m.files {
            println!(
                "  {} sha256(HF)={}",
                f.path,
                f.sha256.as_deref().unwrap_or("-")
            );
        }
    }
    Ok(())
}

async fn wait_paused(m: &DownloadManager, id: &nido_core::download::JobId) -> Result<()> {
    for _ in 0..200 {
        if m.list()
            .iter()
            .any(|j| &j.id == id && matches!(j.state, DownloadState::Paused { .. }))
        {
            return Ok(());
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    bail!("the download did not pause")
}

/// Flips one byte in the middle of the first partial file of the job.
fn corrupt_part(models_dir: &Path, id: &nido_core::download::JobId) -> Result<()> {
    use std::io::{Read, Seek, SeekFrom, Write};
    let dir = models_dir.join(".downloads").join(&id.0);
    let part = std::fs::read_dir(&dir)?
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|x| x == "part"))
        .ok_or_else(|| anyhow!("no .part file to corrupt"))?;
    let mut f = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&part)?;
    let at = f.metadata()?.len() / 2;
    f.seek(SeekFrom::Start(at))?;
    let mut b = [0u8; 1];
    f.read_exact(&mut b)?;
    f.seek(SeekFrom::Start(at))?;
    f.write_all(&[b[0] ^ 0xFF])?;
    println!("-- corrupted one byte at offset {at} of {}", part.display());
    Ok(())
}

fn print_job(job: &DownloadJob, secs: f64) {
    let mb = |b: u64| b as f64 / 1_048_576.0;
    match &job.state {
        DownloadState::Downloading {
            downloaded,
            total,
            bytes_per_second,
        } => println!(
            "[{secs:6.1}s] downloading {:7.1} / {:.1} MiB  {:.1} MiB/s",
            mb(*downloaded),
            mb(*total),
            bytes_per_second / 1_048_576.0
        ),
        other => println!("[{secs:6.1}s] {other:?}"),
    }
}

async fn cmd_search(args: &[String]) -> Result<()> {
    let query = args
        .first()
        .filter(|a| !a.starts_with("--"))
        .ok_or_else(|| anyhow!("{USAGE}"))?;
    let sort = match flag(args, "--sort") {
        None | Some("downloads") => SearchSort::Downloads,
        Some("trending") => SearchSort::Trending,
        Some("updated") => SearchSort::Updated,
        Some(other) => bail!("unknown sort `{other}`"),
    };
    let limit = flag(args, "--limit")
        .map(str::parse::<u32>)
        .transpose()?
        .unwrap_or(10);
    let ctx = ctx_flag(args)?;
    let svc = catalog_service(args)?;
    let page = svc
        .search(&SearchQuery {
            query: query.clone(),
            sort,
            limit: Some(limit),
            ..SearchQuery::default()
        })
        .await?;
    if page.stale {
        println!("(offline: showing cached results)");
    }
    for m in &page.items {
        let rating = match svc.quick_rating_card(m, ctx).await {
            Ok(r) => match (r.quant, r.estimate) {
                (Some(q), Some(e)) => format!("{:<8} {}", q.as_str(), describe_estimate(&e)),
                _ => "rating unavailable".to_string(),
            },
            Err(e) => format!("rating failed: {e}"),
        };
        println!("{:<60} {:>10} dl  {rating}", m.repo_id, m.downloads);
    }
    println!(
        "next cursor: {}",
        page.next_cursor.as_deref().unwrap_or("none")
    );
    Ok(())
}

async fn cmd_details(args: &[String]) -> Result<()> {
    let repo = args
        .first()
        .filter(|a| !a.starts_with("--"))
        .ok_or_else(|| anyhow!("{USAGE}"))?;
    let ctx = ctx_flag(args)?;
    let svc = catalog_service(args)?;
    let d = svc.details(repo).await?;
    println!(
        "{}  by {}  {} downloads  {} likes  license {}{}{}",
        d.summary.name,
        d.summary.author,
        d.summary.downloads,
        d.summary.likes,
        d.license.as_deref().unwrap_or("?"),
        if d.summary.gated { "  GATED" } else { "" },
        if d.stale { "  (stale cache)" } else { "" },
    );
    let estimates = svc.estimate_variants(repo, ctx).await?;
    println!("context {ctx}; budget and speed are for this machine");
    for v in &d.variants {
        let Some(e) = estimates.iter().find(|e| e.quant == v.quant) else {
            continue;
        };
        println!(
            "{} {:<10} {:>9}  need {}",
            if e.recommended { "*" } else { " " },
            v.quant.as_str(),
            gib(v.total_size),
            describe_estimate(&e.estimate),
        );
    }
    Ok(())
}

/// Capture tool for the bundled recommended-repositories snapshot (issue #15). Contacts the
/// real Hugging Face unless `--base-url` is given; the output holds only public repository
/// metadata. Use a throw-away `--db`.
async fn cmd_snapshot(args: &[String]) -> Result<()> {
    let out = flag(args, "--out").ok_or_else(|| anyhow!("{USAGE}"))?;
    let date = flag(args, "--date").ok_or_else(|| anyhow!("{USAGE}"))?;
    let spacing_ms: u64 = flag(args, "--spacing-ms").map_or(Ok(500), str::parse)?;
    let svc = catalog_service(args)?;
    let mut file = svc
        .capture_snapshot(std::time::Duration::from_millis(spacing_ms))
        .await?;
    file.generated_at = date.to_string();
    std::fs::write(out, file.to_json_pretty()?)?;
    println!("{} repositories written to {out}", file.entries.len());
    Ok(())
}

async fn cmd_recommend(args: &[String]) -> Result<()> {
    let ctx = ctx_flag(args)?;
    let refresh = args.iter().any(|a| a == "--refresh");
    let mut svc = catalog_service(args)?;
    if refresh {
        // The pass is awaited below instead of being spawned.
        svc = svc.with_recommendation_options(
            Snapshot::bundled().clone(),
            RefreshPolicy {
                enabled: false,
                spacing: std::time::Duration::from_millis(
                    flag(args, "--spacing-ms").map_or(Ok(0), str::parse)?,
                ),
                ..RefreshPolicy::default()
            },
        );
    }
    let sections = svc.recommendations(ctx).await?;
    if refresh {
        let report = svc.refresh_recommendations().await;
        println!(
            "background pass: {} repositories refreshed{}",
            report.refreshed,
            if report.aborted { " (aborted)" } else { "" }
        );
    }
    for section in sections {
        println!(
            "== {:?}{}",
            section.id,
            if section.stale { " (stale cache)" } else { "" }
        );
        for m in section.items {
            println!(
                "  {:<55} {:<8} {}",
                m.summary.repo_id,
                m.quant.as_str(),
                describe_estimate(&m.estimate)
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use nido_core::estimate::DiscreteMemory;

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

    #[test]
    fn speed_basis_names_the_tiers_that_hold_weights() {
        let mut env = EstimateEnv {
            budget_bytes: 0,
            bandwidth_gbps: Some(50.0),
            efficiency: 0.62,
            discrete: Some(DiscreteMemory {
                budget_bytes: 0,
                bandwidth_gbps: Some(400.0),
            }),
        };
        let gpu = format!("GPU bandwidth 400 GB/s x {EFFICIENCY}");
        let ram = "RAM bandwidth 50 GB/s x 0.62";
        assert_eq!(speed_basis(&env, Some(0), 32), ram);
        assert_eq!(speed_basis(&env, Some(16), 32), format!("{gpu}, {ram}"));
        assert_eq!(speed_basis(&env, Some(32), 32), gpu);
        // Without a block count, a full offload cannot be told apart from a partial one.
        assert_eq!(speed_basis(&env, Some(0), 0), ram);
        assert_eq!(speed_basis(&env, Some(16), 0), format!("{gpu}, {ram}"));

        env.discrete = None;
        assert_eq!(speed_basis(&env, None, 32), "bandwidth 50 GB/s x 0.62");
    }
}
