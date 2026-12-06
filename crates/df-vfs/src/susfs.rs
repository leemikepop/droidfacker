//! Native Rust SUSFS v2.3.0 supercall client (`reboot(2)` ABI, dual-ABI `aarch64` + `x86_64`).
//!
//! Wire protocol & struct layouts match `kernel/susfs/susfs_abi.h` and `susfs_supercall.c`
//! (`BUILD_BUG_ON` assertions verified by unit tests below).

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

pub const SUSFS_SYS_MODULE: &str = "/sys/module/susfs_guard_lkm";
pub const SUSFS_AVD_MODULE_PROP: &str = "/data/adb/modules/susfs_guard_lkm_avd/module.prop";
pub const SUSFS_AVD_BOOT_D_DIR: &str = "/data/adb/susfs_guard_lkm_avd/boot.d";
pub const SUSFS_PROC_PATH: &str = "/proc/susfs_path";
pub const SUSFS_PROC_MAP: &str = "/proc/susfs_map";
pub const SUSFS_PROC_KSTAT: &str = "/proc/susfs_kstat";
pub const SUSFS_PROC_OPEN_REDIRECT: &str = "/proc/susfs_open_redirect";
pub const SUSFS_PROC_ENABLE_LOG: &str = "/proc/susfs_enable_log";
pub const SUSFS_PROC_AVC_SPOOF: &str = "/proc/susfs_avc_spoof";
pub const SUSFS_PROC_HIDE_MOUNTS: &str = "/proc/susfs_hide_mounts";
pub const SUSFS_PROC_HIDE_MODULES: &str = "/proc/susfs_hide_modules";
pub const SUSFS_SYS_MOUNT_STAT: &str = "/sys/module/susfs_guard_lkm/parameters/mount_stat";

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
    pub const CMD_SUSFS_ADD_SUS_PATH_LOOP: u64 = 0x55553;
    pub const CMD_SUSFS_HIDE_SUS_MNTS_FOR_NON_SU_PROCS: u64 = 0x55561;
    pub const CMD_SUSFS_ADD_SUS_KSTAT_STATICALLY: u64 = 0x55572;
    pub const CMD_SUSFS_SET_UNAME: u64 = 0x55590;
    pub const CMD_SUSFS_ENABLE_LOG: u64 = 0x555a0;
    pub const CMD_SUSFS_SET_CMDLINE_OR_BOOTCONFIG: u64 = 0x555b0;
    #[allow(dead_code)]
    pub const CMD_SUSFS_ADD_OPEN_REDIRECT: u64 = 0x555c0;
    pub const CMD_SUSFS_SHOW_VERSION: u64 = 0x555e1;
    pub const CMD_SUSFS_SHOW_ENABLED_FEATURES: u64 = 0x555e2;
    pub const CMD_SUSFS_SHOW_VARIANT: u64 = 0x555e3;
    pub const CMD_SUSFS_ENABLE_AVC_LOG_SPOOFING: u64 = 0x60010;
    pub const CMD_SUSFS_ADD_SUS_MAP: u64 = 0x60020;

    pub const KSTAT_SPOOF_INO: i32 = 1 << 0;
    pub const KSTAT_SPOOF_DEV: i32 = 1 << 1;
    pub const KSTAT_SPOOF_NLINK: i32 = 1 << 2;
    pub const KSTAT_SPOOF_SIZE: i32 = 1 << 3;
    pub const KSTAT_SPOOF_ATIME_TV_SEC: i32 = 1 << 4;
    pub const KSTAT_SPOOF_ATIME_TV_NSEC: i32 = 1 << 5;
    pub const KSTAT_SPOOF_MTIME_TV_SEC: i32 = 1 << 6;
    pub const KSTAT_SPOOF_MTIME_TV_NSEC: i32 = 1 << 7;
    pub const KSTAT_SPOOF_CTIME_TV_SEC: i32 = 1 << 8;
    pub const KSTAT_SPOOF_CTIME_TV_NSEC: i32 = 1 << 9;
    pub const KSTAT_SPOOF_BLOCKS: i32 = 1 << 10;
    pub const KSTAT_SPOOF_BLKSIZE: i32 = 1 << 11;

    pub const SUSFS_MAX_LEN_PATHNAME: usize = 256;
    pub const SUSFS_MAX_VERSION_BUFSIZE: usize = 16;
    pub const SUSFS_MAX_VARIANT_BUFSIZE: usize = 16;
    pub const SUSFS_ENABLED_FEATURES_SIZE: usize = 8192;
    pub const SUSFS_FAKE_CMDLINE_OR_BOOTCONFIG_SIZE: usize = 8192;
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

    #[repr(C)]
    #[allow(dead_code)]
    pub struct StSusfsBootconfig {
        pub fake_cmdline_or_bootconfig: [u8; SUSFS_FAKE_CMDLINE_OR_BOOTCONFIG_SIZE],
        pub err: i32,
    }

    /// LP64 (`aarch64` + `x86_64`) ABI layout for `struct st_susfs_sus_kstat`.
    #[repr(C)]
    #[allow(dead_code)]
    pub struct StSusfsKstat {
        pub is_statically: bool,
        pub target_ino: u64,
        pub target_pathname: [u8; SUSFS_MAX_LEN_PATHNAME],
        pub spoofed_ino: u64,
        pub spoofed_dev: u64,
        pub spoofed_nlink: u32,
        pub spoofed_size: i64,
        pub spoofed_atime_tv_sec: i64,
        pub spoofed_atime_tv_nsec: u64,
        pub spoofed_mtime_tv_sec: i64,
        pub spoofed_mtime_tv_nsec: u64,
        pub spoofed_ctime_tv_sec: i64,
        pub spoofed_ctime_tv_nsec: u64,
        pub spoofed_blocks: i64,
        pub spoofed_blksize: i64,
        pub flags: i32,
        pub err: i32,
    }
}

#[allow(unused_imports)]
use abi::*;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct KstatStaticSpec {
    pub path: String,
    pub ino: Option<u64>,
    pub dev: Option<u64>,
    pub nlink: Option<u32>,
    pub size: Option<i64>,
    pub atime: Option<i64>,
    pub atime_nsec: Option<u64>,
    pub mtime: Option<i64>,
    pub mtime_nsec: Option<u64>,
    pub ctime: Option<i64>,
    pub ctime_nsec: Option<u64>,
    pub blocks: Option<i64>,
    pub blksize: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SusfsStatus {
    pub loaded: bool,
    pub version: Option<String>,
    pub variant: Option<String>,
    pub features: Vec<String>,
    pub proc_path_exists: bool,
    #[serde(default)]
    pub lkm_module_loaded: bool,
    #[serde(default)]
    pub module_card_description: Option<String>,
    #[serde(default)]
    pub boot_hook_dir_exists: bool,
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
    let resolved = match fs::canonicalize(pathname) {
        Ok(p) => p.to_string_lossy().into_owned(),
        Err(e) => return Err(-e.raw_os_error().unwrap_or(libc::ENOENT)),
    };
    let mut p = StSusfsPath {
        target_pathname: [0; SUSFS_MAX_LEN_PATHNAME],
        err: ERR_CMD_NOT_SUPPORTED,
    };
    copy_cstr(&mut p.target_pathname, &resolved);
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
pub fn susfs_add_sus_path_loop(pathname: &str) -> Result<(), i32> {
    let mut p = StSusfsPath {
        target_pathname: [0; SUSFS_MAX_LEN_PATHNAME],
        err: ERR_CMD_NOT_SUPPORTED,
    };
    copy_cstr(&mut p.target_pathname, pathname);
    unsafe { susfs_supercall(CMD_SUSFS_ADD_SUS_PATH_LOOP, &mut p) };
    if p.err == 0 {
        Ok(())
    } else {
        Err(p.err)
    }
}

#[cfg(not(target_os = "android"))]
pub fn susfs_add_sus_path_loop(_pathname: &str) -> Result<(), i32> {
    Err(ERR_CMD_NOT_SUPPORTED)
}

#[cfg(target_os = "android")]
pub fn susfs_enable_log(enabled: bool) -> Result<(), i32> {
    let mut p = StSusfsBool {
        enabled,
        err: ERR_CMD_NOT_SUPPORTED,
    };
    unsafe { susfs_supercall(CMD_SUSFS_ENABLE_LOG, &mut p) };
    if p.err == 0 {
        Ok(())
    } else {
        Err(p.err)
    }
}

#[cfg(not(target_os = "android"))]
pub fn susfs_enable_log(_enabled: bool) -> Result<(), i32> {
    Err(ERR_CMD_NOT_SUPPORTED)
}

#[cfg(target_os = "android")]
pub fn susfs_enable_avc_log_spoofing(enabled: bool) -> Result<(), i32> {
    let mut p = StSusfsBool {
        enabled,
        err: ERR_CMD_NOT_SUPPORTED,
    };
    unsafe { susfs_supercall(CMD_SUSFS_ENABLE_AVC_LOG_SPOOFING, &mut p) };
    if p.err == 0 {
        Ok(())
    } else {
        Err(p.err)
    }
}

#[cfg(not(target_os = "android"))]
pub fn susfs_enable_avc_log_spoofing(_enabled: bool) -> Result<(), i32> {
    Err(ERR_CMD_NOT_SUPPORTED)
}

#[cfg(target_os = "android")]
pub fn susfs_set_cmdline_or_bootconfig_file(file_path: &str) -> Result<(), i32> {
    let resolved = match fs::canonicalize(file_path) {
        Ok(p) => p,
        Err(e) => return Err(-e.raw_os_error().unwrap_or(libc::ENOENT)),
    };
    let bytes = match fs::read(&resolved) {
        Ok(b) => b,
        Err(e) => return Err(-e.raw_os_error().unwrap_or(libc::EIO)),
    };
    if bytes.len() >= SUSFS_FAKE_CMDLINE_OR_BOOTCONFIG_SIZE {
        return Err(-libc::EINVAL);
    }
    let mut p = Box::new(StSusfsBootconfig {
        fake_cmdline_or_bootconfig: [0; SUSFS_FAKE_CMDLINE_OR_BOOTCONFIG_SIZE],
        err: ERR_CMD_NOT_SUPPORTED,
    });
    p.fake_cmdline_or_bootconfig[..bytes.len()].copy_from_slice(&bytes);
    unsafe { susfs_supercall(CMD_SUSFS_SET_CMDLINE_OR_BOOTCONFIG, &mut *p) };
    if p.err == 0 {
        Ok(())
    } else {
        Err(p.err)
    }
}

#[cfg(not(target_os = "android"))]
pub fn susfs_set_cmdline_or_bootconfig_file(_file_path: &str) -> Result<(), i32> {
    Err(ERR_CMD_NOT_SUPPORTED)
}

#[cfg(target_os = "android")]
pub fn susfs_add_sus_kstat_statically(spec: &KstatStaticSpec) -> Result<(), i32> {
    use std::ffi::CString;
    let resolved = match fs::canonicalize(&spec.path) {
        Ok(p) => p.to_string_lossy().into_owned(),
        Err(e) => return Err(-e.raw_os_error().unwrap_or(libc::ENOENT)),
    };
    let c_path = CString::new(resolved.as_str()).map_err(|_| -libc::EINVAL)?;
    let mut sb: libc::stat = unsafe { std::mem::zeroed() };
    let rc = unsafe { libc::stat(c_path.as_ptr(), &mut sb) };
    if rc != 0 {
        let err = std::io::Error::last_os_error()
            .raw_os_error()
            .unwrap_or(libc::ENOENT);
        return Err(-err);
    }

    let mut flags = 0i32;
    let mut p = StSusfsKstat {
        is_statically: true,
        target_ino: sb.st_ino as u64,
        target_pathname: [0; SUSFS_MAX_LEN_PATHNAME],
        spoofed_ino: sb.st_ino as u64,
        spoofed_dev: sb.st_dev as u64,
        spoofed_nlink: sb.st_nlink as u32,
        spoofed_size: sb.st_size as i64,
        spoofed_atime_tv_sec: sb.st_atime as i64,
        spoofed_atime_tv_nsec: sb.st_atime_nsec as u64,
        spoofed_mtime_tv_sec: sb.st_mtime as i64,
        spoofed_mtime_tv_nsec: sb.st_mtime_nsec as u64,
        spoofed_ctime_tv_sec: sb.st_ctime as i64,
        spoofed_ctime_tv_nsec: sb.st_ctime_nsec as u64,
        spoofed_blocks: sb.st_blocks as i64,
        spoofed_blksize: sb.st_blksize as i64,
        flags: 0,
        err: ERR_CMD_NOT_SUPPORTED,
    };
    copy_cstr(&mut p.target_pathname, &resolved);

    if let Some(v) = spec.ino {
        p.spoofed_ino = v;
        flags |= KSTAT_SPOOF_INO;
    }
    if let Some(v) = spec.dev {
        p.spoofed_dev = v;
        flags |= KSTAT_SPOOF_DEV;
    }
    if let Some(v) = spec.nlink {
        p.spoofed_nlink = v;
        flags |= KSTAT_SPOOF_NLINK;
    }
    if let Some(v) = spec.size {
        p.spoofed_size = v;
        flags |= KSTAT_SPOOF_SIZE;
    }
    if let Some(v) = spec.atime {
        p.spoofed_atime_tv_sec = v;
        flags |= KSTAT_SPOOF_ATIME_TV_SEC;
    }
    if let Some(v) = spec.atime_nsec {
        p.spoofed_atime_tv_nsec = v;
        flags |= KSTAT_SPOOF_ATIME_TV_NSEC;
    }
    if let Some(v) = spec.mtime {
        p.spoofed_mtime_tv_sec = v;
        flags |= KSTAT_SPOOF_MTIME_TV_SEC;
    }
    if let Some(v) = spec.mtime_nsec {
        p.spoofed_mtime_tv_nsec = v;
        flags |= KSTAT_SPOOF_MTIME_TV_NSEC;
    }
    if let Some(v) = spec.ctime {
        p.spoofed_ctime_tv_sec = v;
        flags |= KSTAT_SPOOF_CTIME_TV_SEC;
    }
    if let Some(v) = spec.ctime_nsec {
        p.spoofed_ctime_tv_nsec = v;
        flags |= KSTAT_SPOOF_CTIME_TV_NSEC;
    }
    if let Some(v) = spec.blocks {
        p.spoofed_blocks = v;
        flags |= KSTAT_SPOOF_BLOCKS;
    }
    if let Some(v) = spec.blksize {
        p.spoofed_blksize = v;
        flags |= KSTAT_SPOOF_BLKSIZE;
    }
    p.flags = flags;

    unsafe { susfs_supercall(CMD_SUSFS_ADD_SUS_KSTAT_STATICALLY, &mut p) };
    if p.err == 0 {
        Ok(())
    } else {
        Err(p.err)
    }
}

#[cfg(not(target_os = "android"))]
pub fn susfs_add_sus_kstat_statically(_spec: &KstatStaticSpec) -> Result<(), i32> {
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
    let module_card_description = read_module_card_description(Path::new(SUSFS_AVD_MODULE_PROP));
    let boot_hook_dir_exists = Path::new(SUSFS_AVD_BOOT_D_DIR).is_dir();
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
        lkm_module_loaded: sys_loaded,
        module_card_description,
        boot_hook_dir_exists,
    }
}

fn read_module_card_description(path: &Path) -> Option<String> {
    let content = fs::read_to_string(path).ok()?;
    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("description=") {
            let trimmed = rest.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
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

        assert_eq!(size_of::<StSusfsBootconfig>(), 8196);
        assert_eq!(offset_of!(StSusfsBootconfig, err), 8192);

        assert_eq!(size_of::<StSusfsKstat>(), 376);
        assert_eq!(offset_of!(StSusfsKstat, target_ino), 8);
        assert_eq!(offset_of!(StSusfsKstat, target_pathname), 16);
        assert_eq!(offset_of!(StSusfsKstat, spoofed_ino), 272);
        assert_eq!(offset_of!(StSusfsKstat, flags), 368);
        assert_eq!(offset_of!(StSusfsKstat, err), 372);
    }
}
