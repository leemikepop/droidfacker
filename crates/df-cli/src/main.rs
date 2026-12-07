mod config;
mod susfs_cmd;

use clap::{Parser, Subcommand};
use config::{AbiMode, RuntimeConfig, ZygiskRuntimePolicy, DEFAULT_CONFIG_PATH};
use df_profile::{
    expand_boot_props, expand_late_abi_props, expand_late_emu_cleanup_props,
    expand_system_build_prop_overrides, validate_profile, Profile,
};
use df_prop::store::DEFAULT_PROPS_DIR;
use df_prop::PropStore;
use df_vfs::build_prop::SYSTEM_BUILD_PROP;
use df_vfs::{
    apply_battery_spoof, apply_rules_file, apply_susfs_rules, detect_susfs, stage_proc_spoof_files,
    sync_and_bind_mount_system_build_prop, BatterySpoofReport, ProcHardwareSpec, ProcStageResult,
    SusfsConfig, DEFAULT_PROC_STAGE_DIR, DEFAULT_SUSFS_APPLY_LOG_PATH, DEFAULT_SUSFS_RULES_PATH,
    PROC_MEMINFO,
};
use susfs_cmd::SusfsAction;
use serde::Serialize;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    name = "droidfackerd",
    version,
    about = "Pure on-device KernelSU/Magisk AVD identity & environment spoofing engine"
)]
struct Cli {
    /// Emit machine-readable JSON output
    #[arg(long, global = true)]
    json: bool,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Validate a TOML device profile against droidtells build_coherence v2 rules
    Validate {
        profile: PathBuf,
        #[arg(long)]
        sdk: Option<u32>,
    },
    /// Expand all boot property mutations for a TOML profile
    Expand {
        profile: PathBuf,
        #[arg(long)]
        include_abi: bool,
    },
    /// Apply profile during post-fs-data (pre-zygote)
    ApplyBoot {
        #[arg(long, default_value = DEFAULT_CONFIG_PATH)]
        config: PathBuf,
        #[arg(long, default_value = DEFAULT_PROPS_DIR)]
        props_dir: PathBuf,
        #[arg(long)]
        dry_run: bool,
    },
    /// Apply late-boot rules during service (post-zygote / boot_completed)
    ApplyLate {
        #[arg(long, default_value = DEFAULT_CONFIG_PATH)]
        config: PathBuf,
        #[arg(long, default_value = DEFAULT_PROPS_DIR)]
        props_dir: PathBuf,
        #[arg(long)]
        dry_run: bool,
    },
    /// Run forensic spoof_traces self-audit on property areas
    Audit {
        #[arg(long, default_value = DEFAULT_PROPS_DIR)]
        props_dir: PathBuf,
        /// Emit compact summary JSON (counts + only failed areas) for lightweight WebUI consumers
        #[arg(long)]
        summary: bool,
    },
    /// Low-level pristine property manipulation
    Prop {
        #[arg(long, default_value = DEFAULT_PROPS_DIR)]
        props_dir: PathBuf,
        #[command(subcommand)]
        action: PropAction,
    },
    /// Show current runtime status, live SDK, arch, active profile, and SUSFS state
    Status {
        #[arg(long, default_value = DEFAULT_CONFIG_PATH)]
        config: PathBuf,
        #[arg(long, default_value = DEFAULT_PROPS_DIR)]
        props_dir: PathBuf,
    },
    /// List and validate available device profiles
    Profiles {
        #[arg(long, default_value = DEFAULT_CONFIG_PATH)]
        config: PathBuf,
        #[arg(long, default_value = DEFAULT_PROPS_DIR)]
        props_dir: PathBuf,
        #[command(subcommand)]
        action: ProfilesAction,
    },
    /// Read or update runtime config.toml cleanly via CLI/WebUI
    Config {
        #[arg(long, default_value = DEFAULT_CONFIG_PATH)]
        config: PathBuf,
        #[arg(long, default_value = DEFAULT_PROPS_DIR)]
        props_dir: PathBuf,
        #[command(subcommand)]
        action: ConfigAction,
    },
    /// Read boot/service logs and runtime state snapshots
    Logs {
        #[arg(long, default_value = DEFAULT_CONFIG_PATH)]
        config: PathBuf,
    },
    /// Dual-architecture SUSFS rule manager (supercall + LKM /proc inspection)
    Susfs {
        #[arg(long, default_value = DEFAULT_CONFIG_PATH)]
        config: PathBuf,
        #[arg(long, default_value = DEFAULT_PROPS_DIR)]
        props_dir: PathBuf,
        #[arg(long)]
        rules: Option<PathBuf>,
        #[arg(long)]
        apply_log: Option<PathBuf>,
        #[command(subcommand)]
        action: SusfsAction,
    },
}

#[derive(Subcommand)]
enum PropAction {
    Get { name: String },
    Set { name: String, value: String },
    Del { name: String },
}

#[derive(Subcommand)]
enum ProfilesAction {
    List,
}

#[derive(Subcommand)]
enum ConfigAction {
    Get,
    Set {
        #[arg(long)]
        profile: Option<String>,
        #[arg(long, value_enum)]
        abi_mode: Option<AbiMode>,
        #[arg(long)]
        sync_system_build_prop: Option<bool>,
        #[arg(long)]
        enable_susfs: Option<bool>,
        #[arg(long)]
        hide_translator_maps: Option<bool>,
        #[arg(long)]
        spoof_proc_hw: Option<bool>,
        #[arg(long)]
        spoof_battery: Option<bool>,
        #[arg(long)]
        zygisk_enabled: Option<bool>,
        #[arg(long)]
        spoof_uname: Option<bool>,
        #[arg(long)]
        spoof_supported_abis_jni: Option<bool>,
        #[arg(long)]
        spoof_gpu: Option<bool>,
        #[arg(long)]
        spoof_sensors: Option<bool>,
        /// Comma-separated list of target packages (e.g. "pkg.a,pkg.b" or "*")
        #[arg(long)]
        target_packages: Option<String>,
    },
}

#[derive(Serialize)]
struct ApplyBootReport {
    stage: &'static str,
    profile_id: String,
    abi_mode: AbiMode,
    live_sdk: Option<u32>,
    dry_run: bool,
    prop_summary: Option<df_prop::ApplySummary>,
    build_prop_sync: Option<df_vfs::BuildPropSyncResult>,
    proc_stage: Option<ProcStageResult>,
    susfs: Option<df_vfs::SusfsReport>,
    battery: Option<BatterySpoofReport>,
    zygisk_policy_path: Option<String>,
    warnings: Vec<String>,
}

#[derive(Serialize)]
struct StatusReport {
    version: &'static str,
    arch: &'static str,
    live_sdk: Option<u32>,
    config_path: String,
    configured_profile: String,
    resolved_profile_id: Option<String>,
    effective_abi_mode: AbiMode,
    susfs: df_vfs::SusfsStatus,
    last_state_exists: bool,
    live_model: Option<String>,
    live_fingerprint: Option<String>,
    zygisk_enabled: bool,
}

#[derive(Serialize)]
struct ProfileSummary {
    id: String,
    name: String,
    path: String,
    target_sdk: u32,
    arch: String,
    brand: String,
    model: String,
    device: String,
    fingerprint: String,
    soc: Option<String>,
    gpu_name: Option<String>,
    ram_kb: Option<u64>,
    cpu_cores: Option<u32>,
    battery_level: Option<u32>,
    valid_for_live_sdk: bool,
    issues: Vec<df_profile::CoherenceIssue>,
    active: bool,
}

#[derive(Serialize)]
struct AuditSummaryReport {
    total_areas: usize,
    clean_areas: usize,
    failed_areas: usize,
    ok: bool,
    failed_reports: Vec<df_prop::AreaAuditReport>,
}

#[derive(Serialize)]
struct ConfigUpdateReport {
    config: RuntimeConfig,
    zygisk_policy_refreshed: bool,
    reboot_required: bool,
}

#[derive(Serialize)]
struct LogsReport {
    runtime_dir: String,
    post_fs_data_log: Option<String>,
    service_log: Option<String>,
    state_json: Option<String>,
    zygisk_json: Option<String>,
    susfs_apply_log: Option<String>,
    susfs_load_log: Option<String>,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("error: {msg}");
            ExitCode::from(1)
        }
    }
}

fn run(cli: Cli) -> Result<(), String> {
    let json = cli.json;
    match cli.command {
        Commands::Validate { profile, sdk } => {
            let prof = Profile::from_file(&profile).map_err(|e| e.to_string())?;
            let report = validate_profile(&prof, sdk);
            print_out(json, &report, || {
                if report.ok {
                    format!("OK: profile '{}' passed all build_coherence v2 checks", report.profile_id)
                } else {
                    let mut s = format!("FAIL: profile '{}' has {} issue(s):", report.profile_id, report.issues.len());
                    for i in &report.issues {
                        s.push_str(&format!("\n  - [{}] {}", i.code, i.message));
                    }
                    s
                }
            })?;
            if !report.ok {
                return Err("profile failed coherence validation".into());
            }
            Ok(())
        }
        Commands::Expand { profile, include_abi } => {
            let prof = Profile::from_file(&profile).map_err(|e| e.to_string())?;
            let mutations = expand_boot_props(&prof, include_abi);
            print_out(json, &mutations, || {
                let mut lines = Vec::new();
                for (k, v) in &mutations.set {
                    lines.push(format!("SET {k}={v}"));
                }
                for k in &mutations.delete {
                    lines.push(format!("DEL {k}"));
                }
                lines.join("\n")
            })
        }
        Commands::ApplyBoot { config, props_dir, dry_run } => {
            let cfg = RuntimeConfig::load_or_default(&config)?;
            let store = PropStore::open(&props_dir).map_err(|e| e.to_string())?;
            let live_sdk = read_live_sdk(&store);
            let prof_path = cfg.resolve_profile_path(live_sdk)?;
            let prof = Profile::from_file(&prof_path).map_err(|e| e.to_string())?;

            let validation = validate_profile(&prof, live_sdk);
            if !validation.ok {
                let details: Vec<String> = validation
                    .issues
                    .iter()
                    .map(|i| format!("[{}] {}", i.code, i.message))
                    .collect();
                return Err(format!(
                    "refusing to apply incoherent profile '{}': {}",
                    prof.meta.id,
                    details.join("; ")
                ));
            }

            let effective_abi = cfg.effective_abi_mode();
            let include_abi = effective_abi == AbiMode::Boot;
            let mutations = expand_boot_props(&prof, include_abi);

            let mut warnings = Vec::new();
            let prop_summary = if dry_run {
                None
            } else {
                Some(
                    store
                        .apply_batch(&mutations.set, &mutations.delete)
                        .map_err(|e| e.to_string())?,
                )
            };

            let runtime_dir = PathBuf::from(&cfg.runtime_dir);
            if !dry_run {
                let _ = fs::create_dir_all(&runtime_dir);
            }

            // Sync /system/build.prop — stage under /dev/.df_proc (tmpfs, zero /data/adb/ token
            // in mountinfo or Bionic mntent TLS) instead of /data/adb/droidfacker/runtime/.
            let mut hide_mounts = Vec::new();
            let build_prop_sync = if cfg.sync_system_build_prop && !dry_run {
                let src = Path::new(SYSTEM_BUILD_PROP);
                if src.is_file() {
                    let stage_dir = PathBuf::from(DEFAULT_PROC_STAGE_DIR);
                    let _ = fs::create_dir_all(&stage_dir);
                    let staged = stage_dir.join("system.build.prop");
                    let overrides = expand_system_build_prop_overrides(&prof);
                    match sync_and_bind_mount_system_build_prop(src, &staged, &overrides, true) {
                        Ok(res) => {
                            if res.bind_mounted {
                                hide_mounts.push(SYSTEM_BUILD_PROP.to_string());
                            }
                            Some(res)
                        }
                        Err(e) => {
                            warnings.push(format!("system build.prop sync failed: {e}"));
                            None
                        }
                    }
                } else {
                    warnings.push(format!("{SYSTEM_BUILD_PROP} not found; skipping sync"));
                    None
                }
            } else {
                None
            };

            // Stage spoofed /proc/cpuinfo & /proc/meminfo for SUSFS open_redirect
            let (proc_stage, open_redirects) =
                stage_profile_proc_hw(&cfg, &prof, dry_run, &mut warnings);

            // Apply SUSFS rules
            let susfs = if cfg.enable_susfs && !dry_run {
                let sus_cfg = SusfsConfig {
                    uname_release: prof.kernel.as_ref().map(|k| k.uname_release.clone()),
                    hide_mounts,
                    hide_translator_maps: cfg.hide_translator_maps,
                    extra_sus_maps: Vec::new(),
                    extra_sus_paths: Vec::new(),
                    open_redirects,
                };
                let rep = apply_susfs_rules(&sus_cfg);
                // Apply user-defined susfs.rules on ARM64 kernel SUSFS or when boot.d did not run yet
                let rules_path = Path::new(DEFAULT_SUSFS_RULES_PATH);
                if rep.status.loaded
                    && rules_path.is_file()
                    && !susfs_cmd::susfs_boot_already_applied()
                {
                    let log_path = PathBuf::from(&cfg.runtime_dir).join("susfs-apply.log");
                    let user_rep = apply_rules_file(rules_path, &log_path, "service", None);
                    susfs_cmd::mark_susfs_boot_applied();
                    if user_rep.failed > 0 {
                        warnings.push(format!(
                            "susfs.rules applied {}/{} ({} failed; see susfs-apply.log)",
                            user_rep.succeeded, user_rep.total_attempted, user_rep.failed
                        ));
                    }
                }
                Some(rep)
            } else {
                None
            };

            // Emit compact Zygisk runtime policy JSON
            let zygisk_policy_path = if !dry_run {
                let policy = ZygiskRuntimePolicy::from_config_and_profile(&cfg, &prof);
                let zpath = runtime_dir.join("zygisk.json");
                if let Ok(text) = serde_json::to_string_pretty(&policy) {
                    if fs::write(&zpath, text).is_ok() {
                        Some(zpath.display().to_string())
                    } else {
                        warnings.push("failed to write zygisk.json".into());
                        None
                    }
                } else {
                    None
                }
            } else {
                None
            };

            let report = ApplyBootReport {
                stage: "post-fs-data",
                profile_id: prof.meta.id.clone(),
                abi_mode: effective_abi,
                live_sdk,
                dry_run,
                prop_summary,
                build_prop_sync,
                proc_stage,
                susfs,
                battery: None,
                zygisk_policy_path,
                warnings,
            };

            if !dry_run {
                if let Ok(text) = serde_json::to_string_pretty(&report) {
                    let _ = fs::write(runtime_dir.join("state.json"), text);
                }
            }

            print_out(json, &report, || {
                format!(
                    "apply-boot complete: profile={} abi_mode={:?} dry_run={} warnings={}",
                    report.profile_id,
                    report.abi_mode,
                    report.dry_run,
                    report.warnings.len()
                )
            })
        }
        Commands::ApplyLate { config, props_dir, dry_run } => {
            let cfg = RuntimeConfig::load_or_default(&config)?;
            let store = PropStore::open(&props_dir).map_err(|e| e.to_string())?;
            let live_sdk = read_live_sdk(&store);
            let prof_path = cfg.resolve_profile_path(live_sdk)?;
            let prof = Profile::from_file(&prof_path).map_err(|e| e.to_string())?;

            let effective_abi = cfg.effective_abi_mode();
            let prop_summary = if !dry_run {
                let mut late_set = BTreeMap::new();
                let mut late_del = Vec::new();
                if effective_abi == AbiMode::Hybrid {
                    let late_abi = expand_late_abi_props(&prof);
                    late_set.extend(late_abi.set);
                    late_del.extend(late_abi.delete);
                }
                let emu_clean = expand_late_emu_cleanup_props(&prof);
                late_set.extend(emu_clean.set);
                late_del.extend(emu_clean.delete);
                Some(
                    store
                        .apply_batch(&late_set, &late_del)
                        .map_err(|e| e.to_string())?,
                )
            } else {
                None
            };

            let mut warnings = Vec::new();
            let (proc_stage, open_redirects) =
                stage_profile_proc_hw(&cfg, &prof, dry_run, &mut warnings);

            // Retry SUSFS rules in case susfs_guard_lkm loaded during service stage
            let susfs = if cfg.enable_susfs && !dry_run {
                let sus_cfg = SusfsConfig {
                    uname_release: prof.kernel.as_ref().map(|k| k.uname_release.clone()),
                    hide_mounts: if cfg.sync_system_build_prop {
                        vec![SYSTEM_BUILD_PROP.to_string()]
                    } else {
                        Vec::new()
                    },
                    hide_translator_maps: cfg.hide_translator_maps,
                    extra_sus_maps: Vec::new(),
                    extra_sus_paths: Vec::new(),
                    open_redirects,
                };
                let rep = apply_susfs_rules(&sus_cfg);
                // Apply user-defined susfs.rules on ARM64 kernel SUSFS or when boot.d did not run yet
                let rules_path = Path::new(DEFAULT_SUSFS_RULES_PATH);
                if rep.status.loaded
                    && rules_path.is_file()
                    && !susfs_cmd::susfs_boot_already_applied()
                {
                    let log_path = PathBuf::from(&cfg.runtime_dir).join("susfs-apply.log");
                    let user_rep = apply_rules_file(rules_path, &log_path, "service", None);
                    susfs_cmd::mark_susfs_boot_applied();
                    if user_rep.failed > 0 {
                        warnings.push(format!(
                            "susfs.rules applied {}/{} ({} failed; see susfs-apply.log)",
                            user_rep.succeeded, user_rep.total_attempted, user_rep.failed
                        ));
                    }
                }
                Some(rep)
            } else {
                None
            };

            // Apply realistic unplugged discharging battery state (neutralizes always_full_charging_battery)
            let battery = if cfg.spoof_battery && !dry_run {
                let lvl = prof.hardware.as_ref().and_then(|h| h.battery_level);
                let b = apply_battery_spoof(lvl);
                warnings.extend(b.warnings.iter().cloned());
                Some(b)
            } else {
                None
            };

            let report = ApplyBootReport {
                stage: "service",
                profile_id: prof.meta.id.clone(),
                abi_mode: effective_abi,
                live_sdk,
                dry_run,
                prop_summary,
                build_prop_sync: None,
                proc_stage,
                susfs,
                battery,
                zygisk_policy_path: None,
                warnings,
            };

            print_out(json, &report, || {
                format!(
                    "apply-late complete: profile={} abi_mode={:?} dry_run={}",
                    report.profile_id, report.abi_mode, report.dry_run
                )
            })
        }
        Commands::Audit { props_dir, summary } => {
            let store = PropStore::open(&props_dir).map_err(|e| e.to_string())?;
            let reports = store.audit_all().map_err(|e| e.to_string())?;
            let failed = reports.iter().filter(|r| !r.ok).count();
            if summary && json {
                let sum = AuditSummaryReport {
                    total_areas: reports.len(),
                    clean_areas: reports.len() - failed,
                    failed_areas: failed,
                    ok: failed == 0,
                    failed_reports: reports.into_iter().filter(|r| !r.ok).collect(),
                };
                print_out(true, &sum, String::new)?;
            } else {
                print_out(json, &reports, || {
                    let mut out = format!(
                        "audited {} property area(s): {} clean, {} failed",
                        reports.len(),
                        reports.len() - failed,
                        failed
                    );
                    for r in &reports {
                        if !r.ok {
                            out.push_str(&format!("\n  [FAIL] {}:", r.area_name));
                            for f in &r.findings {
                                out.push_str(&format!("\n    - [{}] {}", f.code, f.detail));
                            }
                        }
                    }
                    out
                })?;
            }
            if failed > 0 {
                return Err(format!("{failed} property area(s) failed forensic audit"));
            }
            Ok(())
        }
        Commands::Prop { props_dir, action } => {
            let store = PropStore::open(&props_dir).map_err(|e| e.to_string())?;
            match action {
                PropAction::Get { name } => {
                    let entry = store.get(&name).map_err(|e| e.to_string())?;
                    print_out(json, &entry, || match &entry {
                        Some(e) => e.value.clone(),
                        None => String::new(),
                    })
                }
                PropAction::Set { name, value } => {
                    let mut sets = BTreeMap::new();
                    sets.insert(name, value);
                    let summary = store.apply_batch(&sets, &[]).map_err(|e| e.to_string())?;
                    print_out(json, &summary, || {
                        format!("set {} property in {:?}", summary.properties_set, summary.areas_modified)
                    })
                }
                PropAction::Del { name } => {
                    let summary = store.apply_batch(&BTreeMap::new(), &[name]).map_err(|e| e.to_string())?;
                    print_out(json, &summary, || {
                        format!(
                            "deleted {} property in {:?}",
                            summary.properties_deleted, summary.areas_modified
                        )
                    })
                }
            }
        }
        Commands::Status { config, props_dir } => {
            let cfg = RuntimeConfig::load_or_default(&config)?;
            let store = PropStore::open(&props_dir).ok();
            let live_sdk = store.as_ref().and_then(read_live_sdk);
            let live_model = store
                .as_ref()
                .and_then(|s| s.get("ro.product.model").ok().flatten())
                .map(|e| e.value);
            let live_fingerprint = store
                .as_ref()
                .and_then(|s| s.get("ro.build.fingerprint").ok().flatten())
                .map(|e| e.value);
            let resolved_profile_id = cfg
                .resolve_profile_path(live_sdk)
                .ok()
                .and_then(|p| Profile::from_file(&p).ok())
                .map(|p| p.meta.id);
            let state_path = PathBuf::from(&cfg.runtime_dir).join("state.json");
            let report = StatusReport {
                version: env!("CARGO_PKG_VERSION"),
                arch: std::env::consts::ARCH,
                live_sdk,
                config_path: config.display().to_string(),
                configured_profile: cfg.profile.clone(),
                resolved_profile_id,
                effective_abi_mode: cfg.effective_abi_mode(),
                susfs: detect_susfs(),
                last_state_exists: state_path.is_file(),
                live_model,
                live_fingerprint,
                zygisk_enabled: cfg.zygisk.enabled,
            };
            print_out(json, &report, || {
                format!(
                    "droidfackerd {} ({}) | live_sdk={:?} | profile={} ({:?}) | abi_mode={:?} | susfs_loaded={}",
                    report.version,
                    report.arch,
                    report.live_sdk,
                    report.configured_profile,
                    report.resolved_profile_id,
                    report.effective_abi_mode,
                    report.susfs.loaded
                )
            })
        }
        Commands::Profiles {
            config,
            props_dir,
            action,
        } => match action {
            ProfilesAction::List => {
                let cfg = RuntimeConfig::load_or_default(&config)?;
                let live_sdk = PropStore::open(&props_dir)
                    .ok()
                    .and_then(|s| read_live_sdk(&s));
                let active_id = cfg
                    .resolve_profile_path(live_sdk)
                    .ok()
                    .and_then(|p| Profile::from_file(&p).ok())
                    .map(|p| p.meta.id);
                let summaries = list_profiles(&cfg, live_sdk, active_id.as_deref())?;
                print_out(json, &summaries, || {
                    summaries
                        .iter()
                        .map(|p| {
                            format!(
                                "{} [sdk={} {}] {} ({})",
                                if p.active { "*" } else { " " },
                                p.target_sdk,
                                if p.valid_for_live_sdk { "ok" } else { "mismatch" },
                                p.id,
                                p.name
                            )
                        })
                        .collect::<Vec<_>>()
                        .join("\n")
                })
            }
        },
        Commands::Config {
            config,
            props_dir,
            action,
        } => match action {
            ConfigAction::Get => {
                let cfg = RuntimeConfig::load_or_default(&config)?;
                print_out(json, &cfg, || {
                    toml::to_string_pretty(&cfg).unwrap_or_default()
                })
            }
            ConfigAction::Set {
                profile,
                abi_mode,
                sync_system_build_prop,
                enable_susfs,
                hide_translator_maps,
                spoof_proc_hw,
                spoof_battery,
                zygisk_enabled,
                spoof_uname,
                spoof_supported_abis_jni,
                spoof_gpu,
                spoof_sensors,
                target_packages,
            } => {
                let mut cfg = RuntimeConfig::load_or_default(&config)?;
                let mut reboot_required = false;

                if let Some(p) = profile {
                    if p != "auto" {
                        let mut probe = cfg.clone();
                        probe.profile = p.clone();
                        probe.resolve_profile_path(None)?;
                    }
                    if cfg.profile != p {
                        reboot_required = true;
                    }
                    cfg.profile = p;
                }
                if let Some(m) = abi_mode {
                    if cfg.abi_mode != m {
                        reboot_required = true;
                    }
                    cfg.abi_mode = m;
                }
                if let Some(v) = sync_system_build_prop {
                    if cfg.sync_system_build_prop != v {
                        reboot_required = true;
                    }
                    cfg.sync_system_build_prop = v;
                }
                if let Some(v) = enable_susfs {
                    if cfg.enable_susfs != v {
                        reboot_required = true;
                    }
                    cfg.enable_susfs = v;
                }
                if let Some(v) = hide_translator_maps {
                    if cfg.hide_translator_maps != v {
                        reboot_required = true;
                    }
                    cfg.hide_translator_maps = v;
                }
                if let Some(v) = spoof_proc_hw {
                    if cfg.spoof_proc_hw != v {
                        reboot_required = true;
                    }
                    cfg.spoof_proc_hw = v;
                }
                if let Some(v) = spoof_battery {
                    if cfg.spoof_battery != v {
                        reboot_required = true;
                    }
                    cfg.spoof_battery = v;
                }
                if let Some(v) = zygisk_enabled {
                    cfg.zygisk.enabled = v;
                }
                if let Some(v) = spoof_uname {
                    cfg.zygisk.spoof_uname = v;
                }
                if let Some(v) = spoof_supported_abis_jni {
                    cfg.zygisk.spoof_supported_abis_jni = v;
                }
                if let Some(v) = spoof_gpu {
                    cfg.zygisk.spoof_gpu = v;
                }
                if let Some(v) = spoof_sensors {
                    cfg.zygisk.spoof_sensors = v;
                }
                if let Some(pkgs_csv) = target_packages {
                    let parsed: Vec<String> = pkgs_csv
                        .split(',')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(String::from)
                        .collect();
                    cfg.zygisk.target_packages = parsed;
                }

                cfg.save_atomic(&config)?;

                // Immediately refresh runtime zygisk.json so Zygisk policy updates take effect on next app launch
                let live_sdk = PropStore::open(&props_dir)
                    .ok()
                    .and_then(|s| read_live_sdk(&s));
                let mut zygisk_policy_refreshed = false;
                if let Ok(prof_path) = cfg.resolve_profile_path(live_sdk) {
                    if let Ok(prof) = Profile::from_file(&prof_path) {
                        let runtime_dir = PathBuf::from(&cfg.runtime_dir);
                        let _ = fs::create_dir_all(&runtime_dir);
                        let policy = ZygiskRuntimePolicy::from_config_and_profile(&cfg, &prof);
                        if let Ok(text) = serde_json::to_string_pretty(&policy) {
                            if fs::write(runtime_dir.join("zygisk.json"), text).is_ok() {
                                zygisk_policy_refreshed = true;
                            }
                        }
                    }
                }

                let report = ConfigUpdateReport {
                    config: cfg,
                    zygisk_policy_refreshed,
                    reboot_required,
                };
                print_out(json, &report, || {
                    format!(
                        "updated config (zygisk_refreshed={} reboot_required={})",
                        report.zygisk_policy_refreshed, report.reboot_required
                    )
                })
            }
        },
        Commands::Logs { config } => {
            let cfg = RuntimeConfig::load_or_default(&config)?;
            let runtime_dir = PathBuf::from(&cfg.runtime_dir);
            let report = LogsReport {
                runtime_dir: runtime_dir.display().to_string(),
                post_fs_data_log: fs::read_to_string(runtime_dir.join("post-fs-data.log")).ok(),
                service_log: fs::read_to_string(runtime_dir.join("service.log")).ok(),
                state_json: fs::read_to_string(runtime_dir.join("state.json")).ok(),
                zygisk_json: fs::read_to_string(runtime_dir.join("zygisk.json")).ok(),
                susfs_apply_log: fs::read_to_string(runtime_dir.join("susfs-apply.log"))
                    .or_else(|_| fs::read_to_string(DEFAULT_SUSFS_APPLY_LOG_PATH))
                    .ok(),
                susfs_load_log: fs::read_to_string("/data/adb/modules/susfs_guard_lkm_avd/load.log")
                    .ok(),
            };
            print_out(json, &report, || {
                format!(
                    "logs from {} (post-fs-data={} service={} state={} zygisk={} susfs_apply={})",
                    report.runtime_dir,
                    report.post_fs_data_log.is_some(),
                    report.service_log.is_some(),
                    report.state_json.is_some(),
                    report.zygisk_json.is_some(),
                    report.susfs_apply_log.is_some()
                )
            })
        }
        Commands::Susfs {
            config,
            props_dir,
            rules,
            apply_log,
            action,
        } => {
            let cfg = RuntimeConfig::load_or_default(&config)?;
            let runtime_dir = PathBuf::from(&cfg.runtime_dir);
            let live_sdk = PropStore::open(&props_dir)
                .ok()
                .and_then(|s| read_live_sdk(&s));
            let default_log = apply_log.unwrap_or_else(|| runtime_dir.join("susfs-apply.log"));
            susfs_cmd::handle_susfs_command(
                action,
                rules,
                Some(default_log),
                &runtime_dir,
                live_sdk,
                json,
                |as_json, val, human| print_out(as_json, val, || human.to_string()),
            )
        }
    }
}

fn list_profiles(
    cfg: &RuntimeConfig,
    live_sdk: Option<u32>,
    active_id: Option<&str>,
) -> Result<Vec<ProfileSummary>, String> {
    let dir = Path::new(&cfg.profiles_dir);
    let rd = fs::read_dir(dir)
        .map_err(|e| format!("cannot scan profiles_dir {}: {e}", dir.display()))?;
    let mut paths: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("toml"))
        .collect();
    paths.sort();

    let mut out = Vec::new();
    for path in paths {
        let Ok(prof) = Profile::from_file(&path) else {
            continue;
        };
        let val = validate_profile(&prof, live_sdk);
        let hw = prof.hardware.as_ref();
        let soc = prof
            .soc
            .as_ref()
            .map(|s| format!("{} {}", s.manufacturer, s.model));
        let active = active_id == Some(prof.meta.id.as_str());
        out.push(ProfileSummary {
            id: prof.meta.id,
            name: prof.meta.name,
            path: path.display().to_string(),
            target_sdk: prof.meta.target_sdk,
            arch: prof.meta.arch,
            brand: prof.build.brand,
            model: prof.build.model,
            device: prof.build.device,
            fingerprint: prof.build.fingerprint,
            soc,
            gpu_name: hw.and_then(|h| h.vulkan_device_name.clone()),
            ram_kb: hw.and_then(|h| h.ram_kb),
            cpu_cores: hw.and_then(|h| h.cpu_cores),
            battery_level: hw.and_then(|h| h.battery_level),
            valid_for_live_sdk: val.ok,
            issues: val.issues,
            active,
        });
    }
    Ok(out)
}

fn stage_profile_proc_hw(
    cfg: &RuntimeConfig,
    prof: &Profile,
    dry_run: bool,
    warnings: &mut Vec<String>,
) -> (Option<ProcStageResult>, Vec<df_vfs::OpenRedirectRule>) {
    if !cfg.spoof_proc_hw || dry_run {
        return (None, Vec::new());
    }
    let Some(ref hw) = prof.hardware else {
        return (None, Vec::new());
    };
    let spec = ProcHardwareSpec {
        ram_kb: hw.ram_kb,
        cpu_cores: hw.cpu_cores,
        cpu_max_freq_khz: hw.cpu_max_freq_khz,
        cpu_hardware: hw.cpu_hardware.clone(),
        cpu_features: hw.cpu_features.clone(),
        cpu_implementer: hw.cpu_implementer.clone(),
        cpu_part: hw.cpu_part.clone(),
    };
    match stage_proc_spoof_files(
        Path::new(DEFAULT_PROC_STAGE_DIR),
        &spec,
        Path::new(PROC_MEMINFO),
    ) {
        Ok(res) => {
            let redirects = res.redirects.clone();
            (Some(res), redirects)
        }
        Err(e) => {
            warnings.push(format!("proc hardware staging failed: {e}"));
            (None, Vec::new())
        }
    }
}

fn read_live_sdk(store: &PropStore) -> Option<u32> {
    store
        .get("ro.build.version.sdk")
        .ok()
        .flatten()
        .and_then(|e| e.value.trim().parse::<u32>().ok())
}

fn print_out<T: Serialize, F: FnOnce() -> String>(
    as_json: bool,
    value: &T,
    human: F,
) -> Result<(), String> {
    if as_json {
        let s = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
        println!("{s}");
    } else {
        println!("{}", human());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_parses_webui_config_set_and_profiles_list() {
        let cli = Cli::try_parse_from([
            "droidfackerd",
            "--json",
            "config",
            "set",
            "--profile",
            "pixel7-api36",
            "--abi-mode",
            "hybrid",
            "--spoof-gpu",
            "false",
            "--target-packages",
            "io.leemikepop.droidtells,io.leemikepop.droidtells.armonly",
        ])
        .expect("parse config set");
        assert!(cli.json);
        match cli.command {
            Commands::Config {
                action:
                    ConfigAction::Set {
                        profile,
                        abi_mode,
                        spoof_gpu,
                        target_packages,
                        ..
                    },
                ..
            } => {
                assert_eq!(profile.as_deref(), Some("pixel7-api36"));
                assert_eq!(abi_mode, Some(AbiMode::Hybrid));
                assert_eq!(spoof_gpu, Some(false));
                assert_eq!(
                    target_packages.as_deref(),
                    Some("io.leemikepop.droidtells,io.leemikepop.droidtells.armonly")
                );
            }
            _ => panic!("expected Config::Set"),
        }
    }

    #[test]
    fn list_profiles_discovers_shipped_profiles_and_validates_against_sdk() {
        let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let profiles_dir = manifest_dir.parent().unwrap().parent().unwrap().join("profiles");
        let cfg = RuntimeConfig {
            profiles_dir: profiles_dir.display().to_string(),
            ..RuntimeConfig::default()
        };
        let list = list_profiles(&cfg, Some(36), Some("pixel7-api36")).expect("list_profiles");
        assert!(list.len() >= 3);
        let p36 = list.iter().find(|p| p.id == "pixel7-api36").expect("pixel7-api36");
        assert!(p36.active);
        assert!(p36.valid_for_live_sdk);
        assert_eq!(p36.gpu_name.as_deref(), Some("Mali-G710"));

        let p35 = list.iter().find(|p| p.id == "xiaomi12-api35").expect("xiaomi12-api35");
        assert!(!p35.active);
        assert!(!p35.valid_for_live_sdk);
    }

    #[test]
    fn cli_parses_susfs_subcommands() {
        let cli = Cli::try_parse_from([
            "droidfackerd",
            "--json",
            "susfs",
            "add",
            "--rule",
            "add_sus_path_loop /sdcard/TWRP",
            "--apply",
        ])
        .expect("parse susfs add");
        assert!(cli.json);
        assert!(matches!(
            cli.command,
            Commands::Susfs {
                action: SusfsAction::Add { apply: true, .. },
                ..
            }
        ));

        let cli2 = Cli::try_parse_from([
            "droidfackerd",
            "--json",
            "susfs",
            "setting",
            "--key",
            "uname",
            "--value",
            "6.1.162",
            "--value2",
            "default",
            "--save",
        ])
        .expect("parse susfs setting");
        assert!(matches!(
            cli2.command,
            Commands::Susfs {
                action: SusfsAction::Setting { save: true, .. },
                ..
            }
        ));

        let cli3 = Cli::try_parse_from([
            "droidfackerd",
            "--json",
            "susfs",
            "toggle",
            "--line",
            "1",
            "--enabled",
            "false",
        ])
        .expect("parse susfs toggle");
        assert!(matches!(
            cli3.command,
            Commands::Susfs {
                action: SusfsAction::Toggle {
                    line: 1,
                    enabled: false,
                    apply: false,
                },
                ..
            }
        ));
    }
}
