//! Hardware detection (SPEC §4.1).
//!
//! Detection invokes platform tools and queries the graphics backend. [`HardwareService`]
//! runs it on a blocking thread and caches the result.

mod chip_table;
#[cfg(any(windows, test))]
mod device_list;
mod gpu_bandwidth;
#[cfg(target_os = "macos")]
mod metal;
mod profiler;
#[cfg(not(windows))]
mod sysctl;
#[cfg(any(windows, test))]
mod windows_memory;

use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use sysinfo::System;
use ts_rs::TS;

pub use chip_table::{memory_bandwidth_gbps, parse_chip_name, AppleChip, ChipTier};
pub use gpu_bandwidth::{bandwidth_from_transfer_rate, gpu_memory_bandwidth_gbps};
pub use profiler::{parse_profiler_json, ProfilerInfo};

/// Errors raised by hardware detection.
#[derive(Debug, thiserror::Error)]
pub enum HardwareError {
    /// A helper command could not be spawned.
    #[error("failed to run `{command}`: {source}")]
    Command {
        /// The command that failed.
        command: String,
        /// Underlying I/O error.
        #[source]
        source: std::io::Error,
    },
    /// A sysctl key could not be read.
    #[error("sysctl key `{0}` is unavailable")]
    Sysctl(String),
    /// Command output could not be parsed.
    #[error("{0}")]
    Parse(String),
    /// No Metal device is available.
    #[error("no Metal device available")]
    NoMetalDevice,
    /// Detection is only implemented on supported platforms.
    #[error("hardware detection is only supported on macOS and Windows")]
    Unsupported,
    /// The background detection task failed.
    #[error("hardware detection task failed: {0}")]
    Task(String),
}

/// Default inference thread count. Windows uses the physical core count, including both
/// performance and efficiency cores on hybrid CPUs; logical cores are a fallback.
#[cfg(target_os = "windows")]
pub fn performance_cores() -> Option<u32> {
    let physical = System::physical_core_count().ok().filter(|n| *n > 0);
    let count = physical.or_else(|| {
        let mut system = System::new().ok()?;
        system.refresh_cpu_all();
        Some(system.cpus().len()).filter(|n| *n > 0)
    })?;
    u32::try_from(count).ok()
}

/// Number of performance cores (`hw.perflevel0.physicalcpu`), used as the default thread count.
#[cfg(not(target_os = "windows"))]
pub fn performance_cores() -> Option<u32> {
    sysctl::sysctl_u64("hw.perflevel0.physicalcpu")
        .ok()
        .and_then(|n| u32::try_from(n).ok())
        .filter(|n| *n > 0)
}

/// Physical arrangement of system and accelerator memory.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum MemoryTopology {
    /// A shared memory pool, with a conservative accelerator budget.
    Unified {
        /// Total shared RAM.
        #[ts(type = "number")]
        total_bytes: u64,
        /// Capacity available to the model estimator.
        #[ts(type = "number")]
        usable_bytes: u64,
    },
    /// Independent system and accelerator memory pools.
    Discrete {
        /// System RAM capacity.
        #[ts(type = "number")]
        ram_bytes: u64,
        /// Dedicated GPU memory capacity.
        #[ts(type = "number")]
        vram_bytes: u64,
    },
    /// System memory without a dedicated accelerator.
    CpuOnly {
        /// System RAM capacity.
        #[ts(type = "number")]
        ram_bytes: u64,
    },
}

/// An accelerator visible to the inference backend.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct GpuDevice {
    /// Device name reported by the backend.
    pub name: String,
    /// Backend-reported memory in bytes, which may be shared on an integrated GPU.
    #[ts(type = "number")]
    pub total_bytes: u64,
    /// Backend-reported free memory in bytes. May equal the total without a driver budget.
    #[ts(type = "number")]
    pub free_bytes: u64,
    /// Whether this device has dedicated memory.
    pub dedicated: bool,
}

/// Static description of the machine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct HardwareProfile {
    /// Physical memory configuration.
    pub memory_topology: MemoryTopology,
    /// Marketing machine name, e.g. "MacBook Pro".
    pub machine_name: String,
    /// Model identifier, e.g. "Mac15,7".
    pub model_identifier: String,
    /// CPU brand string, e.g. "Apple M3 Pro".
    pub chip_name: String,
    /// Performance core count on macOS, or the default inference thread count on Windows.
    pub cpu_performance_cores: u32,
    /// Efficiency core count.
    pub cpu_efficiency_cores: u32,
    /// Accelerators reported by the inference backend.
    #[serde(default)]
    pub gpu_devices: Vec<GpuDevice>,
    /// GPU core count, when known.
    pub gpu_cores: Option<u32>,
    /// Bandwidth in GB/s for the memory used by the current estimator.
    pub memory_bandwidth_gbps: Option<f64>,
    /// System RAM bandwidth in GB/s when VRAM is a separate memory pool.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub system_memory_bandwidth_gbps: Option<f64>,
    /// Operating system name, e.g. "macOS".
    pub os_name: String,
    /// Operating system version, e.g. "15.1".
    pub os_version: String,
}

impl HardwareProfile {
    /// System RAM capacity, including the shared pool on unified systems.
    pub fn total_memory_bytes(&self) -> u64 {
        match self.memory_topology {
            MemoryTopology::Unified { total_bytes, .. } => total_bytes,
            MemoryTopology::Discrete { ram_bytes, .. } | MemoryTopology::CpuOnly { ram_bytes } => {
                ram_bytes
            }
        }
    }

    /// Static capacity used by the current single-pool model estimator.
    pub fn usable_bytes(&self) -> u64 {
        match self.memory_topology {
            MemoryTopology::Unified { usable_bytes, .. } => usable_bytes,
            MemoryTopology::Discrete { vram_bytes, .. } => vram_bytes,
            MemoryTopology::CpuOnly { ram_bytes } => ram_bytes,
        }
    }

    /// Live budget for system RAM. Dedicated VRAM uses its static capacity until a VRAM
    /// snapshot is available, since system RAM availability does not constrain that pool.
    pub fn effective_budget(&self, snapshot: &MemorySnapshot, loaded_model_bytes: u64) -> u64 {
        match self.memory_topology {
            MemoryTopology::Discrete { vram_bytes, .. } => vram_bytes,
            _ => effective_budget(self.usable_bytes(), snapshot, loaded_model_bytes),
        }
    }
}

/// Live memory state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct MemorySnapshot {
    /// Memory currently available.
    #[ts(type = "number")]
    pub available_bytes: u64,
    /// Memory currently used.
    #[ts(type = "number")]
    pub used_bytes: u64,
}

impl MemorySnapshot {
    /// Reads the current memory state (refreshed on every call).
    ///
    /// If the system cannot be queried, reports zero memory (the most
    /// conservative reading) and logs a warning.
    pub fn current() -> Self {
        let mut sys = match System::new() {
            Ok(sys) => sys,
            Err(e) => {
                tracing::warn!("cannot read system memory: {e}");
                return Self {
                    available_bytes: 0,
                    used_bytes: 0,
                };
            }
        };
        sys.refresh_memory();
        Self {
            available_bytes: sys.available_memory(),
            used_bytes: sys.used_memory(),
        }
    }
}

/// `min(usable_bytes, available + loaded_model_bytes)`, saturating.
pub fn effective_budget(
    usable_bytes: u64,
    snapshot: &MemorySnapshot,
    loaded_model_bytes: u64,
) -> u64 {
    usable_bytes.min(snapshot.available_bytes.saturating_add(loaded_model_bytes))
}

/// Raw macOS values gathered from the system, before they are turned into a [`HardwareProfile`].
#[derive(Debug, Clone)]
pub struct RawHardware {
    /// `hw.model`
    pub model_identifier: String,
    /// `machdep.cpu.brand_string`
    pub chip_name: String,
    /// `hw.perflevel0.physicalcpu`
    pub cpu_performance_cores: u32,
    /// `hw.perflevel1.physicalcpu`
    pub cpu_efficiency_cores: u32,
    /// `hw.memsize`
    pub total_memory_bytes: u64,
    /// `kern.osproductversion`
    pub macos_version: String,
    /// `system_profiler` output.
    pub profiler: ProfilerInfo,
    /// Metal working set, `None` when Metal is unavailable.
    pub gpu_working_set_bytes: Option<u64>,
}

impl HardwareProfile {
    /// Builds a unified-memory profile from raw macOS values (pure, unit-testable).
    ///
    /// When Metal is unavailable, the working set falls back to Metal's usual default:
    /// 2/3 of memory up to 36 GiB, 3/4 above.
    pub fn from_raw(raw: RawHardware) -> Self {
        let chip = parse_chip_name(&raw.chip_name);
        let gpu_cores = raw.profiler.gpu_cores;
        let working_set = raw.gpu_working_set_bytes.unwrap_or_else(|| {
            const GIB36: u64 = 36 * 1024 * 1024 * 1024;
            if raw.total_memory_bytes <= GIB36 {
                raw.total_memory_bytes / 3 * 2
            } else {
                raw.total_memory_bytes / 4 * 3
            }
        });
        Self {
            memory_topology: MemoryTopology::Unified {
                total_bytes: raw.total_memory_bytes,
                usable_bytes: working_set,
            },
            machine_name: raw
                .profiler
                .machine_name
                .unwrap_or_else(|| "Mac".to_string()),
            model_identifier: raw.model_identifier,
            memory_bandwidth_gbps: chip.and_then(|c| memory_bandwidth_gbps(c, gpu_cores)),
            system_memory_bandwidth_gbps: None,
            chip_name: raw.chip_name,
            cpu_performance_cores: raw.cpu_performance_cores,
            cpu_efficiency_cores: raw.cpu_efficiency_cores,
            gpu_cores,
            gpu_devices: Vec::new(),
            os_name: "macOS".into(),
            os_version: raw.macos_version,
        }
    }
}

/// Source of hardware information; a trait so detection can be mocked.
pub trait HardwareDetector: Send + Sync {
    /// Detects the hardware (blocking, may take ~1 s).
    fn detect(&self) -> Result<HardwareProfile, HardwareError>;
}

/// Detector that queries the real machine.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemDetector;

impl HardwareDetector for SystemDetector {
    #[cfg(target_os = "macos")]
    fn detect(&self) -> Result<HardwareProfile, HardwareError> {
        let u32_of = |name: &str| sysctl::sysctl_u64(name).map(|v| v as u32);
        let raw = RawHardware {
            model_identifier: sysctl::sysctl_string("hw.model")?,
            chip_name: sysctl::sysctl_string("machdep.cpu.brand_string")?,
            cpu_performance_cores: u32_of("hw.perflevel0.physicalcpu").unwrap_or(0),
            cpu_efficiency_cores: u32_of("hw.perflevel1.physicalcpu").unwrap_or(0),
            total_memory_bytes: sysctl::sysctl_u64("hw.memsize")?,
            macos_version: sysctl::sysctl_string("kern.osproductversion")?,
            profiler: profiler::run_profiler().unwrap_or_default(),
            gpu_working_set_bytes: metal::recommended_max_working_set_size().ok(),
        };
        Ok(HardwareProfile::from_raw(raw))
    }

    #[cfg(target_os = "windows")]
    fn detect(&self) -> Result<HardwareProfile, HardwareError> {
        WindowsDetector(default_sidecar_path()).detect()
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    fn detect(&self) -> Result<HardwareProfile, HardwareError> {
        Err(HardwareError::Unsupported)
    }
}

#[cfg(any(windows, test))]
fn largest_dedicated_gpu(devices: &[GpuDevice]) -> Option<&GpuDevice> {
    devices
        .iter()
        .filter(|gpu| gpu.dedicated)
        .max_by_key(|gpu| gpu.total_bytes)
}

/// Windows detector configured with the same sidecar used for inference.
#[cfg(target_os = "windows")]
struct WindowsDetector(std::path::PathBuf);

#[cfg(target_os = "windows")]
impl HardwareDetector for WindowsDetector {
    fn detect(&self) -> Result<HardwareProfile, HardwareError> {
        let mut system = System::new().map_err(|e| HardwareError::Parse(e.to_string()))?;
        system.refresh_memory();
        system.refresh_cpu_all();
        let ram = system.total_memory();
        if ram == 0 {
            return Err(HardwareError::Parse("system RAM is unavailable".into()));
        }
        let gpu_devices = device_list::detect(&self.0)?;
        let selected_gpu = largest_dedicated_gpu(&gpu_devices);
        let vram = selected_gpu.map(|gpu| gpu.total_bytes);
        let ram_bandwidth = windows_memory::detect_bandwidth_gbps();
        let bandwidth = match selected_gpu {
            Some(gpu) => gpu_memory_bandwidth_gbps(&gpu.name),
            None => ram_bandwidth,
        };
        let chip_name = system
            .cpus()
            .first()
            .map(|cpu| cpu.brand().to_owned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Unknown CPU".into());
        Ok(HardwareProfile {
            memory_topology: match vram {
                Some(vram_bytes) => MemoryTopology::Discrete {
                    ram_bytes: ram,
                    vram_bytes,
                },
                None => MemoryTopology::CpuOnly { ram_bytes: ram },
            },
            machine_name: System::host_name().unwrap_or_else(|_| "Windows PC".into()),
            model_identifier: String::new(),
            chip_name,
            cpu_performance_cores: performance_cores().unwrap_or(0),
            cpu_efficiency_cores: 0,
            gpu_devices,
            gpu_cores: None,
            memory_bandwidth_gbps: bandwidth,
            system_memory_bandwidth_gbps: if vram.is_some() { ram_bandwidth } else { None },
            os_name: "Windows".into(),
            os_version: System::os_version().unwrap_or_default(),
        })
    }
}

#[cfg(windows)]
fn default_sidecar_path() -> std::path::PathBuf {
    std::env::var_os("NIDO_LLAMA_SERVER")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::current_exe().ok().and_then(|p| {
                p.parent()
                    .map(|d| d.join(format!("llama-server{}", std::env::consts::EXE_SUFFIX)))
            })
        })
        .unwrap_or_else(|| {
            std::path::PathBuf::from(format!("llama-server{}", std::env::consts::EXE_SUFFIX))
        })
}

/// Detects hardware once, caches it, and offers [`rescan`](Self::rescan).
pub struct HardwareService {
    detector: Arc<dyn HardwareDetector>,
    cache: Mutex<Option<Arc<HardwareProfile>>>,
}

impl HardwareService {
    /// Creates a service around a detector.
    pub fn new(detector: Arc<dyn HardwareDetector>) -> Self {
        Self {
            detector,
            cache: Mutex::new(None),
        }
    }

    /// Creates a service that queries the real machine.
    pub fn system() -> Self {
        Self::new(Arc::new(SystemDetector))
    }

    /// Creates a system service using the specified inference sidecar for device discovery.
    pub fn system_with_sidecar(path: std::path::PathBuf) -> Self {
        #[cfg(target_os = "windows")]
        {
            Self::new(Arc::new(WindowsDetector(path)))
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = path;
            Self::new(Arc::new(SystemDetector))
        }
    }

    /// Returns the cached profile, detecting on a blocking thread on first use.
    pub async fn profile(&self) -> Result<Arc<HardwareProfile>, HardwareError> {
        if let Some(p) = self.cached() {
            return Ok(p);
        }
        self.rescan().await
    }

    /// Forces a fresh detection and updates the cache.
    pub async fn rescan(&self) -> Result<Arc<HardwareProfile>, HardwareError> {
        let detector = Arc::clone(&self.detector);
        let profile = tokio::task::spawn_blocking(move || detector.detect())
            .await
            .map_err(|e| HardwareError::Task(e.to_string()))??;
        tracing::info!(
            chip = %profile.chip_name,
            memory_bytes = profile.total_memory_bytes(),
            "hardware detected"
        );
        let profile = Arc::new(profile);
        if let Ok(mut guard) = self.cache.lock() {
            *guard = Some(Arc::clone(&profile));
        }
        Ok(profile)
    }

    fn cached(&self) -> Option<Arc<HardwareProfile>> {
        self.cache.lock().ok().and_then(|g| g.clone())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    const GIB: u64 = 1024 * 1024 * 1024;

    fn raw(chip: &str, mem: u64, gpu_cores: Option<u32>, ws: Option<u64>) -> RawHardware {
        RawHardware {
            model_identifier: "Mac15,7".into(),
            chip_name: chip.into(),
            cpu_performance_cores: 6,
            cpu_efficiency_cores: 6,
            total_memory_bytes: mem,
            macos_version: "15.1".into(),
            profiler: ProfilerInfo {
                machine_name: Some("MacBook Pro".into()),
                gpu_cores,
            },
            gpu_working_set_bytes: ws,
        }
    }

    #[test]
    fn profile_from_raw_known_chip() {
        let p = HardwareProfile::from_raw(raw("Apple M3 Pro", 36 * GIB, Some(18), Some(27 * GIB)));
        assert_eq!(parse_chip_name(&p.chip_name).unwrap().generation, 3);
        assert_eq!(p.memory_bandwidth_gbps, Some(150.0));
        assert_eq!(p.usable_bytes(), 27 * GIB);
        assert_eq!(p.machine_name, "MacBook Pro");
    }

    #[test]
    fn profile_unknown_chip_has_no_bandwidth() {
        let p = HardwareProfile::from_raw(raw("Apple M99 Mega", 16 * GIB, None, None));
        assert!(parse_chip_name(&p.chip_name).is_none());
        assert!(p.memory_bandwidth_gbps.is_none());
    }

    #[test]
    fn working_set_fallback() {
        let small = HardwareProfile::from_raw(raw("Apple M1", 16 * GIB, None, None));
        assert_eq!(small.usable_bytes(), 16 * GIB / 3 * 2);
        let large = HardwareProfile::from_raw(raw("Apple M2 Max", 64 * GIB, Some(38), None));
        assert_eq!(large.usable_bytes(), 48 * GIB);
    }

    #[test]
    fn budget_math() {
        let snap = MemorySnapshot {
            available_bytes: 10 * GIB,
            used_bytes: 0,
        };
        // Limited by available memory.
        assert_eq!(effective_budget(24 * GIB, &snap, 0), 10 * GIB);
        // A loaded model is freed before loading another.
        assert_eq!(effective_budget(24 * GIB, &snap, 5 * GIB), 15 * GIB);
        // Limited by the Metal working set.
        assert_eq!(effective_budget(12 * GIB, &snap, 5 * GIB), 12 * GIB);
        // No overflow.
        assert_eq!(effective_budget(u64::MAX, &snap, u64::MAX), u64::MAX);
    }

    struct MockDetector(MemoryTopology);

    impl HardwareDetector for MockDetector {
        fn detect(&self) -> Result<HardwareProfile, HardwareError> {
            Ok(HardwareProfile {
                memory_topology: self.0.clone(),
                machine_name: "Test PC".into(),
                model_identifier: "test-pc".into(),
                chip_name: "Test CPU".into(),
                cpu_performance_cores: 8,
                cpu_efficiency_cores: 0,
                gpu_devices: Vec::new(),
                gpu_cores: None,
                memory_bandwidth_gbps: None,
                system_memory_bandwidth_gbps: None,
                os_name: "Windows".into(),
                os_version: "11".into(),
            })
        }
    }

    #[tokio::test]
    async fn mock_detector_supports_discrete_and_cpu_only_memory() {
        let snapshot = MemorySnapshot {
            available_bytes: 4 * GIB,
            used_bytes: 28 * GIB,
        };
        let discrete = MemoryTopology::Discrete {
            ram_bytes: 32 * GIB,
            vram_bytes: 12 * GIB,
        };
        let cpu_only = MemoryTopology::CpuOnly {
            ram_bytes: 32 * GIB,
        };
        for (topology, usable, live) in [
            (discrete, 12 * GIB, 12 * GIB),
            (cpu_only, 32 * GIB, 4 * GIB),
        ] {
            let service = HardwareService::new(Arc::new(MockDetector(topology.clone())));
            let profile = service.profile().await.unwrap();
            assert_eq!(profile.memory_topology, topology);
            assert_eq!(profile.total_memory_bytes(), 32 * GIB);
            assert_eq!(profile.usable_bytes(), usable);
            assert_eq!(profile.effective_budget(&snapshot, 0), live);
        }
    }

    #[test]
    fn discrete_profile_exposes_ram_bandwidth_without_assuming_vram_bandwidth() {
        let mut profile = MockDetector(MemoryTopology::Discrete {
            ram_bytes: 32 * GIB,
            vram_bytes: 8 * GIB,
        })
        .detect()
        .unwrap();
        profile.system_memory_bandwidth_gbps = Some(89.6);

        let env = crate::estimate::EstimateEnv::from_profile(&profile, None, 0);
        assert_eq!(env.bandwidth_gbps, Some(89.6));
        let gpu = env.discrete.unwrap();
        assert_eq!(gpu.budget_bytes, 8 * GIB);
        assert_eq!(gpu.bandwidth_gbps, None);
    }

    struct Counting(AtomicUsize);
    impl HardwareDetector for Counting {
        fn detect(&self) -> Result<HardwareProfile, HardwareError> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok(HardwareProfile::from_raw(raw(
                "Apple M1",
                8 * GIB,
                Some(8),
                Some(5 * GIB),
            )))
        }
    }

    #[tokio::test]
    async fn service_caches_and_rescans() {
        let det = Arc::new(Counting(AtomicUsize::new(0)));
        let svc = HardwareService::new(det.clone());
        svc.profile().await.unwrap();
        svc.profile().await.unwrap();
        assert_eq!(det.0.load(Ordering::SeqCst), 1);
        svc.rescan().await.unwrap();
        assert_eq!(det.0.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn estimate_environment_uses_independent_ram_bandwidth() {
        let detector = MockDetector(MemoryTopology::Discrete {
            ram_bytes: 32 * GIB,
            vram_bytes: 12 * GIB,
        });
        let mut profile = detector.detect().unwrap();
        profile.memory_bandwidth_gbps = Some(512.0);
        profile.system_memory_bandwidth_gbps = Some(89.6);

        let env = crate::estimate::EstimateEnv::from_profile(&profile, None, 0);
        assert_eq!(env.bandwidth_gbps, profile.system_memory_bandwidth_gbps);
        assert_eq!(
            env.discrete.unwrap().bandwidth_gbps,
            profile.memory_bandwidth_gbps
        );
    }

    #[test]
    fn bandwidth_uses_the_same_gpu_as_the_memory_budget() {
        let devices = vec![
            GpuDevice {
                name: "NVIDIA GeForce RTX 3090".into(),
                total_bytes: 24,
                free_bytes: 20,
                dedicated: true,
            },
            GpuDevice {
                name: "AMD Radeon RX 7900 XT".into(),
                total_bytes: 20,
                free_bytes: 19,
                dedicated: true,
            },
            GpuDevice {
                name: "integrated".into(),
                total_bytes: 64,
                free_bytes: 40,
                dedicated: false,
            },
        ];
        let selected = largest_dedicated_gpu(&devices).unwrap();
        assert_eq!(selected.total_bytes, 24);
        assert_eq!(gpu_memory_bandwidth_gbps(&selected.name), Some(936.0));
        assert!(largest_dedicated_gpu(&devices[2..]).is_none());
    }

    #[test]
    fn snapshot_is_plausible() {
        let s = MemorySnapshot::current();
        assert!(s.used_bytes > 0);
    }
}
