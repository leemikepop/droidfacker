pub mod battery;
pub mod build_prop;
pub mod proc_spoof;
pub mod susfs;

pub use battery::{apply_battery_spoof, sanitize_battery_level, BatterySpoofReport};
pub use build_prop::{
    patch_build_prop_content, sync_and_bind_mount_system_build_prop, BuildPropSyncResult,
};
pub use proc_spoof::{
    generate_cpuinfo, scale_meminfo, stage_proc_spoof_files, ProcHardwareSpec, ProcStageResult,
    DEFAULT_PROC_STAGE_DIR, PROC_CPUINFO, PROC_MEMINFO,
};
pub use susfs::{
    apply_susfs_rules, detect_susfs, susfs_add_open_redirect, OpenRedirectRule, SusfsConfig,
    SusfsReport, SusfsStatus, UID_UMOUNTED_APP_PROC,
};
