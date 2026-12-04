mod config;

use clap::{Parser, Subcommand};
use config::{AbiMode, RuntimeConfig, ZygiskRuntimePolicy, DEFAULT_CONFIG_PATH};
use df_profile::{
    expand_boot_props, expand_late_abi_props, expand_system_build_prop_overrides, validate_profile,
    Profile,
};
use df_prop::store::DEFAULT_PROPS_DIR;
use df_prop::PropStore;
use df_vfs::build_prop::SYSTEM_BUILD_PROP;
use df_vfs::{
    apply_battery_spoof, apply_susfs_rules, detect_susfs, stage_proc_spoof_files,
    sync_and_bind_mount_system_build_prop, BatterySpoofReport, ProcHardwareSpec, ProcStageResult,
    SusfsConfig, DEFAULT_PROC_STAGE_DIR, PROC_MEMINFO,
};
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
    },
    /// Low-level pristine property manipulation
    Prop {
        #[arg(long, default_value = DEFAULT_PROPS_DIR)]
        props_dir: PathBuf,
        #[command(subcommand)]
        action: PropAction,
    },
    /// Show current runtime status, live SDK, arch, and SUSFS state
    Status {
        #[arg(long, default_value = DEFAULT_CONFIG_PATH)]
        config: PathBuf,
        #[arg(long, default_value = DEFAULT_PROPS_DIR)]
        props_dir: PathBuf,
    },
}

#[derive(Subcommand)]
enum PropAction {
    Get { name: String },
    Set { name: String, value: String },
    Del { name: String },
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
    effective_abi_mode: AbiMode,
    susfs: df_vfs::SusfsStatus,
    last_state_exists: bool,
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

            // Sync /system/build.prop
            let mut hide_mounts = Vec::new();
            let build_prop_sync = if cfg.sync_system_build_prop && !dry_run {
                let src = Path::new(SYSTEM_BUILD_PROP);
                if src.is_file() {
                    let staged = runtime_dir.join("system.build.prop");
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
                Some(apply_susfs_rules(&sus_cfg))
            } else {
                None
            };

            // Emit compact Zygisk runtime policy JSON
            let zygisk_policy_path = if !dry_run {
                let hw = prof.hardware.as_ref();
                let policy = ZygiskRuntimePolicy {
                    enabled: cfg.zygisk.enabled,
                    spoof_uname: cfg.zygisk.spoof_uname,
                    uname_machine: prof
                        .kernel
                        .as_ref()
                        .map(|k| k.uname_machine.clone())
                        .unwrap_or_else(|| "aarch64".into()),
                    uname_release: prof.kernel.as_ref().map(|k| k.uname_release.clone()),
                    spoof_supported_abis_jni: cfg.zygisk.spoof_supported_abis_jni,
                    abilist: prof.abi.abilist.clone(),
                    abilist64: prof.abi.abilist64.clone(),
                    abilist32: prof.abi.abilist32.clone(),
                    spoof_gpu: cfg.zygisk.spoof_gpu,
                    spoof_sensors: cfg.zygisk.spoof_sensors,
                    vulkan_vendor_id: hw.and_then(|h| h.vulkan_vendor_id),
                    vulkan_device_id: hw.and_then(|h| h.vulkan_device_id),
                    vulkan_device_type: hw.and_then(|h| h.vulkan_device_type),
                    vulkan_device_name: hw.and_then(|h| h.vulkan_device_name.clone()),
                    gles_vendor: hw.and_then(|h| h.gles_vendor.clone()),
                    gles_renderer: hw.and_then(|h| h.gles_renderer.clone()),
                    gles_version: hw.and_then(|h| h.gles_version.clone()),
                    target_packages: cfg.zygisk.target_packages.clone(),
                };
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
            let prop_summary = if effective_abi == AbiMode::Hybrid && !dry_run {
                let late_abi = expand_late_abi_props(&prof);
                Some(
                    store
                        .apply_batch(&late_abi.set, &late_abi.delete)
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
                Some(apply_susfs_rules(&sus_cfg))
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
        Commands::Audit { props_dir } => {
            let store = PropStore::open(&props_dir).map_err(|e| e.to_string())?;
            let reports = store.audit_all().map_err(|e| e.to_string())?;
            let failed = reports.iter().filter(|r| !r.ok).count();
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
            let live_sdk = PropStore::open(&props_dir)
                .ok()
                .and_then(|s| read_live_sdk(&s));
            let state_path = PathBuf::from(&cfg.runtime_dir).join("state.json");
            let report = StatusReport {
                version: env!("CARGO_PKG_VERSION"),
                arch: std::env::consts::ARCH,
                live_sdk,
                config_path: config.display().to_string(),
                effective_abi_mode: cfg.effective_abi_mode(),
                susfs: detect_susfs(),
                last_state_exists: state_path.is_file(),
            };
            print_out(json, &report, || {
                format!(
                    "droidfackerd {} ({}) | live_sdk={:?} | abi_mode={:?} | susfs_loaded={}",
                    report.version,
                    report.arch,
                    report.live_sdk,
                    report.effective_abi_mode,
                    report.susfs.loaded
                )
            })
        }
    }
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
