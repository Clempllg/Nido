//! Reads kernel values through the `sysctl` command-line tool.
//!
//! The spec suggests `sysctlbyname` through `libc`; that requires `unsafe`, which the project
//! forbids, so values are read by spawning `/usr/sbin/sysctl -n <name>` instead.

use std::process::Command;

use super::HardwareError;

/// Reads a sysctl value as a trimmed string.
pub fn sysctl_string(name: &str) -> Result<String, HardwareError> {
    let output = Command::new("/usr/sbin/sysctl")
        .arg("-n")
        .arg(name)
        .output()
        .map_err(|e| HardwareError::Command {
            command: format!("sysctl -n {name}"),
            source: e,
        })?;
    if !output.status.success() {
        return Err(HardwareError::Sysctl(name.to_string()));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// Reads a sysctl value as an unsigned integer.
pub fn sysctl_u64(name: &str) -> Result<u64, HardwareError> {
    parse_u64(name, &sysctl_string(name)?)
}

fn parse_u64(name: &str, value: &str) -> Result<u64, HardwareError> {
    value
        .trim()
        .parse()
        .map_err(|_| HardwareError::Parse(format!("sysctl {name} is not an integer: {value:?}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_integers() {
        assert_eq!(parse_u64("x", "42\n").unwrap(), 42);
        assert!(parse_u64("x", "abc").is_err());
    }
}
