//! Realistic battery state controller for late-boot (`service` stage).
//!
//! Neutralizes emulator battery signatures such as ADT's `always_full_charging_battery`
//! (`level == 100 && plugged != 0`) using Android's standard `cmd battery` Binder interface.

use serde::{Deserialize, Serialize};

pub const DEFAULT_BATTERY_LEVEL: u32 = 78;
pub const DEFAULT_BATTERY_TEMP_TENTHS_C: u32 = 312; // 31.2 °C

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BatterySpoofReport {
    pub applied: bool,
    pub level: u32,
    pub temp_tenths_c: u32,
    pub status: &'static str,
    pub warnings: Vec<String>,
}

/// Clamps a configured battery level into a realistic discharging range (`15..=95`).
pub fn sanitize_battery_level(level: Option<u32>) -> u32 {
    level.unwrap_or(DEFAULT_BATTERY_LEVEL).clamp(15, 95)
}

/// Applies realistic unplugged discharging battery state via `/system/bin/cmd battery`.
pub fn apply_battery_spoof(level: Option<u32>) -> BatterySpoofReport {
    let clamped = sanitize_battery_level(level);
    let mut report = BatterySpoofReport {
        applied: false,
        level: clamped,
        temp_tenths_c: DEFAULT_BATTERY_TEMP_TENTHS_C,
        status: "discharging",
        warnings: Vec::new(),
    };

    #[cfg(target_os = "android")]
    {
        use std::process::Command;

        let level_str = clamped.to_string();
        let temp_str = DEFAULT_BATTERY_TEMP_TENTHS_C.to_string();
        let cmds: &[&[&str]] = &[
            &["battery", "unplug"],
            &["battery", "set", "level", &level_str],
            &["battery", "set", "status", "3"], // BATTERY_STATUS_DISCHARGING
            &["battery", "set", "temp", &temp_str],
        ];

        let mut ok_count = 0usize;
        for args in cmds {
            match Command::new("/system/bin/cmd").args(*args).output() {
                Ok(out) if out.status.success() => ok_count += 1,
                Ok(out) => {
                    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
                    report.warnings.push(format!(
                        "cmd {} failed (code={:?}): {}",
                        args.join(" "),
                        out.status.code(),
                        stderr
                    ));
                }
                Err(e) => {
                    report
                        .warnings
                        .push(format!("failed to exec /system/bin/cmd {}: {e}", args.join(" ")));
                }
            }
        }
        report.applied = ok_count == cmds.len();
    }

    #[cfg(not(target_os = "android"))]
    {
        report
            .warnings
            .push("battery spoof skipped on non-Android host".into());
    }

    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery_level_is_clamped_out_of_always_full_zone() {
        assert_eq!(sanitize_battery_level(None), DEFAULT_BATTERY_LEVEL);
        assert_eq!(sanitize_battery_level(Some(100)), 95);
        assert_eq!(sanitize_battery_level(Some(5)), 15);
        assert_eq!(sanitize_battery_level(Some(78)), 78);
    }
}
