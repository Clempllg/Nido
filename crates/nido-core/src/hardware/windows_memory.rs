//! Configured DIMM speeds and channel locators from Windows firmware inventory.

use std::collections::BTreeSet;

use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Dimm {
    configured_clock_speed: Option<u32>,
    device_locator: Option<String>,
    bank_label: Option<String>,
}

#[cfg(windows)]
pub(super) fn detect_bandwidth_gbps() -> Option<f64> {
    use std::{os::windows::process::CommandExt, process::Command};

    // Keep the query identical to the validation inventory and only collect fields needed here.
    let script = "
        $ErrorActionPreference = 'Stop'
        [Console]::OutputEncoding = [System.Text.Encoding]::UTF8
        $dimms = @(Get-CimInstance Win32_PhysicalMemory -OperationTimeoutSec 5 |
            Select-Object ConfiguredClockSpeed, DeviceLocator, BankLabel)
        ConvertTo-Json -InputObject $dimms -Compress
    ";
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let output = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    bandwidth_gbps(&serde_json::from_slice::<Vec<Dimm>>(&output.stdout).ok()?)
}

fn bandwidth_gbps(dimms: &[Dimm]) -> Option<f64> {
    // All DIMMs must report the same nonzero configured rate.
    let speed = dimms
        .first()?
        .configured_clock_speed
        .filter(|&mtps| mtps > 0)?;
    let mut channels = BTreeSet::new();
    for dimm in dimms {
        if dimm.configured_clock_speed != Some(speed) {
            return None;
        }
        let device = dimm
            .device_locator
            .as_deref()
            .unwrap_or_default()
            .to_ascii_lowercase();
        let bank = dimm
            .bank_label
            .as_deref()
            .unwrap_or_default()
            .to_ascii_lowercase();
        let channel = locator_id(&device, "channel").or_else(|| locator_id(&bank, "channel"));
        let controller =
            locator_id(&device, "controller").or_else(|| locator_id(&bank, "controller"));
        if controller.is_none() && channel.is_none() {
            return None;
        }
        let inserted = channels.insert((controller.map(str::to_owned), channel.map(str::to_owned)));
        if !inserted && channel.is_none() {
            // Multiple DIMMs on a controller without channel labels may share a channel.
            return None;
        }
    }
    // Mixed labels can identify the same channel in different ways. A controller-only
    // inventory gives a channel count only when each controller has one populated DIMM.
    if channels.iter().any(|(controller, _)| controller.is_some())
        && channels.iter().any(|(controller, _)| controller.is_none())
        || channels.iter().any(|(_, channel)| channel.is_some())
            && channels.iter().any(|(_, channel)| channel.is_none())
    {
        return None;
    }
    Some(f64::from(speed) * 8.0 * channels.len() as f64 / 1000.0)
}

fn locator_id<'a>(label: &'a str, prefix: &str) -> Option<&'a str> {
    // Firmware examples include Controller0-ChannelA-DIMM0 and Channel A.
    // Generic bank or DIMM numbers describe sockets and cannot establish channel count.
    let mut parts = label
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|part| !part.is_empty());
    while let Some(part) = parts.next() {
        if let Some(id) = part.strip_prefix(prefix) {
            let id = if id.is_empty() { parts.next()? } else { id };
            if id.len() == 1 || id.bytes().all(|c| c.is_ascii_digit()) {
                return Some(id);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dimm(locator: &str, speed: Option<u32>) -> Dimm {
        Dimm {
            configured_clock_speed: speed,
            device_locator: Some(locator.into()),
            bank_label: None,
        }
    }

    #[test]
    fn dual_channel_uses_configured_transfer_rate() {
        let dimms = [
            dimm("Controller0-ChannelA-DIMM0", Some(5600)),
            dimm("Controller1-ChannelA-DIMM0", Some(5600)),
        ];
        assert_eq!(bandwidth_gbps(&dimms), Some(89.6));
    }

    #[test]
    fn two_dimms_on_one_channel_count_once() {
        let dimms = [
            dimm("ChannelA-DIMM0", Some(5600)),
            dimm("ChannelA-DIMM1", Some(5600)),
        ];
        assert_eq!(bandwidth_gbps(&dimms), Some(44.8));
    }

    #[test]
    fn controller_only_labels_require_one_populated_dimm_per_controller() {
        let dimms = [
            dimm("Controller 0 DIMM 0", Some(5600)),
            dimm("Controller 1 DIMM 0", Some(5600)),
        ];
        assert_eq!(bandwidth_gbps(&dimms), Some(89.6));
        let dimms = [
            dimm("Controller 0 DIMM 0", Some(5600)),
            dimm("Controller 0 DIMM 1", Some(5600)),
        ];
        assert_eq!(bandwidth_gbps(&dimms), None);
    }

    #[test]
    fn missing_or_inconsistent_inventory_leaves_bandwidth_unknown() {
        assert_eq!(bandwidth_gbps(&[]), None);
        for unknown_speed in [None, Some(0), Some(4800)] {
            let dimms = [
                dimm("Channel A DIMM 0", Some(5600)),
                dimm("Channel B DIMM 0", unknown_speed),
            ];
            assert_eq!(bandwidth_gbps(&dimms), None);
        }
        assert_eq!(bandwidth_gbps(&[dimm("DIMM 0", Some(5600))]), None);
    }
}
