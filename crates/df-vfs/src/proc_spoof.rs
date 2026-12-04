//! Staged `/proc/cpuinfo`, `/proc/meminfo`, and optional cpufreq generators for SUSFS
//! `CMD_SUSFS_ADD_OPEN_REDIRECT`.
//!
//! Staged files are placed under `/dev/.df_proc/` (`tmpfs`, non-FUSE, `0755` dir, `0444` files,
//! SELinux `u:object_r:system_file:s0`) so every unprivileged Android app domain (`untrusted_app`,
//! `isolated_app`, `priv_app`) can traverse and open them cleanly after SUSFS redirects
//! `/proc/cpuinfo` and `/proc/meminfo` at syscall entry.

use crate::build_prop::VfsError;
use crate::susfs::{OpenRedirectRule, UID_UMOUNTED_APP_PROC};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub const DEFAULT_PROC_STAGE_DIR: &str = "/dev/.df_proc";
pub const PROC_CPUINFO: &str = "/proc/cpuinfo";
pub const PROC_MEMINFO: &str = "/proc/meminfo";
pub const SYS_CPU0_MAX_FREQ: &str = "/sys/devices/system/cpu/cpu0/cpufreq/cpuinfo_max_freq";

const DEFAULT_ARM64_FEATURES: &str =
    "fp asimd evtstrm aes pmull sha1 sha2 crc32 atomics fphp asimdhp cpuid asimdrdm lrcpc dcpop asimddp";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProcHardwareSpec {
    pub ram_kb: Option<u64>,
    pub cpu_cores: Option<u32>,
    pub cpu_max_freq_khz: Option<u32>,
    pub cpu_hardware: Option<String>,
    pub cpu_features: Option<String>,
    pub cpu_implementer: Option<String>,
    pub cpu_part: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProcStageResult {
    pub stage_dir: String,
    pub staged_files: Vec<String>,
    pub redirects: Vec<OpenRedirectRule>,
    pub selinux_labeled: bool,
}

/// Generates a coherent Android ARM64 `/proc/cpuinfo` with zero x86/hypervisor tells.
pub fn generate_cpuinfo(spec: &ProcHardwareSpec) -> String {
    let cores = spec.cpu_cores.unwrap_or(8).clamp(1, 32);
    let features = spec
        .cpu_features
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(DEFAULT_ARM64_FEATURES);
    let implementer = spec
        .cpu_implementer
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("0x41");
    let default_part = spec
        .cpu_part
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("0xd05");

    let mut out = String::with_capacity(cores as usize * 220 + 64);
    for idx in 0..cores {
        // Realistic big.LITTLE part assignment for 8-core ARM64 SoCs when default Cortex-A55 part is used.
        let part = if cores == 8 && default_part == "0xd05" {
            match idx {
                0..=3 => "0xd05", // Cortex-A55
                4..=5 => "0xd41", // Cortex-A78
                _ => "0xd44",     // Cortex-X1
            }
        } else {
            default_part
        };

        out.push_str(&format!(
            "processor\t: {idx}\n\
             BogoMIPS\t: 49.15\n\
             Features\t: {features}\n\
             CPU implementer\t: {implementer}\n\
             CPU architecture: 8\n\
             CPU variant\t: 0x2\n\
             CPU part\t: {part}\n\
             CPU revision\t: 0\n\n"
        ));
    }

    if let Some(ref hw) = spec.cpu_hardware {
        if !hw.trim().is_empty() {
            out.push_str(&format!("Hardware\t: {}\n", hw.trim()));
        }
    }
    out
}

/// Scales live `/proc/meminfo` fields proportionally so `MemTotal` equals `target_ram_kb` while
/// preserving all kernel-native line formats and enforcing `MemFree <= MemAvailable <= MemTotal`.
pub fn scale_meminfo(live_meminfo: &str, target_ram_kb: u64) -> String {
    let target = target_ram_kb.max(1_048_576); // minimum 1 GiB
    let live_total = parse_meminfo_kb(live_meminfo, "MemTotal").unwrap_or(0);
    let scale = if live_total > 0 {
        (target as f64) / (live_total as f64)
    } else {
        1.0
    };

    let live_free = parse_meminfo_kb(live_meminfo, "MemFree").unwrap_or(target / 4);
    let live_avail = parse_meminfo_kb(live_meminfo, "MemAvailable").unwrap_or(target / 2);

    let new_free = ((live_free as f64 * scale).round() as u64).min(target.saturating_sub(65_536));
    let new_avail = ((live_avail as f64 * scale).round() as u64)
        .max(new_free)
        .min(target.saturating_sub(32_768));

    let scaled_keys = [
        "Buffers",
        "Cached",
        "SwapCached",
        "Active",
        "Inactive",
        "Active(anon)",
        "Inactive(anon)",
        "Active(file)",
        "Inactive(file)",
        "CommitLimit",
    ];

    let mut out = String::with_capacity(live_meminfo.len() + 64);
    for raw_line in live_meminfo.split('\n') {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        if line.is_empty() {
            continue;
        }
        if let Some((key, rest)) = line.split_once(':') {
            let trimmed_rest = rest.trim();
            if key == "MemTotal" {
                out.push_str(&format_meminfo_line(key, target));
                continue;
            }
            if key == "MemFree" {
                out.push_str(&format_meminfo_line(key, new_free));
                continue;
            }
            if key == "MemAvailable" {
                out.push_str(&format_meminfo_line(key, new_avail));
                continue;
            }
            if scaled_keys.contains(&key) {
                if let Some(val_str) = trimmed_rest.strip_suffix(" kB") {
                    if let Ok(val) = val_str.trim().parse::<u64>() {
                        let scaled = ((val as f64 * scale).round() as u64).min(target);
                        out.push_str(&format_meminfo_line(key, scaled));
                        continue;
                    }
                }
            }
        }
        out.push_str(line);
        out.push('\n');
    }

    if out.is_empty() {
        out.push_str(&format_meminfo_line("MemTotal", target));
        out.push_str(&format_meminfo_line("MemFree", target / 4));
        out.push_str(&format_meminfo_line("MemAvailable", target / 2));
    }
    out
}

fn parse_meminfo_kb(content: &str, key: &str) -> Option<u64> {
    for line in content.lines() {
        if let Some((k, rest)) = line.split_once(':') {
            if k.trim() == key {
                let num = rest.split_whitespace().next()?;
                return num.parse::<u64>().ok();
            }
        }
    }
    None
}

fn format_meminfo_line(key: &str, val_kb: u64) -> String {
    let prefix = format!("{key}:");
    format!("{prefix:<16}{val_kb:>8} kB\n")
}

/// Stages spoofed `cpuinfo`, `meminfo`, and optional `cpuinfo_max_freq` files under `stage_dir`,
/// applies app-readable permissions (`0755` dir / `0444` files) + SELinux `u:object_r:system_file:s0`,
/// and returns the SUSFS `open_redirect` rules ready for registration.
pub fn stage_proc_spoof_files(
    stage_dir: &Path,
    spec: &ProcHardwareSpec,
    live_meminfo_path: &Path,
) -> Result<ProcStageResult, VfsError> {
    fs::create_dir_all(stage_dir).map_err(|source| VfsError::Io {
        path: stage_dir.display().to_string(),
        source,
    })?;

    let mut staged_files = Vec::new();
    let mut redirects = Vec::new();
    let mut all_labeled = true;

    #[cfg(target_os = "android")]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(stage_dir, fs::Permissions::from_mode(0o755));
        if !set_system_file_selinux(stage_dir) {
            all_labeled = false;
        }
    }

    // 1. /proc/cpuinfo
    if spec.cpu_cores.is_some() || spec.cpu_hardware.is_some() {
        let cpuinfo_path = stage_dir.join("cpuinfo");
        let content = generate_cpuinfo(spec);
        write_staged_file(&cpuinfo_path, content.as_bytes(), &mut all_labeled)?;
        let staged_str = cpuinfo_path.display().to_string();
        staged_files.push(staged_str.clone());
        redirects.push(OpenRedirectRule {
            target: PROC_CPUINFO.to_string(),
            redirected: staged_str,
            uid_scheme: UID_UMOUNTED_APP_PROC,
        });
    }

    // 2. /proc/meminfo
    if let Some(ram_kb) = spec.ram_kb {
        let live = fs::read_to_string(live_meminfo_path).unwrap_or_default();
        let meminfo_path = stage_dir.join("meminfo");
        let content = scale_meminfo(&live, ram_kb);
        write_staged_file(&meminfo_path, content.as_bytes(), &mut all_labeled)?;
        let staged_str = meminfo_path.display().to_string();
        staged_files.push(staged_str.clone());
        redirects.push(OpenRedirectRule {
            target: PROC_MEMINFO.to_string(),
            redirected: staged_str,
            uid_scheme: UID_UMOUNTED_APP_PROC,
        });
    }

    // 3. Optional /sys/devices/system/cpu/cpu0/cpufreq/cpuinfo_max_freq (only if sysfs node exists)
    if let Some(freq_khz) = spec.cpu_max_freq_khz {
        if Path::new(SYS_CPU0_MAX_FREQ).exists() {
            let freq_path = stage_dir.join("cpuinfo_max_freq");
            let content = format!("{freq_khz}\n");
            write_staged_file(&freq_path, content.as_bytes(), &mut all_labeled)?;
            let staged_str = freq_path.display().to_string();
            staged_files.push(staged_str.clone());
            redirects.push(OpenRedirectRule {
                target: SYS_CPU0_MAX_FREQ.to_string(),
                redirected: staged_str,
                uid_scheme: UID_UMOUNTED_APP_PROC,
            });
        }
    }

    Ok(ProcStageResult {
        stage_dir: stage_dir.display().to_string(),
        staged_files,
        redirects,
        selinux_labeled: cfg!(target_os = "android") && all_labeled,
    })
}

fn write_staged_file(path: &PathBuf, data: &[u8], all_labeled: &mut bool) -> Result<(), VfsError> {
    // Remove existing read-only file first if present so re-applying during boot/service succeeds.
    if path.exists() {
        let _ = fs::remove_file(path);
    }
    fs::write(path, data).map_err(|source| VfsError::Io {
        path: path.display().to_string(),
        source,
    })?;

    #[cfg(target_os = "android")]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o444));
        if !set_system_file_selinux(path) {
            *all_labeled = false;
        }
    }
    #[cfg(not(target_os = "android"))]
    let _ = all_labeled;

    Ok(())
}

#[cfg(target_os = "android")]
fn set_system_file_selinux(path: &Path) -> bool {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    if let (Ok(c_path), Ok(c_attr), Ok(c_ctx)) = (
        CString::new(path.as_os_str().as_bytes()),
        CString::new("security.selinux"),
        CString::new("u:object_r:system_file:s0"),
    ) {
        // SAFETY: valid NUL-terminated C strings passed to lsetxattr.
        let rc = unsafe {
            libc::lsetxattr(
                c_path.as_ptr(),
                c_attr.as_ptr(),
                c_ctx.as_ptr().cast(),
                c_ctx.as_bytes_with_nul().len(),
                0,
            )
        };
        return rc == 0;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_cpuinfo_has_exact_cores_and_no_x86_or_hypervisor_tells() {
        let spec = ProcHardwareSpec {
            cpu_cores: Some(8),
            cpu_hardware: Some("GS201".into()),
            cpu_implementer: Some("0x41".into()),
            cpu_part: Some("0xd05".into()),
            ..Default::default()
        };
        let text = generate_cpuinfo(&spec);
        let proc_count = text.lines().filter(|l| l.starts_with("processor\t:")).count();
        assert_eq!(proc_count, 8);
        assert!(text.contains("Hardware\t: GS201\n"));
        assert!(text.contains("CPU part\t: 0xd05\n"));
        assert!(text.contains("CPU part\t: 0xd44\n"));
        assert!(!text.to_lowercase().contains("hypervisor"));
        assert!(!text.to_lowercase().contains("intel"));
        assert!(!text.to_lowercase().contains("amd"));
        assert!(!text.to_lowercase().contains("goldfish"));
    }

    #[test]
    fn scaled_meminfo_preserves_invariants_and_format() {
        let live = "\
MemTotal:        2019480 kB
MemFree:          401200 kB
MemAvailable:    1120000 kB
Buffers:           24000 kB
Cached:           680000 kB
SwapTotal:       1048576 kB
";
        let scaled = scale_meminfo(live, 8_192_000);
        let total = parse_meminfo_kb(&scaled, "MemTotal").unwrap();
        let free = parse_meminfo_kb(&scaled, "MemFree").unwrap();
        let avail = parse_meminfo_kb(&scaled, "MemAvailable").unwrap();
        let swap = parse_meminfo_kb(&scaled, "SwapTotal").unwrap();

        assert_eq!(total, 8_192_000);
        assert!(free > 0 && free <= avail);
        assert!(avail <= total);
        assert_eq!(swap, 1_048_576);
    }
}
