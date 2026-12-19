//! `system_profiler -json` parsing. The command is slow (~0.5-1 s): run it on a blocking thread.

use serde_json::Value;

use super::HardwareError;

/// Information extracted from `system_profiler`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProfilerInfo {
    /// Marketing machine name, e.g. "MacBook Pro".
    pub machine_name: Option<String>,
    /// Number of GPU cores (`sppci_cores`).
    pub gpu_cores: Option<u32>,
}

/// Runs `system_profiler SPHardwareDataType SPDisplaysDataType -json` and parses the output.
#[cfg(target_os = "macos")]
pub fn run_profiler() -> Result<ProfilerInfo, HardwareError> {
    let output = std::process::Command::new("/usr/sbin/system_profiler")
        .args(["SPHardwareDataType", "SPDisplaysDataType", "-json"])
        .output()
        .map_err(|e| HardwareError::Command {
            command: "system_profiler".into(),
            source: e,
        })?;
    if !output.status.success() {
        return Err(HardwareError::Parse("system_profiler failed".into()));
    }
    parse_profiler_json(&String::from_utf8_lossy(&output.stdout))
}

/// Parses the JSON printed by `system_profiler`.
pub fn parse_profiler_json(json: &str) -> Result<ProfilerInfo, HardwareError> {
    let root: Value = serde_json::from_str(json)
        .map_err(|e| HardwareError::Parse(format!("invalid system_profiler JSON: {e}")))?;
    let machine_name = root
        .pointer("/SPHardwareDataType/0/machine_name")
        .and_then(Value::as_str)
        .map(str::to_string);
    let gpu_cores = root
        .get("SPDisplaysDataType")
        .and_then(Value::as_array)
        .and_then(|gpus| {
            gpus.iter()
                .find_map(|g| g.get("sppci_cores").and_then(cores_value))
        });
    Ok(ProfilerInfo {
        machine_name,
        gpu_cores,
    })
}

fn cores_value(v: &Value) -> Option<u32> {
    match v {
        Value::String(s) => s.trim().parse().ok(),
        Value::Number(n) => n.as_u64().and_then(|n| u32::try_from(n).ok()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_real_shape() {
        let json = r#"{
          "SPHardwareDataType": [{"machine_name": "MacBook Pro", "chip_type": "Apple M5 Pro"}],
          "SPDisplaysDataType": [{"_name": "Apple M5 Pro", "sppci_cores": "16"}]
        }"#;
        let info = parse_profiler_json(json).unwrap();
        assert_eq!(info.machine_name.as_deref(), Some("MacBook Pro"));
        assert_eq!(info.gpu_cores, Some(16));
    }

    #[test]
    fn tolerates_missing_fields() {
        let info = parse_profiler_json("{}").unwrap();
        assert_eq!(info, ProfilerInfo::default());
        let info = parse_profiler_json(r#"{"SPDisplaysDataType":[{"sppci_cores": 10}]}"#).unwrap();
        assert_eq!(info.gpu_cores, Some(10));
    }

    #[test]
    fn rejects_garbage() {
        assert!(parse_profiler_json("not json").is_err());
    }
}
