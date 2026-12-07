pub mod battery;
pub mod build_prop;
pub mod proc_spoof;
pub mod susfs;
pub mod susfs_rules;

pub use battery::{apply_battery_spoof, sanitize_battery_level, BatterySpoofReport};
pub use build_prop::{
    patch_build_prop_content, sync_and_bind_mount_system_build_prop, BuildPropSyncResult,
};
pub use proc_spoof::{
    generate_cpuinfo, scale_meminfo, stage_proc_spoof_files, ProcHardwareSpec, ProcStageResult,
    DEFAULT_PROC_STAGE_DIR, PROC_CPUINFO, PROC_MEMINFO,
};
pub use susfs::{
    apply_susfs_rules, detect_susfs, susfs_add_open_redirect, susfs_add_sus_kstat_statically,
    susfs_add_sus_map, susfs_add_sus_path, susfs_add_sus_path_loop, susfs_enable_avc_log_spoofing,
    susfs_enable_log, susfs_hide_mounts, susfs_set_cmdline_or_bootconfig_file, susfs_set_uname,
    KstatStaticSpec, OpenRedirectRule, SusfsConfig, SusfsReport, SusfsStatus,
    UID_UMOUNTED_APP_PROC,
};
pub use susfs_rules::{
    apply_rules_file, builtin_presets, execute_rule_cmd, expand_sdcard_views, format_errno,
    inspect_susfs_live, parse_rule_command, parse_rules_content, proc_advanced_cmd,
    proc_delete_rule, reconcile_susfs_state, scan_zygisk_module_maps, write_rules_atomic,
    SusfsApplyReport, SusfsCapabilities, SusfsInspectReport, SusfsPreset, SusfsRuleCmd,
    DEFAULT_SUSFS_APPLY_LOG_PATH, DEFAULT_SUSFS_RULES_PATH,
};
