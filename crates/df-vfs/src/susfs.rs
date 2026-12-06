//! Native Rust SUSFS v2.3.0 supercall client (`reboot(2)` ABI, dual-ABI `aarch64` + `x86_64`).
//!
//! Wire protocol & struct layouts match `kernel/susfs/susfs_abi.h` and `susfs_supercall.c`
//! (`BUILD_BUG_ON` assertions verified by unit tests below).

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

pub const SUSFS_SYS_MODULE: &str = "/sys/module/susfs_guard_lkm";
pub const SUSFS_PROC_PATH: &str = "/proc/susfs_path";
pub const SUSFS_PROC_OPEN_REDIRECT: &str = "/proc/susfs_open_redirect";

/// `enum UID_SCHEME` values from `kernel/susfs/susfs_abi.h` (lines 67-73).
pub const UID_NON_APP_PROC: i32 = 0;
pub const UID_ROOT_PROC_EXCEPT_SU_PROC: i32 = 1;
pub const UID_NON_SU_PROC: i32 = 2;
pub const UID_UMOUNTED_APP_PROC: i32 = 3;
pub const UID_UMOUNTED_PROC: i32 = 4;
pub const TRANSLATOR_PATHS: &[&str] = &[
    "/system/lib64/libndk_translation.so",
    "/system/lib/libndk_translation.so",
    "/system/lib64/libhoudini.so",
    "/system/lib/libhoudini.so",
];

pub const DROIDFACKER_ZYGISK_PATHS: &[&str] = &[
    "/data/adb/modules/droidfacker/zygisk/x86_64.so",
    "/data/adb/modules/droidfacker/zygisk/arm64-v8a.so",
];

pub const EMULATOR_HAL_MAP_PATHS: &[&str] = &[
    "/vendor/lib64/hw/android.hardware.graphics.mapper@3.0-impl-ranchu.so",
    "/vendor/lib64/hw/android.hardware.graphics.mapper@4.0-impl-ranchu.so",
    "/vendor/lib64/hw/gralloc.ranchu.so",
    "/vendor/lib64/hw/gralloc.goldfish.so",
    "/vendor/lib64/hw/vulkan.ranchu.so",
    "/vendor/lib64/egl/libEGL_emulation.so",
    "/vendor/lib64/egl/libGLESv2_emulation.so",
    "/vendor/lib64/egl/libGLESv1_CM_emulation.so",
    "/vendor/lib64/libOpenglSystemCommon.so",
    "/vendor/lib64/libgoldfish_address_space.so",
    "/vendor/lib64/libvulkan_enc.so",
];

// Supercall constants and ABI structs from susfs_abi.h (used on Android and ABI layout tests).
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
mod abi {
    pub const KSU_INSTALL_MAGIC1: u64 = 0xDEAD_BEEF;
    pub const SUSFS_MAGIC: u64 = 0xFAFA_FAFA;
    pub const ERR_CMD_NOT_SUPPORTED: i32 = 126;

    pub const CMD_SUSFS_ADD_SUS_PATH: u64 = 0x55550;
    pub const CMD_SUSFS_HIDE_SUS_MNTS_FOR_NON_SU_PROCS: u64 = 0x55561;
    pub const CMD_SUSFS_SET_UNAME: u64 = 0x55590;
    #[allow(dead_code)]
    pub const CMD_SUSFS_ADD_OPEN_REDIRECT: u64 = 0x555c0;
    pub const CMD_SUSFS_SHOW_VERSION: u64 = 0x555e1;
    pub const CMD_SUSFS_SHOW_ENABLED_FEATURES: u64 = 0x555e2;
    pub const CMD_SUSFS_SHOW_VARIANT: u64 = 0x555e3;
    pub const CMD_SUSFS_ADD_SUS_MAP: u64 = 0x60020;

    pub const SUSFS_MAX_LEN_PATHNAME: usize = 256;
    pub const SUSFS_MAX_VERSION_BUFSIZE: usize = 16;
    pub const SUSFS_MAX_VARIANT_BUFSIZE: usize = 16;
    pub const SUSFS_ENABLED_FEATURES_SIZE: usize = 8192;
    pub const NEW_UTS_LEN_PLUS_1: usize = 65;

    #[repr(C)]
    pub struct StSusfsVersion {
        pub susfs_version: [u8; SUSFS_MAX_VERSION_BUFSIZE],
        pub err: i32,
    }

    #[repr(C)]
    pub struct StSusfsVariant {
        pub susfs_variant: [u8; SUSFS_MAX_VARIANT_BUFSIZE],
        pub err: i32,
    }

    #[repr(C)]
    pub struct StSusfsEnabledFeatures {
        pub enabled_features: [u8; SUSFS_ENABLED_FEATURES_SIZE],
        pub err: i32,
    }

    #[repr(C)]
    pub struct StSusfsPath {
        pub target_pathname: [u8; SUSFS_MAX_LEN_PATHNAME],
        pub err: i32,
    }

    #[repr(C)]
    pub struct StSusfsUname {
        pub release: [u8; NEW_UTS_LEN_PLUS_1],
        pub version: [u8; NEW_UTS_LEN_PLUS_1],
        pub err: i32,
    }

    #[repr(C)]
    pub struct StSusfsBool {
        pub enabled: bool,
        pub err: i32,
    }

    #[repr(C)]
    #[allow(dead_code)]
    pub struct StSusfsOpenRedirect {
        pub target_pathname: [u8; SUSFS_MAX_LEN_PATHNAME],
        pub redirected_pathname: [u8; SUSFS_MAX_LEN_PATHNAME],
        pub uid_scheme: i32,
        pub err: i32,
    }
}

#[allow(unused_imports)]
use abi::*;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SusfsStatus {
    pub loaded: bool,
    pub version: Option<String>,
    pub variant: Option<String>,
    pub features: Vec<String>,
    pub proc_path_exists: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct OpenRedirectRule {
    pub target: String,
    pub redirected: String,
    pub uid_scheme: i32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SusfsConfig {
    pub uname_release: Option<String>,
    pub hide_mounts: Vec<String>,
    pub hide_translator_maps: bool,
    pub extra_sus_maps: Vec<String>,
    pub extra_sus_paths: Vec<String>,
    pub open_redirects: Vec<OpenRedirectRule>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SusfsReport {
    pub status: SusfsStatus,
    pub applied_actions: Vec<String>,
    pub warnings: Vec<String>,
}

#[allow(dead_code)]
fn copy_cstr(dst: &mut [u8], s: &str) {
    dst.fill(0);
    if dst.is_empty() {
        return;
    }
    let bytes = s.as_bytes();
    let n = bytes.len().min(dst.len() - 1);
    dst[..n].copy_from_slice(&bytes[..n]);
}

#[allow(dead_code)]
fn read_cstr(src: &[u8]) -> String {
    let n = src.iter().position(|&b| b == 0).unwrap_or(src.len());
    String::from_utf8_lossy(&src[..n]).into_owned()
}

#[cfg(target_os = "android")]
unsafe fn susfs_supercall<T>(cmd: u64, payload: &mut T) {
    libc::syscall(
        libc::SYS_reboot,
        KSU_INSTALL_MAGIC1,
        SUSFS_MAGIC,
        cmd,
        payload as *mut T,
    );
}

#[cfg(target_os = "android")]
fn query_version() -> Option<String> {
    let mut p = StSusfsVersion {
        susfs_version: [0; SUSFS_MAX_VERSION_BUFSIZE],
        err: ERR_CMD_NOT_SUPPORTED,
    };
    // SAFETY: valid #[repr(C)] struct matching susfs_abi.h (sizeof 20, err @ 16).
    unsafe { susfs_supercall(CMD_SUSFS_SHOW_VERSION, &mut p) };
    if p.err == 0 {
        let v = read_cstr(&p.susfs_version);
        if !v.is_empty() {
            return Some(v);
        }
    }
    None
}

#[cfg(target_os = "android")]
fn query_variant() -> Option<String> {
    let mut p = StSusfsVariant {
        susfs_variant: [0; SUSFS_MAX_VARIANT_BUFSIZE],
        err: ERR_CMD_NOT_SUPPORTED,
    };
    unsafe { susfs_supercall(CMD_SUSFS_SHOW_VARIANT, &mut p) };
    if p.err == 0 {
        let v = read_cstr(&p.susfs_variant);
        if !v.is_empty() {
            return Some(v);
        }
    }
    None
}

#[cfg(target_os = "android")]
fn query_features() -> Vec<String> {
    let mut p = StSusfsEnabledFeatures {
        enabled_features: [0; SUSFS_ENABLED_FEATURES_SIZE],
        err: ERR_CMD_NOT_SUPPORTED,
    };
    unsafe { susfs_supercall(CMD_SUSFS_SHOW_ENABLED_FEATURES, &mut p) };
    if p.err == 0 {
        return read_cstr(&p.enabled_features)
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect();
    }
    Vec::new()
}

#[cfg(not(target_os = "android"))]
fn query_version() -> Option<String> {
    None
}
#[cfg(not(target_os = "android"))]
fn query_variant() -> Option<String> {
    None
}
#[cfg(not(target_os = "android"))]
fn query_features() -> Vec<String> {
    Vec::new()
}

#[cfg(target_os = "android")]
pub fn susfs_set_uname(release: &str, version: &str) -> Result<(), i32> {
    let mut p = StSusfsUname {
        release: [0; NEW_UTS_LEN_PLUS_1],
        version: [0; NEW_UTS_LEN_PLUS_1],
        err: ERR_CMD_NOT_SUPPORTED,
    };
    copy_cstr(&mut p.release, release);
    copy_cstr(&mut p.version, version);
    unsafe { susfs_supercall(CMD_SUSFS_SET_UNAME, &mut p) };
    if p.err == 0 {
        Ok(())
    } else {
        Err(p.err)
    }
}

#[cfg(not(target_os = "android"))]
pub fn susfs_set_uname(_release: &str, _version: &str) -> Result<(), i32> {
    Err(ERR_CMD_NOT_SUPPORTED)
}

#[cfg(target_os = "android")]
pub fn susfs_hide_mounts(enabled: bool) -> Result<(), i32> {
    let mut p = StSusfsBool {
        enabled,
        err: ERR_CMD_NOT_SUPPORTED,
    };
    unsafe { susfs_supercall(CMD_SUSFS_HIDE_SUS_MNTS_FOR_NON_SU_PROCS, &mut p) };
    if p.err == 0 {
        Ok(())
    } else {
        Err(p.err)
    }
}

#[cfg(not(target_os = "android"))]
pub fn susfs_hide_mounts(_enabled: bool) -> Result<(), i32> {
    Err(ERR_CMD_NOT_SUPPORTED)
}

#[cfg(target_os = "android")]
pub fn susfs_add_sus_map(pathname: &str) -> Result<(), i32> {
    let mut p = StSusfsPath {
        target_pathname: [0; SUSFS_MAX_LEN_PATHNAME],
        err: ERR_CMD_NOT_SUPPORTED,
    };
    copy_cstr(&mut p.target_pathname, pathname);
    unsafe { susfs_supercall(CMD_SUSFS_ADD_SUS_MAP, &mut p) };
    if p.err == 0 {
        Ok(())
    } else {
        Err(p.err)
    }
}

#[cfg(not(target_os = "android"))]
pub fn susfs_add_sus_map(_pathname: &str) -> Result<(), i32> {
    Err(ERR_CMD_NOT_SUPPORTED)
}

#[cfg(target_os = "android")]
pub fn susfs_add_sus_path(pathname: &str) -> Result<(), i32> {
    let mut p = StSusfsPath {
        target_pathname: [0; SUSFS_MAX_LEN_PATHNAME],
        err: ERR_CMD_NOT_SUPPORTED,
    };
    copy_cstr(&mut p.target_pathname, pathname);
    unsafe { susfs_supercall(CMD_SUSFS_ADD_SUS_PATH, &mut p) };
    if p.err == 0 {
        Ok(())
    } else {
        Err(p.err)
    }
}

#[cfg(not(target_os = "android"))]
pub fn susfs_add_sus_path(_pathname: &str) -> Result<(), i32> {
    Err(ERR_CMD_NOT_SUPPORTED)
}

#[cfg(target_os = "android")]
pub fn susfs_add_open_redirect(
    target: &str,
    redirected: &str,
    uid_scheme: i32,
) -> Result<(), i32> {
    let mut p = StSusfsOpenRedirect {
        target_pathname: [0; SUSFS_MAX_LEN_PATHNAME],
        redirected_pathname: [0; SUSFS_MAX_LEN_PATHNAME],
        uid_scheme,
        err: ERR_CMD_NOT_SUPPORTED,
    };
    copy_cstr(&mut p.target_pathname, target);
    copy_cstr(&mut p.redirected_pathname, redirected);
    // SAFETY: valid #[repr(C)] struct matching susfs_abi.h (sizeof 520, err @ 516).
    unsafe { susfs_supercall(CMD_SUSFS_ADD_OPEN_REDIRECT, &mut p) };
    if p.err == 0 {
        Ok(())
    } else {
        Err(p.err)
    }
}

#[cfg(not(target_os = "android"))]
pub fn susfs_add_open_redirect(
    _target: &str,
    _redirected: &str,
    _uid_scheme: i32,
) -> Result<(), i32> {
    Err(ERR_CMD_NOT_SUPPORTED)
}

/// Detects whether `susfs_guard_lkm` (or built-in SUSFS) is active in the kernel via native supercalls.
pub fn detect_susfs() -> SusfsStatus {
    let sys_loaded = Path::new(SUSFS_SYS_MODULE).is_dir();
    let proc_path_exists = Path::new(SUSFS_PROC_PATH).exists();
    let version = query_version();
    let variant = if version.is_some() { query_variant() } else { None };
    let features = if version.is_some() {
        query_features()
    } else {
        Vec::new()
    };

    SusfsStatus {
        loaded: version.is_some() || sys_loaded || proc_path_exists,
        version,
        variant,
        features,
        proc_path_exists,
    }
}

/// Applies SUSFS hiding and `uname` rules directly through kernel supercalls (`reboot(2)` ABI).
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

    // 1. Spoof uname release (keep version as "default" to preserve stock version timestamp string)
    if let Some(ref release) = cfg.uname_release {
        match susfs_set_uname(release, "default") {
            Ok(()) => report
                .applied_actions
                .push(format!("set_uname({release}, default)")),
            Err(code) => report
                .warnings
                .push(format!("CMD_SUSFS_SET_UNAME failed for '{release}' (err={code})")),
        }
    }

    // 2. Enable mount hiding for non-su processes whenever bind-mounts are active
    if !cfg.hide_mounts.is_empty() {
        match susfs_hide_mounts(true) {
            Ok(()) => report
                .applied_actions
                .push("hide_sus_mnts_for_non_su_procs(true)".into()),
            Err(code) => report.warnings.push(format!(
                "CMD_SUSFS_HIDE_SUS_MNTS_FOR_NON_SU_PROCS failed (err={code})"
            )),
        }
    }

    // 3. Hide native bridge translator, emulator vendor HAL, and droidfacker Zygisk maps
    let mut maps_to_hide: Vec<String> = cfg.extra_sus_maps.clone();
    if cfg.hide_translator_maps {
        for p in TRANSLATOR_PATHS
            .iter()
            .chain(EMULATOR_HAL_MAP_PATHS.iter())
            .chain(DROIDFACKER_ZYGISK_PATHS.iter())
        {
            let s = (*p).to_string();
            if Path::new(p).exists() && !maps_to_hide.contains(&s) {
                maps_to_hide.push(s);
            }
        }
        // Also discover any versioned *ranchu*.so / *goldfish*.so mapper/HAL libs under /vendor/lib64/hw
        if let Ok(rd) = fs::read_dir("/vendor/lib64/hw") {
            for entry in rd.flatten() {
                let path = entry.path();
                let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                if name.ends_with(".so") && (name.contains("ranchu") || name.contains("goldfish")) {
                    let s = path.display().to_string();
                    if !maps_to_hide.contains(&s) {
                        maps_to_hide.push(s);
                    }
                }
            }
        }
    }
    for mpath in maps_to_hide {
        match susfs_add_sus_map(&mpath) {
            Ok(()) => report
                .applied_actions
                .push(format!("add_sus_map({mpath})")),
            Err(code) => report
                .warnings
                .push(format!("CMD_SUSFS_ADD_SUS_MAP failed for '{mpath}' (err={code})")),
        }
    }

    // 4. Extra hidden paths
    for p in &cfg.extra_sus_paths {
        match susfs_add_sus_path(p) {
            Ok(()) => report.applied_actions.push(format!("add_sus_path({p})")),
            Err(code) => {
                if write_proc_susfs_path(p) {
                    report
                        .applied_actions
                        .push(format!("proc_susfs_path({p})"));
                } else {
                    report
                        .warnings
                        .push(format!("CMD_SUSFS_ADD_SUS_PATH failed for '{p}' (err={code})"));
                }
            }
        }
    }

    // 5. Syscall-layer open_redirect rules (e.g. /proc/cpuinfo, /proc/meminfo for unmounted apps)
    for rule in &cfg.open_redirects {
        if !Path::new(&rule.target).exists() || !Path::new(&rule.redirected).exists() {
            report.warnings.push(format!(
                "open_redirect skipped (missing path): {} -> {}",
                rule.target, rule.redirected
            ));
            continue;
        }
        match susfs_add_open_redirect(&rule.target, &rule.redirected, rule.uid_scheme) {
            Ok(()) => report.applied_actions.push(format!(
                "add_open_redirect({} -> {}, uid_scheme={})",
                rule.target, rule.redirected, rule.uid_scheme
            )),
            Err(code) => report.warnings.push(format!(
                "CMD_SUSFS_ADD_OPEN_REDIRECT failed for '{} -> {}' (uid_scheme={}, err={code})",
                rule.target, rule.redirected, rule.uid_scheme
            )),
        }
    }

    report
}

fn write_proc_susfs_path(path: &str) -> bool {
    if !Path::new(SUSFS_PROC_PATH).exists() {
        return false;
    }
    fs::write(SUSFS_PROC_PATH, format!("{path}\n")).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{offset_of, size_of};

    /// Mirrors `BUILD_BUG_ON` layout assertions from `kernel/susfs/susfs_supercall.c`.
    #[test]
    fn susfs_abi_struct_layouts_match_kernel_contract() {
        assert_eq!(size_of::<StSusfsPath>(), 260);
        assert_eq!(offset_of!(StSusfsPath, err), 256);

        assert_eq!(size_of::<StSusfsUname>(), 136);
        assert_eq!(offset_of!(StSusfsUname, err), 132);

        assert_eq!(size_of::<StSusfsBool>(), 8);
        assert_eq!(offset_of!(StSusfsBool, err), 4);

        assert_eq!(size_of::<StSusfsOpenRedirect>(), 520);
        assert_eq!(offset_of!(StSusfsOpenRedirect, err), 516);

        assert_eq!(size_of::<StSusfsVersion>(), 20);
        assert_eq!(offset_of!(StSusfsVersion, err), 16);

        assert_eq!(size_of::<StSusfsVariant>(), 20);
        assert_eq!(offset_of!(StSusfsVariant, err), 16);

        assert_eq!(size_of::<StSusfsEnabledFeatures>(), 8196);
        assert_eq!(offset_of!(StSusfsEnabledFeatures, err), 8192);
    }
}
