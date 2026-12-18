//! Metal queries.

use objc2_metal::{MTLCreateSystemDefaultDevice, MTLDevice};

use super::HardwareError;

/// Returns the system default Metal device's `recommendedMaxWorkingSetSize` in bytes.
pub fn recommended_max_working_set_size() -> Result<u64, HardwareError> {
    let device = MTLCreateSystemDefaultDevice().ok_or(HardwareError::NoMetalDevice)?;
    Ok(device.recommendedMaxWorkingSetSize())
}
