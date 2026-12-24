//! Device names and memory come from the sidecar. Vulkan supplies the device type, which
//! llama-server's list omits even though it changes what the reported memory represents.

use super::HardwareError;

const MIB: u64 = 1024 * 1024;

#[derive(Debug, PartialEq, Eq)]
struct ListedDevice<'a> {
    id: &'a str,
    name: &'a str,
    total_bytes: u64,
    free_bytes: u64,
}

fn parse(output: &str) -> Result<Vec<ListedDevice<'_>>, HardwareError> {
    let (_, rows) = output
        .split_once("Available devices:")
        .ok_or_else(|| HardwareError::Parse("llama-server device list has no header".into()))?;
    if rows.trim() == "(none)" {
        return Ok(Vec::new());
    }
    let devices = rows
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(parse_row)
        .collect::<Result<Vec<_>, _>>()?;
    if devices.is_empty() {
        return Err(HardwareError::Parse(
            "llama-server device list is empty".into(),
        ));
    }
    Ok(devices)
}

fn parse_row(row: &str) -> Result<ListedDevice<'_>, HardwareError> {
    let invalid = || HardwareError::Parse(format!("invalid llama-server device row: {row}"));
    let (id, description) = row.trim().split_once(": ").ok_or_else(invalid)?;
    let (name, memory) = description.rsplit_once(" (").ok_or_else(invalid)?;
    let (total, free) = memory
        .strip_suffix(" MiB free)")
        .and_then(|memory| memory.split_once(" MiB, "))
        .ok_or_else(invalid)?;
    let bytes = |value: &str| {
        value
            .parse::<u64>()
            .ok()
            .and_then(|mib| mib.checked_mul(MIB))
            .ok_or_else(invalid)
    };
    Ok(ListedDevice {
        id,
        name,
        total_bytes: bytes(total)?,
        free_bytes: bytes(free)?,
    })
}

#[cfg(windows)]
pub(super) fn detect(path: &std::path::Path) -> Result<Vec<super::GpuDevice>, HardwareError> {
    use std::{os::windows::process::CommandExt, process::Command};

    use vulkano::{
        device::physical::PhysicalDeviceType,
        instance::{Instance, InstanceCreateInfo},
        VulkanLibrary,
    };

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let output = Command::new(path)
        .arg("--list-devices")
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|source| HardwareError::Command {
            command: format!("{} --list-devices", path.display()),
            source,
        })?;
    if !output.status.success() {
        return Err(HardwareError::Parse(format!(
            "llama-server --list-devices failed ({}): {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let devices: Vec<_> = parse(&stdout)?
        .into_iter()
        .filter(|device| {
            device
                .id
                .strip_prefix("Vulkan")
                .is_some_and(|id| id.parse::<usize>().is_ok())
        })
        .collect();
    if devices.is_empty() {
        return Ok(Vec::new());
    }

    let enumeration_error = |error: &dyn std::fmt::Display| {
        HardwareError::Parse(format!("could not enumerate Vulkan GPU types: {error}"))
    };
    let library = VulkanLibrary::new().map_err(|error| enumeration_error(&error))?;
    let instance = Instance::new(library, InstanceCreateInfo::default())
        .map_err(|error| enumeration_error(&error))?;
    let physical_devices: Vec<_> = instance
        .enumerate_physical_devices()
        .map_err(|error| enumeration_error(&error))?
        .collect();

    devices
        .into_iter()
        .map(|device| {
            let dedicated = is_dedicated(
                device.name,
                physical_devices.iter().map(|physical| {
                    let props = physical.properties();
                    (
                        props.device_name.as_str(),
                        props.device_type == PhysicalDeviceType::DiscreteGpu,
                    )
                }),
            )?;
            Ok(super::GpuDevice {
                name: device.name.into(),
                total_bytes: device.total_bytes,
                free_bytes: device.free_bytes,
                dedicated,
            })
        })
        .collect()
}

#[cfg(any(windows, test))]
fn is_dedicated<'a>(
    name: &str,
    physical: impl IntoIterator<Item = (&'a str, bool)>,
) -> Result<bool, HardwareError> {
    let mut matching = physical
        .into_iter()
        .filter_map(|(candidate, dedicated)| (candidate == name).then_some(dedicated));
    match matching.next() {
        Some(dedicated) if matching.all(|candidate| candidate == dedicated) => Ok(dedicated),
        _ => Err(HardwareError::Parse(format!(
            "could not identify the Vulkan memory topology for {name}"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_pinned_macos_capture() {
        // Recorded on an Apple M5 Pro from b13263 (0c3b205), for the common row format.
        let devices = parse(include_str!(
            "../../tests/fixtures/devices-b13263-macos.txt"
        ))
        .unwrap();
        assert_eq!(devices.len(), 2);
        assert_eq!(
            devices[0],
            ListedDevice {
                id: "MTL0",
                name: "Apple M5 Pro",
                total_bytes: 38_338 * MIB,
                free_bytes: 38_338 * MIB,
            }
        );
        assert_eq!(devices[1].id, "BLAS");
        assert_eq!(devices[1].total_bytes, 0);
    }

    #[test]
    fn parses_pinned_windows_capture_without_a_compatible_gpu() {
        // Windows Server 2025, Microsoft Hyper-V Video, CI diagnostic run 50555619725.
        let stdout = include_str!("../../tests/fixtures/devices-b13263-windows-hyperv.txt");
        assert!(parse(stdout).unwrap().is_empty());
    }

    #[test]
    fn windows_laptop_capture_keeps_the_integrated_gpu_out_of_vram() {
        // Windows 11, RTX 5070 Laptop GPU plus Intel integrated graphics, Vulkan sidecar.
        let listed = parse(include_str!(
            "../../tests/fixtures/llama-server/windows-rtx5070-laptop-list-devices.stdout.txt"
        ))
        .unwrap();
        let nvidia = "NVIDIA GeForce RTX 5070 Laptop GPU";
        let intel = "Intel(R) RaptorLake-S Mobile Graphics Controller";
        assert_eq!(
            listed,
            [
                ListedDevice {
                    id: "Vulkan0",
                    name: nvidia,
                    total_bytes: 7891 * MIB,
                    free_bytes: 7123 * MIB,
                },
                ListedDevice {
                    id: "Vulkan1",
                    name: intel,
                    total_bytes: 16_245 * MIB,
                    free_bytes: 15_477 * MIB,
                },
            ]
        );

        // Device types as reported by `vulkaninfo --summary` on the same machine.
        let types = [(nvidia, true), (intel, false)];
        let devices: Vec<_> = listed
            .iter()
            .map(|device| crate::hardware::GpuDevice {
                name: device.name.into(),
                total_bytes: device.total_bytes,
                free_bytes: device.free_bytes,
                dedicated: is_dedicated(device.name, types).unwrap(),
            })
            .collect();
        assert!(!devices[1].dedicated);
        // The integrated GPU reports more memory but must not be selected as VRAM.
        let selected = crate::hardware::largest_dedicated_gpu(&devices).unwrap();
        assert_eq!(selected.name, nvidia);
        assert_eq!(selected.total_bytes, 7891 * MIB);
    }

    #[test]
    fn missing_or_truncated_output_does_not_report_no_gpu() {
        assert!(parse("").is_err());
        assert!(parse("Available devices:\r\n").is_err());
        assert!(parse("Available devices:\n  Vulkan0: ").is_err());
    }

    #[test]
    fn uses_type_only_when_matching_vulkan_names_agree() {
        assert!(is_dedicated("same", [("same", true), ("same", true)]).unwrap());
        assert!(!is_dedicated("same", [("same", false), ("different", true)]).unwrap());
        assert!(is_dedicated("same", [("same", true), ("same", false)]).is_err());
        assert!(is_dedicated("same", [("different", true)]).is_err());
    }
}
