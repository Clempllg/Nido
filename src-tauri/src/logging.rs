//! File logging with `tracing` (SPEC §9): `~/Library/Logs/<identifier>/nido.log`, rotated daily,
//! seven files kept. Nothing sensitive is logged: no Hugging Face token, no message content.

use std::path::{Path, PathBuf};

use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling::{Builder, Rotation};
use tracing_subscriber::fmt::writer::MakeWriterExt;
use tracing_subscriber::EnvFilter;

/// Number of daily log files kept.
const KEPT_FILES: usize = 7;

/// `~/Library/Logs/<identifier>`, or a folder next to the data directory when `HOME` is unset.
pub fn log_dir(identifier: &str, data_dir: &Path) -> PathBuf {
    match std::env::var_os("HOME") {
        Some(home) => PathBuf::from(home)
            .join("Library")
            .join("Logs")
            .join(identifier),
        None => data_dir.join("logs"),
    }
}

fn appender(dir: &Path) -> Option<tracing_appender::rolling::RollingFileAppender> {
    std::fs::create_dir_all(dir).ok()?;
    Builder::new()
        .rotation(Rotation::DAILY)
        .filename_prefix("nido")
        .filename_suffix("log")
        .max_log_files(KEPT_FILES)
        .build(dir)
        .ok()
}

/// Installs the global subscriber. The returned guard flushes the log on drop; keep it alive for
/// the whole run. `NIDO_LOG` (an `EnvFilter` expression) overrides the default `info` level.
pub fn init(dir: &Path) -> Option<WorkerGuard> {
    let (writer, guard) = tracing_appender::non_blocking(appender(dir)?);
    let filter = EnvFilter::try_from_env("NIDO_LOG").unwrap_or_else(|_| EnvFilter::new("info"));
    let subscriber = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(false)
        .with_writer(writer.and(std::io::stderr.with_max_level(tracing::Level::WARN)))
        .finish();
    tracing::subscriber::set_global_default(subscriber).ok()?;
    Some(guard)
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    #[test]
    fn logs_go_to_a_daily_file_named_after_the_app() {
        let tmp = tempfile::tempdir().unwrap();
        let mut file = appender(&tmp.path().join("Logs/app")).unwrap();
        writeln!(file, "hello").unwrap();
        file.flush().unwrap();
        let names: Vec<String> = std::fs::read_dir(tmp.path().join("Logs/app"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names.len(), 1);
        assert!(
            names[0].starts_with("nido.") && names[0].ends_with(".log"),
            "{names:?}"
        );
    }

    #[test]
    fn the_log_folder_follows_the_bundle_identifier() {
        let data = Path::new("/data");
        let dir = log_dir("io.example.nido", data);
        assert!(dir.ends_with("Library/Logs/io.example.nido") || dir == data.join("logs"));
    }
}
