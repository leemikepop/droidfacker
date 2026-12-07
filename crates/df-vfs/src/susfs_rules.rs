//! Dual-architecture (`arm64-v8a` + `x86_64`) SUSFS rule file engine, `/proc/susfs_*` reader,
//! live reconciliation, and safe rule applier.
//!
//! Works across both:
//! - Standard upstream/kernel SUSFS (`reboot(2)` supercall tier — ARM64 phones, ARM64 VMs, x86_64)
//! - `susfs_guard_lkm` (`avd-kernelsu-x86_64` LKM `/proc/susfs_*` live inspection & instant delete)

use crate::susfs::{
    detect_susfs, susfs_add_open_redirect, susfs_add_sus_kstat_statically, susfs_add_sus_map,
    susfs_add_sus_path, susfs_add_sus_path_loop, susfs_enable_avc_log_spoofing, susfs_enable_log,
    susfs_hide_mounts, susfs_set_cmdline_or_bootconfig_file, susfs_set_uname, KstatStaticSpec,
    SusfsStatus, SUSFS_PROC_AVC_SPOOF, SUSFS_PROC_ENABLE_LOG, SUSFS_PROC_HIDE_MODULES,
    SUSFS_PROC_HIDE_MOUNTS, SUSFS_PROC_KSTAT, SUSFS_PROC_MAP, SUSFS_PROC_OPEN_REDIRECT,
    SUSFS_PROC_PATH, SUSFS_SYS_MOUNT_STAT,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

pub const DEFAULT_SUSFS_RULES_PATH: &str = "/data/adb/droidfacker/susfs.rules";
pub const DEFAULT_SUSFS_APPLY_LOG_PATH: &str = "/data/adb/droidfacker/runtime/susfs-apply.log";
pub const MAX_SUSFS_PATH_LEN: usize = 255;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SusfsRuleCmd {
    AddSusPath {
        path: String,
    },
    AddSusPathLoop {
        path: String,
    },
    AddSusMap {
        path: String,
    },
    AddSusKstatStatically {
        spec: KstatStaticSpec,
    },
    AddOpenRedirect {
        target: String,
        redirected: String,
        uid_scheme: i32,
    },
    HideSusMntsForNonSuProcs {
        enabled: bool,
    },
    SetUname {
        release: String,
        version: String,
    },
    SetCmdlineOrBootconfig {
        file_path: String,
    },
    EnableLog {
        enabled: bool,
    },
    EnableAvcLogSpoofing {
        enabled: bool,
    },
}

impl SusfsRuleCmd {
    pub fn category(&self) -> &'static str {
        match self {
            Self::AddSusPath { .. } | Self::AddSusPathLoop { .. } => "path",
            Self::AddSusMap { .. } => "map",
            Self::AddSusKstatStatically { .. } => "kstat",
            Self::AddOpenRedirect { .. } => "open_redirect",
            Self::HideSusMntsForNonSuProcs { .. }
            | Self::SetUname { .. }
            | Self::SetCmdlineOrBootconfig { .. }
            | Self::EnableLog { .. }
            | Self::EnableAvcLogSpoofing { .. } => "setting",
        }
    }

    pub fn command_name(&self) -> &'static str {
        match self {
            Self::AddSusPath { .. } => "add_sus_path",
            Self::AddSusPathLoop { .. } => "add_sus_path_loop",
            Self::AddSusMap { .. } => "add_sus_map",
            Self::AddSusKstatStatically { .. } => "add_sus_kstat_statically",
            Self::AddOpenRedirect { .. } => "add_open_redirect",
            Self::HideSusMntsForNonSuProcs { .. } => "hide_sus_mnts_for_non_su_procs",
            Self::SetUname { .. } => "set_uname",
            Self::SetCmdlineOrBootconfig { .. } => "set_cmdline_or_bootconfig",
            Self::EnableLog { .. } => "enable_log",
            Self::EnableAvcLogSpoofing { .. } => "enable_avc_log_spoofing",
        }
    }

    pub fn format_line(&self) -> String {
        match self {
            Self::AddSusPath { path } => format!("add_sus_path {}", quote_arg(path)),
            Self::AddSusPathLoop { path } => format!("add_sus_path_loop {}", quote_arg(path)),
            Self::AddSusMap { path } => format!("add_sus_map {}", quote_arg(path)),
            Self::AddSusKstatStatically { spec } => {
                let fmt_u64 = |v: Option<u64>| v.map_or_else(|| "default".into(), |x| x.to_string());
                let fmt_i64 = |v: Option<i64>| v.map_or_else(|| "default".into(), |x| x.to_string());
                let fmt_u32 = |v: Option<u32>| v.map_or_else(|| "default".into(), |x| x.to_string());
                format!(
                    "add_sus_kstat_statically {} {} {} {} {} {} {} {} {} {} {} {} {}",
                    quote_arg(&spec.path),
                    fmt_u64(spec.ino),
                    fmt_u64(spec.dev),
                    fmt_u32(spec.nlink),
                    fmt_i64(spec.size),
                    fmt_i64(spec.atime),
                    fmt_u64(spec.atime_nsec),
                    fmt_i64(spec.mtime),
                    fmt_u64(spec.mtime_nsec),
                    fmt_i64(spec.ctime),
                    fmt_u64(spec.ctime_nsec),
                    fmt_i64(spec.blocks),
                    fmt_i64(spec.blksize),
                )
            }
            Self::AddOpenRedirect {
                target,
                redirected,
                uid_scheme,
            } => format!(
                "add_open_redirect {} {} {}",
                quote_arg(target),
                quote_arg(redirected),
                uid_scheme
            ),
            Self::HideSusMntsForNonSuProcs { enabled } => {
                format!("hide_sus_mnts_for_non_su_procs {}", i32::from(*enabled))
            }
            Self::SetUname { release, version } => {
                format!("set_uname {} {}", quote_arg(release), quote_arg(version))
            }
            Self::SetCmdlineOrBootconfig { file_path } => {
                format!("set_cmdline_or_bootconfig {}", quote_arg(file_path))
            }
            Self::EnableLog { enabled } => format!("enable_log {}", i32::from(*enabled)),
            Self::EnableAvcLogSpoofing { enabled } => {
                format!("enable_avc_log_spoofing {}", i32::from(*enabled))
            }
        }
    }

    pub fn display_target(&self) -> String {
        match self {
            Self::AddSusPath { path }
            | Self::AddSusPathLoop { path }
            | Self::AddSusMap { path } => path.clone(),
            Self::AddSusKstatStatically { spec } => spec.path.clone(),
            Self::AddOpenRedirect {
                target,
                redirected,
                uid_scheme,
            } => format!("{target} -> {redirected} (uid={uid_scheme})"),
            Self::HideSusMntsForNonSuProcs { enabled } => {
                format!("hide_sus_mnts_for_non_su_procs = {}", i32::from(*enabled))
            }
            Self::SetUname { release, version } => format!("release={release} | version={version}"),
            Self::SetCmdlineOrBootconfig { file_path } => file_path.clone(),
            Self::EnableLog { enabled } => format!("enable_log = {}", i32::from(*enabled)),
            Self::EnableAvcLogSpoofing { enabled } => {
                format!("enable_avc_log_spoofing = {}", i32::from(*enabled))
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ParsedRuleLine {
    /// 1-based line number in the rules file.
    pub line_no: usize,
    pub enabled: bool,
    pub raw: String,
    pub cmd: SusfsRuleCmd,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RuleParseError {
    pub line_no: usize,
    pub raw: String,
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ParsedRulesFile {
    pub rules: Vec<ParsedRuleLine>,
    pub errors: Vec<RuleParseError>,
}

fn quote_arg(s: &str) -> String {
    let needs_quote = s.is_empty()
        || s.bytes().any(|b| {
            b.is_ascii_whitespace()
                || matches!(
                    b,
                    b'\'' | b'"' | b'#' | b'\\' | b';' | b'|' | b'&' | b'$' | b'`' | b'<' | b'>'
                )
        });
    if !needs_quote {
        return s.to_string();
    }
    if !s.contains('\'') {
        return format!("'{s}'");
    }
    let escaped = s.replace('\\', "\\\\").replace('"', "\\\"");
    format!("\"{escaped}\"")
}

/// Safe POSIX-like tokenizer supporting single/double quotes with NO shell expansion or eval.
pub fn tokenize_rule_line(line: &str) -> Result<Vec<String>, String> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut in_token = false;
    let mut chars = line.chars().peekable();

    while let Some(c) = chars.next() {
        match c {
            ' ' | '\t' | '\r' => {
                if in_token {
                    tokens.push(std::mem::take(&mut cur));
                    in_token = false;
                }
            }
            '\'' => {
                in_token = true;
                let mut closed = false;
                for sc in chars.by_ref() {
                    if sc == '\'' {
                        closed = true;
                        break;
                    }
                    cur.push(sc);
                }
                if !closed {
                    return Err("unclosed single quote".into());
                }
            }
            '"' => {
                in_token = true;
                let mut closed = false;
                while let Some(dc) = chars.next() {
                    if dc == '"' {
                        closed = true;
                        break;
                    }
                    if dc == '\\' {
                        match chars.next() {
                            Some(esc @ ('"' | '\\')) => cur.push(esc),
                            Some(other) => {
                                cur.push('\\');
                                cur.push(other);
                            }
                            None => return Err("unterminated escape in double quote".into()),
                        }
                    } else {
                        cur.push(dc);
                    }
                }
                if !closed {
                    return Err("unclosed double quote".into());
                }
            }
            ';' | '|' | '&' | '`' | '<' | '>' => {
                return Err(format!("unquoted shell metacharacter '{c}' is not allowed"));
            }
            '$' => {
                if matches!(chars.peek(), Some('(' | '{')) {
                    return Err("command/variable substitution is not allowed".into());
                }
                in_token = true;
                cur.push(c);
            }
            '\\' => match chars.next() {
                Some(esc) => {
                    in_token = true;
                    cur.push(esc);
                }
                None => return Err("trailing backslash".into()),
            },
            _ => {
                in_token = true;
                cur.push(c);
            }
        }
    }

    if in_token {
        tokens.push(cur);
    }
    Ok(tokens)
}

fn validate_path(path: &str, label: &str) -> Result<String, String> {
    if path.is_empty() {
        return Err(format!("{label} cannot be empty"));
    }
    if path.len() > MAX_SUSFS_PATH_LEN {
        return Err(format!(
            "{label} exceeds {MAX_SUSFS_PATH_LEN} bytes ({} bytes)",
            path.len()
        ));
    }
    if path.bytes().any(|b| b == 0 || b == b'\n' || b == b'\r') {
        return Err(format!("{label} contains invalid control bytes"));
    }
    Ok(path.to_string())
}

fn parse_01(val: &str, label: &str) -> Result<bool, String> {
    match val {
        "0" => Ok(false),
        "1" => Ok(true),
        _ => Err(format!("{label} must be 0 or 1, got '{val}'")),
    }
}

fn parse_opt_u64(val: &str, label: &str) -> Result<Option<u64>, String> {
    if val == "default" {
        Ok(None)
    } else {
        val.parse::<u64>()
            .map(Some)
            .map_err(|_| format!("invalid {label} '{val}' (expected integer or 'default')"))
    }
}

fn parse_opt_i64(val: &str, label: &str) -> Result<Option<i64>, String> {
    if val == "default" {
        Ok(None)
    } else {
        val.parse::<i64>()
            .map(Some)
            .map_err(|_| format!("invalid {label} '{val}' (expected integer or 'default')"))
    }
}

fn parse_opt_u32(val: &str, label: &str) -> Result<Option<u32>, String> {
    if val == "default" {
        Ok(None)
    } else {
        val.parse::<u32>()
            .map(Some)
            .map_err(|_| format!("invalid {label} '{val}' (expected integer or 'default')"))
    }
}

/// Parses a single command line (without `#off ` prefix) into a whitelisted `SusfsRuleCmd`.
pub fn parse_rule_command(line: &str) -> Result<SusfsRuleCmd, String> {
    let tokens = tokenize_rule_line(line)?;
    if tokens.is_empty() {
        return Err("empty rule".into());
    }
    let cmd = tokens[0].as_str();
    let args = &tokens[1..];
    match cmd {
        "add_sus_path" => {
            if args.len() != 1 {
                return Err("add_sus_path requires exactly 1 argument: <path>".into());
            }
            Ok(SusfsRuleCmd::AddSusPath {
                path: validate_path(&args[0], "path")?,
            })
        }
        "add_sus_path_loop" => {
            if args.len() != 1 {
                return Err("add_sus_path_loop requires exactly 1 argument: <path>".into());
            }
            Ok(SusfsRuleCmd::AddSusPathLoop {
                path: validate_path(&args[0], "path")?,
            })
        }
        "add_sus_map" => {
            if args.len() != 1 {
                return Err("add_sus_map requires exactly 1 argument: <path>".into());
            }
            Ok(SusfsRuleCmd::AddSusMap {
                path: validate_path(&args[0], "path")?,
            })
        }
        "add_sus_kstat_statically" => {
            if args.len() != 13 {
                return Err(
                    "add_sus_kstat_statically requires 13 arguments: <path> <12 stat fields or 'default'>"
                        .into(),
                );
            }
            Ok(SusfsRuleCmd::AddSusKstatStatically {
                spec: KstatStaticSpec {
                    path: validate_path(&args[0], "path")?,
                    ino: parse_opt_u64(&args[1], "ino")?,
                    dev: parse_opt_u64(&args[2], "dev")?,
                    nlink: parse_opt_u32(&args[3], "nlink")?,
                    size: parse_opt_i64(&args[4], "size")?,
                    atime: parse_opt_i64(&args[5], "atime")?,
                    atime_nsec: parse_opt_u64(&args[6], "atime_nsec")?,
                    mtime: parse_opt_i64(&args[7], "mtime")?,
                    mtime_nsec: parse_opt_u64(&args[8], "mtime_nsec")?,
                    ctime: parse_opt_i64(&args[9], "ctime")?,
                    ctime_nsec: parse_opt_u64(&args[10], "ctime_nsec")?,
                    blocks: parse_opt_i64(&args[11], "blocks")?,
                    blksize: parse_opt_i64(&args[12], "blksize")?,
                },
            })
        }
        "add_open_redirect" => {
            if args.len() != 3 {
                return Err(
                    "add_open_redirect requires 3 arguments: <target> <redirected> <uid_scheme>"
                        .into(),
                );
            }
            let uid_scheme = args[2]
                .parse::<i32>()
                .map_err(|_| format!("invalid uid_scheme '{}'", args[2]))?;
            if !(0..=4).contains(&uid_scheme) {
                return Err(format!("uid_scheme must be in 0..=4, got {uid_scheme}"));
            }
            Ok(SusfsRuleCmd::AddOpenRedirect {
                target: validate_path(&args[0], "target")?,
                redirected: validate_path(&args[1], "redirected")?,
                uid_scheme,
            })
        }
        "hide_sus_mnts_for_non_su_procs" => {
            if args.len() != 1 {
                return Err("hide_sus_mnts_for_non_su_procs requires 1 argument: <0|1>".into());
            }
            Ok(SusfsRuleCmd::HideSusMntsForNonSuProcs {
                enabled: parse_01(&args[0], "enabled")?,
            })
        }
        "set_uname" => {
            if args.len() != 2 {
                return Err("set_uname requires 2 arguments: <release> <version>".into());
            }
            if args[0].len() > 64 || args[1].len() > 64 {
                return Err("uname release/version cannot exceed 64 bytes".into());
            }
            Ok(SusfsRuleCmd::SetUname {
                release: args[0].clone(),
                version: args[1].clone(),
            })
        }
        "set_cmdline_or_bootconfig" => {
            if args.len() != 1 {
                return Err("set_cmdline_or_bootconfig requires 1 argument: <file>".into());
            }
            Ok(SusfsRuleCmd::SetCmdlineOrBootconfig {
                file_path: validate_path(&args[0], "file")?,
            })
        }
        "enable_log" => {
            if args.len() != 1 {
                return Err("enable_log requires 1 argument: <0|1>".into());
            }
            Ok(SusfsRuleCmd::EnableLog {
                enabled: parse_01(&args[0], "enabled")?,
            })
        }
        "enable_avc_log_spoofing" => {
            if args.len() != 1 {
                return Err("enable_avc_log_spoofing requires 1 argument: <0|1>".into());
            }
            Ok(SusfsRuleCmd::EnableAvcLogSpoofing {
                enabled: parse_01(&args[0], "enabled")?,
            })
        }
        other => Err(format!("unsupported or non-whitelisted command '{other}'")),
    }
}

/// Parses an entire `susfs.rules` file, preserving `#off` disabled rules and collecting line errors.
pub fn parse_rules_content(content: &str) -> ParsedRulesFile {
    let mut out = ParsedRulesFile::default();
    for (idx, raw_line) in content.lines().enumerate() {
        let line_no = idx + 1;
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let (enabled, body) = if let Some(rest) = trimmed.strip_prefix("#off ") {
            (false, rest.trim())
        } else if let Some(rest) = trimmed.strip_prefix("#off\t") {
            (false, rest.trim())
        } else if trimmed.starts_with('#') {
            continue;
        } else {
            (true, trimmed)
        };

        if body.is_empty() {
            continue;
        }
        match parse_rule_command(body) {
            Ok(cmd) => out.rules.push(ParsedRuleLine {
                line_no,
                enabled,
                raw: trimmed.to_string(),
                cmd,
            }),
            Err(message) => out.errors.push(RuleParseError {
                line_no,
                raw: trimmed.to_string(),
                message,
            }),
        }
    }
    out
}

/// Atomically writes `susfs.rules` with LF endings and `0600` permissions on Unix.
pub fn write_rules_atomic(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create dir {}: {e}", parent.display()))?;
    }
    let normalized = content.replace("\r\n", "\n");
    let final_text = if normalized.is_empty() || normalized.ends_with('\n') {
        normalized
    } else {
        format!("{normalized}\n")
    };

    let tmp_path = path.with_extension("rules.tmp");
    fs::write(&tmp_path, final_text.as_bytes())
        .map_err(|e| format!("write {}: {e}", tmp_path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp_path, fs::Permissions::from_mode(0o600));
    }
    fs::rename(&tmp_path, path)
        .map_err(|e| format!("rename {} -> {}: {e}", tmp_path.display(), path.display()))?;
    Ok(())
}

/// Formats kernel negative errno codes cleanly for UI display.
pub fn format_errno(code: i32) -> String {
    let abs = code.unsigned_abs();
    let name = match abs {
        1 => "EPERM",
        2 => "ENOENT",
        12 => "ENOMEM",
        13 => "EACCES",
        14 => "EFAULT",
        17 => "EEXIST",
        22 => "EINVAL",
        38 => "ENOSYS",
        95 => "EOPNOTSUPP",
        126 => "ERR_CMD_NOT_SUPPORTED",
        _ => "ERR",
    };
    format!("{name} ({code})")
}

/// Executes a single `SusfsRuleCmd` directly via native `reboot(2)` SUSFS supercall.
pub fn execute_rule_cmd(cmd: &SusfsRuleCmd) -> Result<(), i32> {
    match cmd {
        SusfsRuleCmd::AddSusPath { path } => susfs_add_sus_path(path),
        SusfsRuleCmd::AddSusPathLoop { path } => susfs_add_sus_path_loop(path),
        SusfsRuleCmd::AddSusMap { path } => susfs_add_sus_map(path),
        SusfsRuleCmd::AddSusKstatStatically { spec } => susfs_add_sus_kstat_statically(spec),
        SusfsRuleCmd::AddOpenRedirect {
            target,
            redirected,
            uid_scheme,
        } => susfs_add_open_redirect(target, redirected, *uid_scheme),
        SusfsRuleCmd::HideSusMntsForNonSuProcs { enabled } => susfs_hide_mounts(*enabled),
        SusfsRuleCmd::SetUname { release, version } => susfs_set_uname(release, version),
        SusfsRuleCmd::SetCmdlineOrBootconfig { file_path } => {
            susfs_set_cmdline_or_bootconfig_file(file_path)
        }
        SusfsRuleCmd::EnableLog { enabled } => susfs_enable_log(*enabled),
        SusfsRuleCmd::EnableAvcLogSpoofing { enabled } => susfs_enable_avc_log_spoofing(*enabled),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SusfsApplyItem {
    pub line_no: usize,
    pub command: String,
    pub ok: bool,
    pub errno: i32,
    pub error_detail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SusfsApplyReport {
    pub stage: String,
    pub timestamp_secs: u64,
    pub total_attempted: usize,
    pub succeeded: usize,
    pub failed: usize,
    pub parse_errors: Vec<RuleParseError>,
    pub items: Vec<SusfsApplyItem>,
}

fn unix_timestamp_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Applies rules from `rules_path` (all enabled rules, or only lines listed in `line_filter`)
/// without aborting on individual failures, and records the JSON report to `log_path`.
pub fn apply_rules_file(
    rules_path: &Path,
    log_path: &Path,
    stage: &str,
    line_filter: Option<&[usize]>,
) -> SusfsApplyReport {
    let content = fs::read_to_string(rules_path).unwrap_or_default();
    let parsed = parse_rules_content(&content);
    let mut items = Vec::new();
    let mut succeeded = 0usize;
    let mut failed = 0usize;

    for rule in &parsed.rules {
        if let Some(filter) = line_filter {
            if !filter.contains(&rule.line_no) {
                continue;
            }
        } else if !rule.enabled {
            continue;
        }

        match execute_rule_cmd(&rule.cmd) {
            Ok(()) => {
                succeeded += 1;
                items.push(SusfsApplyItem {
                    line_no: rule.line_no,
                    command: rule.cmd.format_line(),
                    ok: true,
                    errno: 0,
                    error_detail: None,
                });
            }
            Err(code) => {
                failed += 1;
                items.push(SusfsApplyItem {
                    line_no: rule.line_no,
                    command: rule.cmd.format_line(),
                    ok: false,
                    errno: code,
                    error_detail: Some(format_errno(code)),
                });
            }
        }
    }

    let report = SusfsApplyReport {
        stage: stage.to_string(),
        timestamp_secs: unix_timestamp_secs(),
        total_attempted: succeeded + failed,
        succeeded,
        failed,
        parse_errors: parsed.errors,
        items,
    };

    // Only overwrite boot/full apply log when running full apply (or if log doesn't exist yet);
    // for single-line apply, merge line result into existing log if present.
    let to_persist = if line_filter.is_some() {
        if let Ok(prev_str) = fs::read_to_string(log_path) {
            if let Ok(mut prev) = serde_json::from_str::<SusfsApplyReport>(&prev_str) {
                for item in &report.items {
                    if let Some(slot) = prev.items.iter_mut().find(|x| x.line_no == item.line_no) {
                        *slot = item.clone();
                    } else {
                        prev.items.push(item.clone());
                    }
                }
                prev.timestamp_secs = report.timestamp_secs;
                prev.total_attempted = prev.items.len();
                prev.succeeded = prev.items.iter().filter(|x| x.ok).count();
                prev.failed = prev.items.iter().filter(|x| !x.ok).count();
                prev
            } else {
                report.clone()
            }
        } else {
            report.clone()
        }
    } else {
        report.clone()
    };

    if let Some(parent) = log_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(&to_persist) {
        let _ = fs::write(log_path, format!("{json}\n"));
    }

    report
}

// ---------------------------------------------------------------------------
// Kernel /proc/susfs_* readers & live deleters (LKM tier)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct KernelPathEntry {
    pub path: String,
    pub dev: Option<u64>,
    pub ino: Option<u64>,
    pub name: Option<String>,
    pub is_ours: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct KernelMapEntry {
    pub ino: u64,
    pub dev: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct KernelKstatEntry {
    pub path: String,
    pub ino: Option<u64>,
    pub dev: Option<u64>,
    pub flags: Option<String>,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct KernelRedirectEntry {
    pub target: String,
    pub redirected: String,
    pub uid_scheme: i32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct KernelSusfsState {
    pub proc_inspect_available: bool,
    pub paths: Vec<KernelPathEntry>,
    pub maps: Vec<KernelMapEntry>,
    pub kstats: Vec<KernelKstatEntry>,
    pub open_redirects: Vec<KernelRedirectEntry>,
    pub enable_log: Option<bool>,
    pub avc_spoof: Option<bool>,
    pub hide_sus_mnts: Option<bool>,
    pub uname_release: Option<String>,
    pub uname_version: Option<String>,
    pub bootconfig_preview: Option<String>,
    pub hide_mounts_prefixes: Vec<String>,
    pub hide_modules_names: Vec<String>,
}

pub fn normalize_path(path: &str) -> &str {
    if path.len() > 1 {
        path.trim_end_matches('/')
    } else {
        path
    }
}

/// Expands a shared-storage path across all three Android mount views
/// (`/sdcard/...`, `/storage/emulated/0/...`, `/data/media/0/...`) to counter ZWC leaks.
pub fn expand_sdcard_views(path: &str) -> Vec<String> {
    let norm = normalize_path(path);
    let prefixes = ["/sdcard/", "/storage/emulated/0/", "/data/media/0/"];
    for p in prefixes {
        if let Some(rel) = norm.strip_prefix(p) {
            if !rel.is_empty() {
                return vec![
                    format!("/sdcard/{rel}"),
                    format!("/storage/emulated/0/{rel}"),
                    format!("/data/media/0/{rel}"),
                ];
            }
        }
    }
    vec![norm.to_string()]
}

/// Scans installed modules under `modules_root` (default `/data/adb/modules`) for Zygisk runtime
/// and module `.so` libraries suitable for `add_sus_map` hiding (excluding `droidfacker` itself,
/// which is already managed built-in).
pub fn scan_zygisk_module_maps(modules_root: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let Ok(rd) = fs::read_dir(modules_root) else {
        return found;
    };
    for entry in rd.flatten() {
        let mod_dir = entry.path();
        if !mod_dir.is_dir() {
            continue;
        }
        if mod_dir.join("disable").exists() || mod_dir.join("remove").exists() {
            continue;
        }
        let mod_id = entry.file_name().to_string_lossy().to_string();
        if mod_id == "droidfacker" {
            continue;
        }
        // Zygisk runtime libraries (e.g. zygisksu/lib64/lib{zygisk,payload,zn_loader}.so)
        for sub in ["lib64", "lib"] {
            let lib_dir = mod_dir.join(sub);
            if let Ok(libs) = fs::read_dir(&lib_dir) {
                for lf in libs.flatten() {
                    let p = lf.path();
                    let name = lf.file_name().to_string_lossy().to_string();
                    if p.is_file()
                        && name.ends_with(".so")
                        && (name.contains("zygisk")
                            || name.contains("payload")
                            || name.contains("zn_loader"))
                    {
                        let s = p.to_string_lossy().replace('\\', "/");
                        if s.len() <= MAX_SUSFS_PATH_LEN {
                            found.push(s);
                        }
                    }
                }
            }
        }
        // Per-module zygisk/*.so payloads
        let zyg_dir = mod_dir.join("zygisk");
        if let Ok(zfiles) = fs::read_dir(&zyg_dir) {
            for zf in zfiles.flatten() {
                let p = zf.path();
                if p.is_file()
                    && p.extension().and_then(|s| s.to_str()) == Some("so")
                {
                    let s = p.to_string_lossy().replace('\\', "/");
                    if s.len() <= MAX_SUSFS_PATH_LEN {
                        found.push(s);
                    }
                }
            }
        }
    }
    found.sort();
    found.dedup();
    found
}

/// Parses `/proc/susfs_path` output per `docs/susfs-interface.md`.
pub fn parse_proc_susfs_path(content: &str) -> Vec<KernelPathEntry> {
    let mut out = Vec::new();
    for line in content.lines() {
        let trimmed = line.trim();
        let Some(rest) = trimmed.strip_prefix("path=") else {
            continue;
        };
        let is_ours = trimmed.contains("[ours:");
        // Path ends before `  dev=` or ` dev=`; fallback to first whitespace.
        let (path_part, meta_part) = if let Some(idx) = rest.find("  dev=") {
            (&rest[..idx], &rest[idx..])
        } else if let Some(idx) = rest.find(" dev=") {
            (&rest[..idx], &rest[idx..])
        } else {
            let mut it = rest.splitn(2, char::is_whitespace);
            (it.next().unwrap_or(""), it.next().unwrap_or(""))
        };
        let path = path_part.trim().to_string();
        if path.is_empty() {
            continue;
        }
        let mut dev = None;
        let mut ino = None;
        let mut name = None;
        for tok in meta_part.split_whitespace() {
            if let Some(v) = tok.strip_prefix("dev=") {
                dev = v.parse::<u64>().ok();
            } else if let Some(v) = tok.strip_prefix("ino=") {
                ino = v.parse::<u64>().ok();
            } else if let Some(v) = tok.strip_prefix("name=") {
                name = Some(v.to_string());
            }
        }
        out.push(KernelPathEntry {
            path,
            dev,
            ino,
            name,
            is_ours,
        });
    }
    out
}

/// Parses `/proc/susfs_map` output (`ino=<N> dev=<N>`).
pub fn parse_proc_susfs_map(content: &str) -> Vec<KernelMapEntry> {
    let mut out = Vec::new();
    for line in content.lines() {
        let mut ino = None;
        let mut dev = None;
        for tok in line.split_whitespace() {
            if let Some(v) = tok.strip_prefix("ino=") {
                ino = v.parse::<u64>().ok();
            } else if let Some(v) = tok.strip_prefix("dev=") {
                dev = v.parse::<u64>().ok();
            }
        }
        if let (Some(ino), Some(dev)) = (ino, dev) {
            out.push(KernelMapEntry { ino, dev });
        }
    }
    out
}

/// Parses `/proc/susfs_kstat` output (`/path ino=... dev=... flags=0x... [...]`).
pub fn parse_proc_susfs_kstat(content: &str) -> Vec<KernelKstatEntry> {
    let mut out = Vec::new();
    for line in content.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with('/') {
            continue;
        }
        let Some(ino_idx) = trimmed.find(" ino=") else {
            continue;
        };
        let path = trimmed[..ino_idx].trim().to_string();
        let meta = &trimmed[ino_idx..];
        let mut ino = None;
        let mut dev = None;
        let mut flags = None;
        for tok in meta.split_whitespace() {
            if let Some(v) = tok.strip_prefix("ino=") {
                ino = v.parse::<u64>().ok();
            } else if let Some(v) = tok.strip_prefix("dev=") {
                dev = v.parse::<u64>().ok();
            } else if let Some(v) = tok.strip_prefix("flags=") {
                flags = Some(v.to_string());
            }
        }
        let summary = meta
            .find('[')
            .map(|i| meta[i..].trim().to_string())
            .unwrap_or_else(|| meta.trim().to_string());
        out.push(KernelKstatEntry {
            path,
            ino,
            dev,
            flags,
            summary,
        });
    }
    out
}

/// Parses `/proc/susfs_open_redirect` output (`/target -> /redirected uid=3 (...)`).
pub fn parse_proc_susfs_open_redirect(content: &str) -> Vec<KernelRedirectEntry> {
    let mut out = Vec::new();
    for line in content.lines() {
        let trimmed = line.trim();
        let Some((lhs, rhs)) = trimmed.split_once(" -> ") else {
            continue;
        };
        let target = lhs.trim();
        if !target.starts_with('/') {
            continue;
        }
        let Some((redir_part, uid_rest)) = rhs.split_once(" uid=") else {
            continue;
        };
        let redirected = redir_part.trim();
        let uid_str = uid_rest.split_whitespace().next().unwrap_or("");
        let Ok(uid_scheme) = uid_str.parse::<i32>() else {
            continue;
        };
        out.push(KernelRedirectEntry {
            target: target.to_string(),
            redirected: redirected.to_string(),
            uid_scheme,
        });
    }
    out
}

pub fn parse_proc_bool(content: &str) -> Option<bool> {
    match content.split_whitespace().next()? {
        "0" => Some(false),
        "1" => Some(true),
        _ => None,
    }
}

pub fn parse_mount_stat_hide(content: &str) -> Option<bool> {
    let first_line = content.lines().next()?;
    for tok in first_line.split_whitespace() {
        if let Some(v) = tok.strip_prefix("hide=") {
            return match v {
                "0" => Some(false),
                "1" => Some(true),
                _ => None,
            };
        }
    }
    None
}

pub fn parse_proc_list_field(content: &str, key: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in content.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix(key) {
            for tok in rest.split_whitespace() {
                if tok != "(empty)" && tok != "(none)" {
                    out.push(tok.to_string());
                }
            }
        }
    }
    out
}

#[cfg(target_os = "android")]
fn read_live_uname() -> (Option<String>, Option<String>) {
    unsafe {
        let mut u: libc::utsname = std::mem::zeroed();
        if libc::uname(&mut u) != 0 {
            return (None, None);
        }
        let to_str = |buf: &[libc::c_char]| -> String {
            std::ffi::CStr::from_ptr(buf.as_ptr())
                .to_string_lossy()
                .into_owned()
        };
        (Some(to_str(&u.release)), Some(to_str(&u.version)))
    }
}

#[cfg(not(target_os = "android"))]
fn read_live_uname() -> (Option<String>, Option<String>) {
    (None, None)
}

/// Returns `(ino, kernel_dev)` where `kernel_dev = (major << 20) | minor` matching `/proc/susfs_map`.
#[cfg(target_os = "android")]
pub fn stat_kernel_dev_ino(path: &str) -> Option<(u64, u64)> {
    use std::ffi::CString;
    let c_path = CString::new(path).ok()?;
    let mut sb: libc::stat = unsafe { std::mem::zeroed() };
    let rc = unsafe { libc::stat(c_path.as_ptr(), &mut sb) };
    if rc != 0 {
        return None;
    }
    let maj = libc::major(sb.st_dev) as u64;
    let min = libc::minor(sb.st_dev) as u64;
    let kdev = (maj << 20) | min;
    Some((sb.st_ino as u64, kdev))
}

#[cfg(not(target_os = "android"))]
pub fn stat_kernel_dev_ino(_path: &str) -> Option<(u64, u64)> {
    None
}

/// Reads live SUSFS state from `/proc/susfs_*`, `mount_stat`, `uname`, and `/proc/bootconfig`.
pub fn read_kernel_susfs_state() -> KernelSusfsState {
    let (uname_release, uname_version) = read_live_uname();
    let bootconfig_preview = fs::read_to_string("/proc/bootconfig").ok().map(|s| {
        s.lines()
            .take(12)
            .collect::<Vec<_>>()
            .join("\n")
    });

    let proc_inspect_available = Path::new(SUSFS_PROC_PATH).exists();
    if !proc_inspect_available {
        return KernelSusfsState {
            proc_inspect_available: false,
            uname_release,
            uname_version,
            bootconfig_preview,
            ..Default::default()
        };
    }

    let paths = fs::read_to_string(SUSFS_PROC_PATH)
        .map(|s| parse_proc_susfs_path(&s))
        .unwrap_or_default();
    let maps = fs::read_to_string(SUSFS_PROC_MAP)
        .map(|s| parse_proc_susfs_map(&s))
        .unwrap_or_default();
    let kstats = fs::read_to_string(SUSFS_PROC_KSTAT)
        .map(|s| parse_proc_susfs_kstat(&s))
        .unwrap_or_default();
    let open_redirects = fs::read_to_string(SUSFS_PROC_OPEN_REDIRECT)
        .map(|s| parse_proc_susfs_open_redirect(&s))
        .unwrap_or_default();
    let enable_log = fs::read_to_string(SUSFS_PROC_ENABLE_LOG)
        .ok()
        .and_then(|s| parse_proc_bool(&s));
    let avc_spoof = fs::read_to_string(SUSFS_PROC_AVC_SPOOF)
        .ok()
        .and_then(|s| parse_proc_bool(&s));
    let hide_sus_mnts = fs::read_to_string(SUSFS_SYS_MOUNT_STAT)
        .ok()
        .and_then(|s| parse_mount_stat_hide(&s));
    let hide_mounts_prefixes = fs::read_to_string(SUSFS_PROC_HIDE_MOUNTS)
        .map(|s| parse_proc_list_field(&s, "prefixes:"))
        .unwrap_or_default();
    let hide_modules_names = fs::read_to_string(SUSFS_PROC_HIDE_MODULES)
        .map(|s| parse_proc_list_field(&s, "names:"))
        .unwrap_or_default();

    KernelSusfsState {
        proc_inspect_available: true,
        paths,
        maps,
        kstats,
        open_redirects,
        enable_log,
        avc_spoof,
        hide_sus_mnts,
        uname_release,
        uname_version,
        bootconfig_preview,
        hide_mounts_prefixes,
        hide_modules_names,
    }
}

pub fn proc_delete_rule(kind: &str, target: &str) -> Result<(), String> {
    let node = match kind {
        "path" => SUSFS_PROC_PATH,
        "map" => SUSFS_PROC_MAP,
        "kstat" => SUSFS_PROC_KSTAT,
        "open_redirect" => SUSFS_PROC_OPEN_REDIRECT,
        other => return Err(format!("unknown live rule kind '{other}'")),
    };
    if !Path::new(node).exists() {
        return Err(format!("{node} is not available on this kernel"));
    }
    validate_path(target, "target")?;
    fs::write(node, format!("del {target}\n"))
        .map_err(|e| format!("failed to write 'del {target}' to {node}: {e}"))
}

pub fn proc_advanced_cmd(kind: &str, op: &str, value: Option<&str>) -> Result<(), String> {
    let node = match kind {
        "hide_mounts" => SUSFS_PROC_HIDE_MOUNTS,
        "hide_modules" => SUSFS_PROC_HIDE_MODULES,
        other => return Err(format!("unknown advanced control '{other}'")),
    };
    if !Path::new(node).exists() {
        return Err(format!("{node} is not available on this kernel"));
    }
    let payload = match op {
        "add" | "del" | "set" => {
            let v = value
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| format!("'{op}' requires a non-empty value"))?;
            if v.bytes().any(|b| b == b'\n' || b == b'\r' || b == 0) {
                return Err("value contains invalid control characters".into());
            }
            format!("{op} {v}\n")
        }
        "clear" => "clear\n".to_string(),
        "reset" if kind == "hide_mounts" => "reset\n".to_string(),
        other => return Err(format!("unsupported op '{other}' for {kind}")),
    };
    fs::write(node, payload).map_err(|e| format!("write to {node} failed: {e}"))
}

// ---------------------------------------------------------------------------
// Reconciliation & Presets (for WebUI / JSON CLI)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SusfsCapabilities {
    /// True when native `reboot(2)` SUSFS supercalls are responding (ARM64 + x86_64).
    pub supercall: bool,
    /// True when `susfs_guard_lkm` `/proc/susfs_*` inspection & instant `del` nodes exist.
    pub proc_inspect: bool,
    /// True when `/data/adb/susfs_guard_lkm_avd/boot.d` exists.
    pub boot_hook_dir: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReconciledRule {
    pub id: String,
    pub category: String,
    pub command: String,
    pub display: String,
    /// `"saved_active"` | `"saved_inactive"` | `"saved_disabled"` | `"saved_unverified"` | `"active_unsaved"` | `"builtin"` | `"system_ours"`
    pub state: String,
    /// `"user"` | `"droidfacker"` | `"external"` | `"susfs_ours"`
    pub source: String,
    pub line_no: Option<usize>,
    pub enabled: bool,
    pub error_detail: Option<String>,
    pub can_delete_live: bool,
    pub reboot_to_undo: bool,
    /// Suggested rule string when adopting an `active_unsaved` rule.
    pub adopt_rule: Option<String>,
    /// Target path used when deleting an `active_unsaved` rule from `/proc/susfs_*`.
    pub live_delete_kind: Option<String>,
    pub live_delete_target: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SusfsPresetRule {
    pub rule: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SusfsPreset {
    pub id: String,
    pub title_en: String,
    pub title_zh: String,
    pub description_en: String,
    pub description_zh: String,
    pub rules: Vec<SusfsPresetRule>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SusfsInspectReport {
    pub status: SusfsStatus,
    pub capabilities: SusfsCapabilities,
    pub rules_path: String,
    pub apply_log_path: String,
    pub live_sdk: Option<u32>,
    pub kstat_layer_inactive: bool,
    pub settings: KernelSettingsSnapshot,
    pub rules: Vec<ReconciledRule>,
    pub parse_errors: Vec<RuleParseError>,
    pub advanced: AdvancedControlsSnapshot,
    pub last_apply: Option<SusfsApplyReport>,
    pub presets: Vec<SusfsPreset>,
    pub raw_rules_text: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct KernelSettingsSnapshot {
    pub hide_sus_mnts: Option<bool>,
    pub enable_log: Option<bool>,
    pub avc_spoof: Option<bool>,
    pub uname_release: Option<String>,
    pub uname_version: Option<String>,
    pub bootconfig_preview: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AdvancedControlsSnapshot {
    pub available: bool,
    pub hide_mounts_prefixes: Vec<String>,
    pub hide_modules_names: Vec<String>,
}

pub fn builtin_presets() -> Vec<SusfsPreset> {
    vec![
        SusfsPreset {
            id: "avd_stealth_defaults".into(),
            title_en: "Stealth Defaults (Mounts + AVC + Quiet Log)".into(),
            title_zh: "基礎隱藏設定（隱藏掛載＋AVC 偽裝＋關閉日誌）".into(),
            description_en: "Hides KernelSU mounts from non-root apps, spoofs su AVC denials as priv_app, and disables verbose SUSFS kernel logging.".into(),
            description_zh: "對一般 App 隱藏 KernelSU 掛載、將 su 的 AVC 記錄偽裝為 priv_app，並關閉多餘的 SUSFS 核心日誌。".into(),
            rules: vec![
                SusfsPresetRule {
                    rule: "hide_sus_mnts_for_non_su_procs 1".into(),
                    reason: "Hide KernelSU bind-mounts from non-su processes".into(),
                },
                SusfsPresetRule {
                    rule: "enable_avc_log_spoofing 1".into(),
                    reason: "Mask su context in SELinux AVC denials".into(),
                },
                SusfsPresetRule {
                    rule: "enable_log 0".into(),
                    reason: "Avoid SUSFS diagnostic noise in dmesg".into(),
                },
            ],
        },
        SusfsPreset {
            id: "hide_common_root_paths".into(),
            title_en: "Hide Common Root / Toolkit Paths".into(),
            title_zh: "隱藏常見 Root / 除錯工具路徑".into(),
            description_en: "Adds non-failing loop path rules for common debugging and recovery directories.".into(),
            description_zh: "以 add_sus_path_loop 加入常見除錯與 Recovery 目錄（路徑不存在也不會報錯）。".into(),
            rules: vec![
                SusfsPresetRule {
                    rule: "add_sus_path_loop /sdcard/TWRP".into(),
                    reason: "Hide TWRP recovery folder on shared storage".into(),
                },
                SusfsPresetRule {
                    rule: "add_sus_path_loop /data/local/tmp/frida-server".into(),
                    reason: "Hide Frida server binary if placed in /data/local/tmp".into(),
                },
            ],
        },
    ]
}

/// Extracts built-in SUSFS paths/maps/redirects that `droidfacker` itself applied (from `service.log`).
#[derive(Debug, Default)]
pub struct BuiltinAppliedSet {
    pub maps: HashSet<String>,
    pub paths: HashSet<String>,
    pub redirects: HashSet<(String, String, i32)>,
}

pub fn parse_builtin_applied_actions(actions: &[String]) -> BuiltinAppliedSet {
    let mut set = BuiltinAppliedSet::default();
    for act in actions {
        if let Some(p) = act
            .strip_prefix("add_sus_map(")
            .and_then(|s| s.strip_suffix(')'))
        {
            set.maps.insert(normalize_path(p).to_string());
        } else if let Some(p) = act
            .strip_prefix("add_sus_path(")
            .and_then(|s| s.strip_suffix(')'))
        {
            set.paths.insert(normalize_path(p).to_string());
        } else if let Some(inner) = act
            .strip_prefix("add_open_redirect(")
            .and_then(|s| s.strip_suffix(')'))
        {
            // Format: "<target> -> <redirected>, uid_scheme=<N>"
            if let Some((pair, uid_part)) = inner.rsplit_once(", uid_scheme=") {
                if let Some((t, r)) = pair.split_once(" -> ") {
                    if let Ok(uid) = uid_part.trim().parse::<i32>() {
                        set.redirects.insert((
                            normalize_path(t.trim()).to_string(),
                            normalize_path(r.trim()).to_string(),
                            uid,
                        ));
                    }
                }
            }
        }
    }
    set
}

#[allow(clippy::too_many_arguments)]
pub fn reconcile_susfs_state(
    status: SusfsStatus,
    kernel: KernelSusfsState,
    rules_path: &Path,
    apply_log_path: &Path,
    raw_rules_text: String,
    last_apply: Option<SusfsApplyReport>,
    builtin: &BuiltinAppliedSet,
    live_sdk: Option<u32>,
) -> SusfsInspectReport {
    let parsed = parse_rules_content(&raw_rules_text);
    let proc_ok = kernel.proc_inspect_available;

    let mut apply_errors: HashMap<usize, (bool, Option<String>)> = HashMap::new();
    if let Some(ref rep) = last_apply {
        for item in &rep.items {
            apply_errors.insert(item.line_no, (item.ok, item.error_detail.clone()));
        }
    }

    // Build lookup sets from live kernel listing
    let live_paths: HashSet<String> = kernel
        .paths
        .iter()
        .filter(|p| !p.is_ours)
        .map(|p| normalize_path(&p.path).to_string())
        .collect();
    let live_maps: HashSet<(u64, u64)> = kernel.maps.iter().map(|m| (m.ino, m.dev)).collect();
    let live_kstats: HashSet<String> = kernel
        .kstats
        .iter()
        .map(|k| normalize_path(&k.path).to_string())
        .collect();
    let live_redirects: HashSet<(String, String, i32)> = kernel
        .open_redirects
        .iter()
        .map(|r| {
            (
                normalize_path(&r.target).to_string(),
                normalize_path(&r.redirected).to_string(),
                r.uid_scheme,
            )
        })
        .collect();

    // Track which live kernel entries were claimed by saved user rules or droidfacker built-ins
    let mut claimed_paths: HashSet<String> = HashSet::new();
    let mut claimed_maps: HashSet<(u64, u64)> = HashSet::new();
    let mut claimed_kstats: HashSet<String> = HashSet::new();
    let mut claimed_redirects: HashSet<(String, String, i32)> = HashSet::new();

    let mut reconciled = Vec::new();

    // 1. Saved user rules from susfs.rules
    for rule in &parsed.rules {
        let apply_info = apply_errors.get(&rule.line_no);
        let apply_err = apply_info.and_then(|(_, e)| e.clone());
        let apply_ok = apply_info.map(|(ok, _)| *ok);

        let (state, can_delete_live, reboot_to_undo) = if !rule.enabled {
            ("saved_disabled".to_string(), false, false)
        } else {
            match &rule.cmd {
                SusfsRuleCmd::AddSusPath { path } | SusfsRuleCmd::AddSusPathLoop { path } => {
                    let norm = normalize_path(path).to_string();
                    if proc_ok {
                        if live_paths.contains(&norm) {
                            claimed_paths.insert(norm);
                            ("saved_active".into(), true, false)
                        } else {
                            ("saved_inactive".into(), false, false)
                        }
                    } else if apply_ok == Some(true) {
                        ("saved_active".into(), false, true)
                    } else if apply_ok == Some(false) {
                        ("saved_inactive".into(), false, false)
                    } else {
                        ("saved_unverified".into(), false, true)
                    }
                }
                SusfsRuleCmd::AddSusMap { path } => {
                    if proc_ok {
                        if let Some(di) = stat_kernel_dev_ino(path) {
                            if live_maps.contains(&di) {
                                claimed_maps.insert(di);
                                ("saved_active".into(), true, false)
                            } else {
                                ("saved_inactive".into(), false, false)
                            }
                        } else {
                            ("saved_unverified".into(), false, false)
                        }
                    } else if apply_ok == Some(true) {
                        ("saved_active".into(), false, true)
                    } else if apply_ok == Some(false) {
                        ("saved_inactive".into(), false, false)
                    } else {
                        ("saved_unverified".into(), false, true)
                    }
                }
                SusfsRuleCmd::AddSusKstatStatically { spec } => {
                    let norm = normalize_path(&spec.path).to_string();
                    if proc_ok {
                        if live_kstats.contains(&norm) {
                            claimed_kstats.insert(norm);
                            ("saved_active".into(), true, false)
                        } else {
                            ("saved_inactive".into(), false, false)
                        }
                    } else if apply_ok == Some(true) {
                        ("saved_active".into(), false, true)
                    } else if apply_ok == Some(false) {
                        ("saved_inactive".into(), false, false)
                    } else {
                        ("saved_unverified".into(), false, true)
                    }
                }
                SusfsRuleCmd::AddOpenRedirect {
                    target,
                    redirected,
                    uid_scheme,
                } => {
                    let key = (
                        normalize_path(target).to_string(),
                        normalize_path(redirected).to_string(),
                        *uid_scheme,
                    );
                    if proc_ok {
                        if live_redirects.contains(&key) {
                            claimed_redirects.insert(key);
                            ("saved_active".into(), true, false)
                        } else {
                            ("saved_inactive".into(), false, false)
                        }
                    } else if apply_ok == Some(true) {
                        ("saved_active".into(), false, true)
                    } else if apply_ok == Some(false) {
                        ("saved_inactive".into(), false, false)
                    } else {
                        ("saved_unverified".into(), false, true)
                    }
                }
                SusfsRuleCmd::HideSusMntsForNonSuProcs { enabled } => {
                    let active = kernel.hide_sus_mnts.map(|v| v == *enabled);
                    let st = match active.or(apply_ok) {
                        Some(true) => "saved_active",
                        Some(false) => "saved_inactive",
                        None => "saved_unverified",
                    };
                    (st.into(), true, false)
                }
                SusfsRuleCmd::EnableLog { enabled } => {
                    let active = kernel.enable_log.map(|v| v == *enabled);
                    let st = match active.or(apply_ok) {
                        Some(true) => "saved_active",
                        Some(false) => "saved_inactive",
                        None => "saved_unverified",
                    };
                    (st.into(), true, false)
                }
                SusfsRuleCmd::EnableAvcLogSpoofing { enabled } => {
                    let active = kernel.avc_spoof.map(|v| v == *enabled);
                    let st = match active.or(apply_ok) {
                        Some(true) => "saved_active",
                        Some(false) => "saved_inactive",
                        None => "saved_unverified",
                    };
                    (st.into(), true, false)
                }
                SusfsRuleCmd::SetUname { release, version } => {
                    let rel_match =
                        release == "default" || kernel.uname_release.as_deref() == Some(release);
                    let ver_match =
                        version == "default" || kernel.uname_version.as_deref() == Some(version);
                    let st = if kernel.uname_release.is_some() && rel_match && ver_match {
                        "saved_active"
                    } else if apply_ok == Some(false) {
                        "saved_inactive"
                    } else {
                        "saved_unverified"
                    };
                    (st.into(), true, false)
                }
                SusfsRuleCmd::SetCmdlineOrBootconfig { .. } => {
                    let st = if apply_ok == Some(false) {
                        "saved_inactive"
                    } else {
                        "saved_unverified"
                    };
                    (st.into(), false, true)
                }
            }
        };

        reconciled.push(ReconciledRule {
            id: format!("user-L{}", rule.line_no),
            category: rule.cmd.category().into(),
            command: rule.cmd.command_name().into(),
            display: rule.cmd.display_target(),
            state,
            source: "user".into(),
            line_no: Some(rule.line_no),
            enabled: rule.enabled,
            error_detail: if rule.enabled { apply_err } else { None },
            can_delete_live,
            reboot_to_undo,
            adopt_rule: None,
            live_delete_kind: None,
            live_delete_target: None,
        });
    }

    // 2. Claim droidfacker built-in managed rules (from service.log) so they show clearly as Built-in
    for bp in &builtin.paths {
        if !claimed_paths.contains(bp) && (!proc_ok || live_paths.contains(bp)) {
            claimed_paths.insert(bp.clone());
            reconciled.push(ReconciledRule {
                id: format!("builtin-path-{bp}"),
                category: "path".into(),
                command: "add_sus_path".into(),
                display: bp.clone(),
                state: "builtin".into(),
                source: "droidfacker".into(),
                line_no: None,
                enabled: true,
                error_detail: None,
                can_delete_live: false,
                reboot_to_undo: false,
                adopt_rule: None,
                live_delete_kind: None,
                live_delete_target: None,
            });
        }
    }
    for bm in &builtin.maps {
        if let Some(di) = stat_kernel_dev_ino(bm) {
            if live_maps.contains(&di) {
                claimed_maps.insert(di);
            }
        }
        reconciled.push(ReconciledRule {
            id: format!("builtin-map-{bm}"),
            category: "map".into(),
            command: "add_sus_map".into(),
            display: bm.clone(),
            state: "builtin".into(),
            source: "droidfacker".into(),
            line_no: None,
            enabled: true,
            error_detail: None,
            can_delete_live: false,
            reboot_to_undo: false,
            adopt_rule: None,
            live_delete_kind: None,
            live_delete_target: None,
        });
    }
    for br in &builtin.redirects {
        if !claimed_redirects.contains(br) {
            claimed_redirects.insert(br.clone());
            reconciled.push(ReconciledRule {
                id: format!("builtin-redir-{}", br.0),
                category: "open_redirect".into(),
                command: "add_open_redirect".into(),
                display: format!("{} -> {} (uid={})", br.0, br.1, br.2),
                state: "builtin".into(),
                source: "droidfacker".into(),
                line_no: None,
                enabled: true,
                error_detail: None,
                can_delete_live: false,
                reboot_to_undo: false,
                adopt_rule: None,
                live_delete_kind: None,
                live_delete_target: None,
            });
        }
    }

    // 3. Remaining live kernel rules (external / active_unsaved + SUSFS [ours] self-protection)
    if proc_ok {
        for kp in &kernel.paths {
            let norm = normalize_path(&kp.path).to_string();
            if kp.is_ours {
                reconciled.push(ReconciledRule {
                    id: format!("ours-path-{norm}"),
                    category: "path".into(),
                    command: "susfs_self_protect".into(),
                    display: kp.path.clone(),
                    state: "system_ours".into(),
                    source: "susfs_ours".into(),
                    line_no: None,
                    enabled: true,
                    error_detail: None,
                    can_delete_live: false,
                    reboot_to_undo: false,
                    adopt_rule: None,
                    live_delete_kind: None,
                    live_delete_target: None,
                });
            } else if !claimed_paths.contains(&norm) {
                let adopt = SusfsRuleCmd::AddSusPath {
                    path: kp.path.clone(),
                }
                .format_line();
                reconciled.push(ReconciledRule {
                    id: format!("ext-path-{norm}"),
                    category: "path".into(),
                    command: "add_sus_path".into(),
                    display: kp.path.clone(),
                    state: "active_unsaved".into(),
                    source: "external".into(),
                    line_no: None,
                    enabled: true,
                    error_detail: None,
                    can_delete_live: true,
                    reboot_to_undo: false,
                    adopt_rule: Some(adopt),
                    live_delete_kind: Some("path".into()),
                    live_delete_target: Some(kp.path.clone()),
                });
            }
        }

        for km in &kernel.maps {
            if !claimed_maps.contains(&(km.ino, km.dev)) {
                reconciled.push(ReconciledRule {
                    id: format!("ext-map-{}-{}", km.dev, km.ino),
                    category: "map".into(),
                    command: "add_sus_map".into(),
                    display: format!("ino={} dev={} (path unknown in /proc/susfs_map)", km.ino, km.dev),
                    state: "active_unsaved".into(),
                    source: "external".into(),
                    line_no: None,
                    enabled: true,
                    error_detail: None,
                    can_delete_live: false,
                    reboot_to_undo: false,
                    adopt_rule: None,
                    live_delete_kind: None,
                    live_delete_target: None,
                });
            }
        }

        for kk in &kernel.kstats {
            let norm = normalize_path(&kk.path).to_string();
            if !claimed_kstats.contains(&norm) {
                reconciled.push(ReconciledRule {
                    id: format!("ext-kstat-{norm}"),
                    category: "kstat".into(),
                    command: "add_sus_kstat".into(),
                    display: format!("{} {}", kk.path, kk.summary),
                    state: "active_unsaved".into(),
                    source: "external".into(),
                    line_no: None,
                    enabled: true,
                    error_detail: None,
                    can_delete_live: true,
                    reboot_to_undo: false,
                    adopt_rule: None,
                    live_delete_kind: Some("kstat".into()),
                    live_delete_target: Some(kk.path.clone()),
                });
            }
        }

        for kr in &kernel.open_redirects {
            let key = (
                normalize_path(&kr.target).to_string(),
                normalize_path(&kr.redirected).to_string(),
                kr.uid_scheme,
            );
            if !claimed_redirects.contains(&key) {
                let adopt = SusfsRuleCmd::AddOpenRedirect {
                    target: kr.target.clone(),
                    redirected: kr.redirected.clone(),
                    uid_scheme: kr.uid_scheme,
                }
                .format_line();
                reconciled.push(ReconciledRule {
                    id: format!("ext-redir-{}", kr.target),
                    category: "open_redirect".into(),
                    command: "add_open_redirect".into(),
                    display: format!("{} -> {} (uid={})", kr.target, kr.redirected, kr.uid_scheme),
                    state: "active_unsaved".into(),
                    source: "external".into(),
                    line_no: None,
                    enabled: true,
                    error_detail: None,
                    can_delete_live: true,
                    reboot_to_undo: false,
                    adopt_rule: Some(adopt),
                    live_delete_kind: Some("open_redirect".into()),
                    live_delete_target: Some(kr.target.clone()),
                });
            }
        }
    }

    let capabilities = SusfsCapabilities {
        supercall: status.loaded,
        proc_inspect: proc_ok,
        boot_hook_dir: status.boot_hook_dir_exists,
    };

    SusfsInspectReport {
        status,
        capabilities,
        rules_path: rules_path.display().to_string(),
        apply_log_path: apply_log_path.display().to_string(),
        live_sdk,
        kstat_layer_inactive: live_sdk.is_some_and(|sdk| sdk <= 34),
        settings: KernelSettingsSnapshot {
            hide_sus_mnts: kernel.hide_sus_mnts,
            enable_log: kernel.enable_log,
            avc_spoof: kernel.avc_spoof,
            uname_release: kernel.uname_release,
            uname_version: kernel.uname_version,
            bootconfig_preview: kernel.bootconfig_preview,
        },
        rules: reconciled,
        parse_errors: parsed.errors,
        advanced: AdvancedControlsSnapshot {
            available: proc_ok,
            hide_mounts_prefixes: kernel.hide_mounts_prefixes,
            hide_modules_names: kernel.hide_modules_names,
        },
        last_apply,
        presets: builtin_presets(),
        raw_rules_text,
    }
}

/// Convenience helper collecting live device status + kernel state + saved rules.
pub fn inspect_susfs_live(
    rules_path: &Path,
    apply_log_path: &Path,
    builtin_actions: &[String],
    live_sdk: Option<u32>,
) -> SusfsInspectReport {
    let status = detect_susfs();
    let kernel = read_kernel_susfs_state();
    let raw_rules_text = fs::read_to_string(rules_path).unwrap_or_default();
    let last_apply = fs::read_to_string(apply_log_path)
        .ok()
        .and_then(|s| serde_json::from_str::<SusfsApplyReport>(&s).ok());
    let builtin = parse_builtin_applied_actions(builtin_actions);
    reconcile_susfs_state(
        status,
        kernel,
        rules_path,
        apply_log_path,
        raw_rules_text,
        last_apply,
        &builtin,
        live_sdk,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokenizer_handles_quotes_and_rejects_shell_injection() {
        let toks = tokenize_rule_line(
            "set_uname default '#1 SMP PREEMPT Mon Oct 6 16:50:48 UTC 2025'",
        )
        .unwrap();
        assert_eq!(
            toks,
            vec![
                "set_uname",
                "default",
                "#1 SMP PREEMPT Mon Oct 6 16:50:48 UTC 2025"
            ]
        );

        let toks2 = tokenize_rule_line("add_sus_path   \"/data/local/tmp/my file\"").unwrap();
        assert_eq!(toks2, vec!["add_sus_path", "/data/local/tmp/my file"]);

        assert!(tokenize_rule_line("add_sus_path /tmp/a; rm -rf /").is_err());
        assert!(tokenize_rule_line("add_sus_path $(id)").is_err());
        assert!(tokenize_rule_line("add_sus_path `id`").is_err());
        assert!(tokenize_rule_line("add_sus_path 'unclosed").is_err());
    }

    #[test]
    fn parser_validates_whitelist_and_disabled_rules() {
        let sample = r#"
# User rules
add_sus_path /data/local/tmp/frida
add_sus_path_loop /sdcard/TWRP
add_sus_map /data/adb/modules/x/zygisk/x86_64.so
set_uname default '#1 SMP PREEMPT Mon Oct 6 16:50:48 UTC 2025'
hide_sus_mnts_for_non_su_procs 1
add_open_redirect /proc/cpuinfo /dev/.df_proc/cpuinfo 3
#off add_sus_path /data/local/tmp/old
show version
add_open_redirect /a /b 9
"#;
        let parsed = parse_rules_content(sample);
        assert_eq!(parsed.rules.len(), 7);
        assert!(parsed.rules[0].enabled);
        assert!(!parsed.rules[6].enabled);
        assert_eq!(parsed.errors.len(), 2);
        assert!(parsed.errors[0].message.contains("not-whitelisted") || parsed.errors[0].message.contains("unsupported"));
        assert!(parsed.errors[1].message.contains("uid_scheme"));
    }

    #[test]
    fn kstat_roundtrip_format_and_parse() {
        let line = "add_sus_kstat_statically /system/addon.d default default 2 4096 1712592355 0 default default default default 8 4096";
        let cmd = parse_rule_command(line).unwrap();
        assert_eq!(cmd.format_line(), line);
    }

    #[test]
    fn parses_proc_susfs_nodes_per_interface_spec() {
        let path_out = r#"
stat nr: 2
path=/data/local/tmp/sd1  dev=266338359 ino=66051 name=sd1
path=/proc/susfs_path  dev=20 ino=4026532987 name=susfs_path  [ours: clear/del refuse it]
"#;
        let paths = parse_proc_susfs_path(path_out);
        assert_eq!(paths.len(), 2);
        assert_eq!(paths[0].path, "/data/local/tmp/sd1");
        assert_eq!(paths[0].dev, Some(266338359));
        assert_eq!(paths[0].ino, Some(66051));
        assert!(!paths[0].is_ours);
        assert_eq!(paths[1].path, "/proc/susfs_path");
        assert!(paths[1].is_ours);

        let map_out = "rules: 1/64\nino=21 dev=7340224\n";
        let maps = parse_proc_susfs_map(map_out);
        assert_eq!(maps, vec![KernelMapEntry { ino: 21, dev: 7340224 }]);

        let kstat_out = "/data/local/tmp/kf ino=66131 dev=65079 flags=0x8 [ino=66131 dev=65079 nlink=1 size=42]\n";
        let kstats = parse_proc_susfs_kstat(kstat_out);
        assert_eq!(kstats.len(), 1);
        assert_eq!(kstats[0].path, "/data/local/tmp/kf");
        assert_eq!(kstats[0].flags.as_deref(), Some("0x8"));

        let redir_out = "/data/local/tmp/or_t -> /data/local/tmp/or_r uid=3 (ino=1 dev=2 | rev: ino=3 dev=4)\n";
        let redirs = parse_proc_susfs_open_redirect(redir_out);
        assert_eq!(redirs.len(), 1);
        assert_eq!(redirs[0].target, "/data/local/tmp/or_t");
        assert_eq!(redirs[0].redirected, "/data/local/tmp/or_r");
        assert_eq!(redirs[0].uid_scheme, 3);

        assert_eq!(parse_mount_stat_hide("hide=1 count=4\nother=2"), Some(true));
        assert_eq!(parse_proc_bool("1\n"), Some(true));
        assert_eq!(parse_proc_bool("0 extra\n"), Some(false));
        assert_eq!(
            parse_proc_list_field("prefixes: /data/adb/ /debug_ramdisk/\n", "prefixes:"),
            vec!["/data/adb/", "/debug_ramdisk/"]
        );
    }

    #[test]
    fn reconciliation_handles_both_lkm_and_arm64_upstream_tiers() {
        let rules_text = "add_sus_path /data/local/tmp/a\n#off add_sus_path /data/local/tmp/b\n";
        let status = SusfsStatus {
            loaded: true,
            version: Some("v2.3.0".into()),
            variant: Some("GKI-LKM".into()),
            features: vec![],
            proc_path_exists: true,
            lkm_module_loaded: true,
            module_card_description: None,
            boot_hook_dir_exists: true,
        };
        let kernel = KernelSusfsState {
            proc_inspect_available: true,
            paths: vec![
                KernelPathEntry {
                    path: "/data/local/tmp/a".into(),
                    dev: Some(1),
                    ino: Some(2),
                    name: Some("a".into()),
                    is_ours: false,
                },
                KernelPathEntry {
                    path: "/data/local/tmp/external".into(),
                    dev: Some(1),
                    ino: Some(3),
                    name: Some("external".into()),
                    is_ours: false,
                },
                KernelPathEntry {
                    path: "/proc/susfs_path".into(),
                    dev: Some(20),
                    ino: Some(99),
                    name: Some("susfs_path".into()),
                    is_ours: true,
                },
            ],
            ..Default::default()
        };

        let rep = reconcile_susfs_state(
            status.clone(),
            kernel,
            Path::new(DEFAULT_SUSFS_RULES_PATH),
            Path::new(DEFAULT_SUSFS_APPLY_LOG_PATH),
            rules_text.into(),
            None,
            &BuiltinAppliedSet::default(),
            Some(36),
        );
        assert!(rep.capabilities.supercall);
        assert!(rep.capabilities.proc_inspect);
        assert_eq!(rep.rules[0].state, "saved_active");
        assert!(rep.rules[0].can_delete_live);
        assert_eq!(rep.rules[1].state, "saved_disabled");
        assert!(rep.rules.iter().any(|r| r.state == "active_unsaved" && r.display == "/data/local/tmp/external"));
        assert!(rep.rules.iter().any(|r| r.state == "system_ours" && !r.can_delete_live));

        // Now simulate ARM64 kernel SUSFS (supercall works, no /proc/susfs_* nodes)
        let arm_status = SusfsStatus {
            loaded: true,
            version: Some("v2.3.0".into()),
            variant: Some("GKI".into()),
            proc_path_exists: false,
            lkm_module_loaded: false,
            ..status
        };
        let arm_apply = SusfsApplyReport {
            stage: "service".into(),
            timestamp_secs: 100,
            total_attempted: 1,
            succeeded: 1,
            failed: 0,
            parse_errors: vec![],
            items: vec![SusfsApplyItem {
                line_no: 1,
                command: "add_sus_path /data/local/tmp/a".into(),
                ok: true,
                errno: 0,
                error_detail: None,
            }],
        };
        let arm_rep = reconcile_susfs_state(
            arm_status,
            KernelSusfsState::default(),
            Path::new(DEFAULT_SUSFS_RULES_PATH),
            Path::new(DEFAULT_SUSFS_APPLY_LOG_PATH),
            rules_text.into(),
            Some(arm_apply),
            &BuiltinAppliedSet::default(),
            Some(36),
        );
        assert!(arm_rep.capabilities.supercall);
        assert!(!arm_rep.capabilities.proc_inspect);
        assert_eq!(arm_rep.rules[0].state, "saved_active");
        assert!(!arm_rep.rules[0].can_delete_live);
        assert!(arm_rep.rules[0].reboot_to_undo);
    }

    #[test]
    fn expands_sdcard_three_mount_views_and_scans_zygisk_maps() {
        let views = expand_sdcard_views("/sdcard/Android/data/com.example/");
        assert_eq!(
            views,
            vec![
                "/sdcard/Android/data/com.example",
                "/storage/emulated/0/Android/data/com.example",
                "/data/media/0/Android/data/com.example",
            ]
        );
        assert_eq!(
            expand_sdcard_views("/data/local/tmp/tool"),
            vec!["/data/local/tmp/tool"]
        );

        let tmp = std::env::temp_dir().join("df_test_scan_zygisk_maps");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join("zygisksu/lib64")).unwrap();
        fs::write(tmp.join("zygisksu/lib64/libzygisk.so"), b"elf").unwrap();
        fs::write(tmp.join("zygisksu/lib64/libpayload.so"), b"elf").unwrap();
        fs::create_dir_all(tmp.join("sample_mod/zygisk")).unwrap();
        fs::write(tmp.join("sample_mod/zygisk/arm64-v8a.so"), b"elf").unwrap();
        fs::create_dir_all(tmp.join("droidfacker/zygisk")).unwrap();
        fs::write(tmp.join("droidfacker/zygisk/x86_64.so"), b"elf").unwrap();

        let scanned = scan_zygisk_module_maps(&tmp);
        let _ = fs::remove_dir_all(&tmp);
        assert_eq!(scanned.len(), 3);
        assert!(scanned.iter().any(|p| p.ends_with("/zygisksu/lib64/libzygisk.so")));
        assert!(scanned.iter().any(|p| p.ends_with("/zygisksu/lib64/libpayload.so")));
        assert!(scanned.iter().any(|p| p.ends_with("/sample_mod/zygisk/arm64-v8a.so")));
        assert!(!scanned.iter().any(|p| p.contains("droidfacker")));
    }
}
