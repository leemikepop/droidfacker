use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use std::process::Command;

pub const KSUD_BIN: &str = "/data/adb/ksud";
pub const SUSFS_SYS_MODULE: &str = "/sys/module/susfs_guard_lkm";
pub const SUSFS_PROC_PATH: &str = "/proc/susfs_path";
pub const TRANSLATOR_PATHS: &[&str] = &[
    "/system/lib64/libndk_translation.so",
    "/system/lib/libndk_translation.so",
    "/system/lib64/libhoudini.so",
    "/system/lib/libhoudini.so",
];

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SusfsStatus {
    pub loaded: bool,
    pub version: Option<String>,
    pub proc_path_exists: bool,
    pub ksud_available: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SusfsConfig {
    pub uname_release: Option<String>,
    pub hide_mounts: Vec<String>,
    pub hide_translator_maps: bool,
    pub extra_sus_maps: Vec<String>,
    pub extra_sus_paths: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SusfsReport {
    pub status: SusfsStatus,
    pub applied_actions: Vec<String>,
    pub warnings: Vec<String>,
}

/// Detects whether `susfs_guard_lkm` (or built-in SUSFS) is active in the kernel.
pub fn detect_susfs() -> SusfsStatus {
    let sys_loaded = Path::new(SUSFS_SYS_MODULE).is_dir();
    let proc_path_exists = Path::new(SUSFS_PROC_PATH).exists();
    let ksud_available = Path::new(KSUD_BIN).is_file();

    let version = if ksud_available && (sys_loaded || proc_path_exists) {
        Command::new(KSUD_BIN)
            .args(["susfs", "version"])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .filter(|s| !s.is_empty())
    } else {
        None
    };

    SusfsStatus {
        loaded: sys_loaded || proc_path_exists || version.is_some(),
        version,
        proc_path_exists,
        ksud_available,
    }
}

/// Applies SUSFS hiding and `uname` rules through `/data/adb/ksud susfs` (with procfs fallback
/// for path hiding). Never fails hard if SUSFS is absent or a sub-feature is unsupported on
/// older kernels (e.g. A13/A14 without IBT).
pub fn apply_susfs_rules(cfg: &SusfsConfig) -> SusfsReport {
    let status = detect_susfs();
    let mut report = SusfsReport {
        status: status.clone(),
        applied_actions: Vec::new(),
        warnings: Vec::new(),
    };

    if !status.loaded {
        report
            .warnings
            .push("SUSFS kernel module not detected; skipping SUSFS rules".into());
        return report;
    }

    // 1. uname release spoofing
    if let Some(ref release) = cfg.uname_release {
        if run_ksud_susfs(&["set_uname", release, "default"]) {
            report
                .applied_actions
                .push(format!("set_uname({release})"));
        } else {
            report
                .warnings
                .push(format!("ksud susfs set_uname failed for '{release}'"));
        }
    }

    // 2. Hide bind-mounts (e.g. /system/build.prop)
    for mnt in &cfg.hide_mounts {
        if run_ksud_susfs(&["add_sus_mount", mnt]) {
            report.applied_actions.push(format!("add_sus_mount({mnt})"));
        } else {
            report
                .warnings
                .push(format!("ksud susfs add_sus_mount failed for '{mnt}'"));
        }
    }

    // 3. Hide native bridge translator file-backed maps on x86_64 AVDs
    let mut maps_to_hide: Vec<String> = cfg.extra_sus_maps.clone();
    if cfg.hide_translator_maps {
        for p in TRANSLATOR_PATHS {
            if Path::new(p).exists() {
                maps_to_hide.push((*p).to_string());
            }
        }
    }
    for mpath in maps_to_hide {
        if run_ksud_susfs(&["add_sus_map", &mpath]) {
            report.applied_actions.push(format!("add_sus_map({mpath})"));
        } else {
            report.warnings.push(format!(
                "ksud susfs add_sus_map unavailable or failed for '{mpath}'"
            ));
        }
    }

    // 4. Extra hidden paths
    for p in &cfg.extra_sus_paths {
        if run_ksud_susfs(&["add_sus_path", p]) || write_proc_susfs_path(p) {
            report.applied_actions.push(format!("add_sus_path({p})"));
        } else {
            report
                .warnings
                .push(format!("failed to hide path '{p}' via SUSFS"));
        }
    }

    report
}

fn run_ksud_susfs(args: &[&str]) -> bool {
    if !Path::new(KSUD_BIN).is_file() {
        return false;
    }
    Command::new(KSUD_BIN)
        .arg("susfs")
        .args(args)
        .output()
        .is_ok_and(|o| o.status.success())
}

fn write_proc_susfs_path(path: &str) -> bool {
    if !Path::new(SUSFS_PROC_PATH).exists() {
        return false;
    }
    fs::write(SUSFS_PROC_PATH, format!("{path}\n")).is_ok()
}
