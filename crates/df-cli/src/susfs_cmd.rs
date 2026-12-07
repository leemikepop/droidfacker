//! `droidfackerd susfs` subcommands for dual-architecture (`arm64-v8a` + `x86_64`) SUSFS rule management.

use clap::Subcommand;
use df_vfs::{
    apply_rules_file, builtin_presets, execute_rule_cmd, expand_sdcard_views, format_errno,
    inspect_susfs_live, parse_rule_command, parse_rules_content, proc_advanced_cmd,
    proc_delete_rule, scan_zygisk_module_maps, write_rules_atomic, SusfsRuleCmd,
    DEFAULT_PROC_STAGE_DIR, DEFAULT_SUSFS_APPLY_LOG_PATH, DEFAULT_SUSFS_RULES_PATH,
};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

pub const SUSFS_BOOT_DONE_MARKER: &str = "/dev/.df_proc/susfs_rules_boot_done";

#[derive(Subcommand)]
pub enum SusfsAction {
    /// Inspect SUSFS status, capabilities, kernel rules, saved rules, settings, and presets
    Inspect,
    /// Apply enabled rules from susfs.rules (or a single 1-based line)
    Apply {
        #[arg(long, default_value = "manual")]
        stage: String,
        #[arg(long)]
        line: Option<usize>,
    },
    /// Validate and append a single rule line to susfs.rules (optionally apply immediately)
    Add {
        #[arg(long)]
        rule: String,
        #[arg(long)]
        apply: bool,
        /// Expand /sdcard, /storage/emulated/0, and /data/media/0 views for path rules
        #[arg(long)]
        expand_sdcard: bool,
    },
    /// Enable or disable (#off) a rule by 1-based line number
    Toggle {
        #[arg(long)]
        line: usize,
        #[arg(long, action = clap::ArgAction::Set)]
        enabled: bool,
        #[arg(long)]
        apply: bool,
    },
    /// Remove a rule from susfs.rules by 1-based line number (and optionally undo live)
    Delete {
        #[arg(long)]
        line: usize,
        #[arg(long)]
        live: bool,
    },
    /// Delete an external (unsaved) rule directly from /proc/susfs_*
    DeleteLive {
        /// Rule kind: path | map | kstat | open_redirect
        #[arg(long)]
        kind: String,
        #[arg(long)]
        target: String,
    },
    /// Adopt an external live rule into susfs.rules without re-applying
    Adopt {
        #[arg(long)]
        rule: String,
    },
    /// Validate and atomically replace the full susfs.rules text (base64 encoded)
    SetRaw {
        #[arg(long)]
        content_b64: String,
    },
    /// Change a SUSFS setting immediately and optionally persist it in susfs.rules
    Setting {
        /// hide_mounts | enable_log | avc_spoof | uname | bootconfig
        #[arg(long)]
        key: String,
        #[arg(long)]
        value: String,
        #[arg(long)]
        value2: Option<String>,
        #[arg(long)]
        save: bool,
    },
    /// LKM advanced controls for /proc/susfs_hide_mounts and /proc/susfs_hide_modules
    Advanced {
        /// hide_mounts | hide_modules
        #[arg(long)]
        kind: String,
        /// add | del | set | clear | reset
        #[arg(long)]
        op: String,
        #[arg(long)]
        value: Option<String>,
    },
    /// Add rules from a built-in preset (skipping exact duplicates) and optionally apply them
    ApplyPreset {
        #[arg(long)]
        id: String,
        #[arg(long)]
        apply: bool,
    },
    /// Scan installed Zygisk runtime/module .so files for add_sus_map hiding
    ScanZygiskMaps {
        /// Save discovered paths into susfs.rules (skipping duplicates)
        #[arg(long)]
        save: bool,
        /// Apply newly added rules immediately
        #[arg(long)]
        apply: bool,
    },
}

#[derive(Serialize)]
struct MutationResult {
    ok: bool,
    action: String,
    line_no: Option<usize>,
    applied: bool,
    apply_errno: Option<i32>,
    apply_error: Option<String>,
    live_undone: bool,
    reboot_required: bool,
    message: String,
}

fn read_builtin_susfs_actions(runtime_dir: &Path) -> Vec<String> {
    let svc_log = runtime_dir.join("service.log");
    let Ok(text) = fs::read_to_string(svc_log) else {
        return Vec::new();
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&text) else {
        return Vec::new();
    };
    val.pointer("/susfs/applied_actions")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default()
}

/// Attempts to undo a rule live in the kernel. Returns `(live_undone, reboot_required, note)`.
fn try_undo_rule_live(cmd: &SusfsRuleCmd) -> (bool, bool, String) {
    match cmd {
        SusfsRuleCmd::AddSusPath { path } | SusfsRuleCmd::AddSusPathLoop { path } => {
            match proc_delete_rule("path", path) {
                Ok(()) => (true, false, "Removed live from /proc/susfs_path.".into()),
                Err(e) => (
                    false,
                    true,
                    format!("Saved rule updated; reboot required to take effect in kernel ({e})."),
                ),
            }
        }
        SusfsRuleCmd::AddSusMap { path } => match proc_delete_rule("map", path) {
            Ok(()) => (true, false, "Removed live from /proc/susfs_map.".into()),
            Err(e) => (
                false,
                true,
                format!("Saved rule updated; reboot required to take effect in kernel ({e})."),
            ),
        },
        SusfsRuleCmd::AddSusKstatStatically { spec } => match proc_delete_rule("kstat", &spec.path)
        {
            Ok(()) => (true, false, "Removed live from /proc/susfs_kstat.".into()),
            Err(e) => (
                false,
                true,
                format!("Saved rule updated; reboot required to take effect in kernel ({e})."),
            ),
        },
        SusfsRuleCmd::AddOpenRedirect { target, .. } => {
            match proc_delete_rule("open_redirect", target) {
                Ok(()) => (
                    true,
                    false,
                    "Removed live from /proc/susfs_open_redirect.".into(),
                ),
                Err(e) => (
                    false,
                    true,
                    format!("Saved rule updated; reboot required to take effect in kernel ({e})."),
                ),
            }
        }
        SusfsRuleCmd::HideSusMntsForNonSuProcs { .. } => {
            match execute_rule_cmd(&SusfsRuleCmd::HideSusMntsForNonSuProcs { enabled: false }) {
                Ok(()) => (true, false, "Reset hide_sus_mnts_for_non_su_procs to 0.".into()),
                Err(code) => (false, true, format!("Reset failed: {}", format_errno(code))),
            }
        }
        SusfsRuleCmd::EnableLog { .. } => {
            match execute_rule_cmd(&SusfsRuleCmd::EnableLog { enabled: false }) {
                Ok(()) => (true, false, "Reset enable_log to 0.".into()),
                Err(code) => (false, true, format!("Reset failed: {}", format_errno(code))),
            }
        }
        SusfsRuleCmd::EnableAvcLogSpoofing { .. } => {
            match execute_rule_cmd(&SusfsRuleCmd::EnableAvcLogSpoofing { enabled: false }) {
                Ok(()) => (true, false, "Reset enable_avc_log_spoofing to 0.".into()),
                Err(code) => (false, true, format!("Reset failed: {}", format_errno(code))),
            }
        }
        SusfsRuleCmd::SetUname { .. } => match execute_rule_cmd(&SusfsRuleCmd::SetUname {
            release: "default".into(),
            version: "default".into(),
        }) {
            Ok(()) => (true, false, "Reset uname to default default.".into()),
            Err(code) => (false, true, format!("Reset failed: {}", format_errno(code))),
        },
        SusfsRuleCmd::SetCmdlineOrBootconfig { .. } => (
            false,
            true,
            "Bootconfig spoofing cannot be disabled live; changes take effect after reboot.".into(),
        ),
    }
}

fn read_lines(path: &Path) -> Vec<String> {
    fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .map(String::from)
        .collect()
}

fn write_lines(path: &Path, lines: &[String]) -> Result<(), String> {
    let content = if lines.is_empty() {
        String::new()
    } else {
        format!("{}\n", lines.join("\n"))
    };
    write_rules_atomic(path, &content)
}

fn upsert_setting_line(lines: &mut Vec<String>, cmd: &SusfsRuleCmd) -> usize {
    let target_name = cmd.command_name();
    let formatted = cmd.format_line();
    for (idx, line) in lines.iter_mut().enumerate() {
        let trimmed = line.trim();
        let body = trimmed
            .strip_prefix("#off ")
            .or_else(|| trimmed.strip_prefix("#off\t"))
            .unwrap_or(trimmed);
        if let Ok(parsed) = parse_rule_command(body) {
            if parsed.command_name() == target_name {
                *line = formatted;
                return idx + 1;
            }
        }
    }
    lines.push(formatted);
    lines.len()
}

pub fn decode_base64(input: &str) -> Result<Vec<u8>, String> {
    let clean: Vec<u8> = input
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    if !clean.len().is_multiple_of(4) {
        return Err("invalid base64 length".into());
    }
    let val = |b: u8| -> Result<u8, String> {
        match b {
            b'A'..=b'Z' => Ok(b - b'A'),
            b'a'..=b'z' => Ok(b - b'a' + 26),
            b'0'..=b'9' => Ok(b - b'0' + 52),
            b'+' => Ok(62),
            b'/' => Ok(63),
            _ => Err(format!("invalid base64 byte 0x{b:02x}")),
        }
    };
    let mut out = Vec::with_capacity((clean.len() / 4) * 3);
    let (chunks, _) = clean.as_chunks::<4>();
    for chunk in chunks {
        let a = val(chunk[0])?;
        let b = val(chunk[1])?;
        out.push((a << 2) | (b >> 4));
        if chunk[2] != b'=' {
            let c = val(chunk[2])?;
            out.push((b << 4) | (c >> 2));
            if chunk[3] != b'=' {
                let d = val(chunk[3])?;
                out.push((c << 6) | d);
            }
        }
    }
    Ok(out)
}

pub fn mark_susfs_boot_applied() {
    let dir = Path::new(DEFAULT_PROC_STAGE_DIR);
    if fs::create_dir_all(dir).is_ok() {
        let _ = fs::write(SUSFS_BOOT_DONE_MARKER, "1\n");
    }
}

pub fn susfs_boot_already_applied() -> bool {
    Path::new(SUSFS_BOOT_DONE_MARKER).is_file()
}

pub fn handle_susfs_command<F>(
    action: SusfsAction,
    rules_path: Option<PathBuf>,
    apply_log_path: Option<PathBuf>,
    runtime_dir: &Path,
    live_sdk: Option<u32>,
    json: bool,
    print_fn: F,
) -> Result<(), String>
where
    F: Fn(bool, &serde_json::Value, &str) -> Result<(), String>,
{
    let rules_path = rules_path.unwrap_or_else(|| PathBuf::from(DEFAULT_SUSFS_RULES_PATH));
    let apply_log_path =
        apply_log_path.unwrap_or_else(|| PathBuf::from(DEFAULT_SUSFS_APPLY_LOG_PATH));

    match action {
        SusfsAction::Inspect => {
            let builtin = read_builtin_susfs_actions(runtime_dir);
            let report = inspect_susfs_live(&rules_path, &apply_log_path, &builtin, live_sdk);
            let human = format!(
                "SUSFS loaded={} version={:?} proc_inspect={} rules={}",
                report.status.loaded,
                report.status.version,
                report.capabilities.proc_inspect,
                report.rules.len()
            );
            let val = serde_json::to_value(&report).map_err(|e| e.to_string())?;
            print_fn(json, &val, &human)
        }
        SusfsAction::Apply { stage, line } => {
            let filter = line.map(|n| vec![n]);
            let report = apply_rules_file(&rules_path, &apply_log_path, &stage, filter.as_deref());
            if line.is_none()
                && matches!(
                    stage.as_str(),
                    "post-fs-data" | "service" | "now" | "boot"
                )
            {
                mark_susfs_boot_applied();
            }
            let human = format!(
                "applied susfs.rules (stage={}): {}/{} succeeded, {} failed",
                report.stage, report.succeeded, report.total_attempted, report.failed
            );
            let val = serde_json::to_value(&report).map_err(|e| e.to_string())?;
            print_fn(json, &val, &human)
        }
        SusfsAction::Add {
            rule,
            apply,
            expand_sdcard,
        } => {
            let cmd = parse_rule_command(rule.trim())?;
            let cmds_to_add: Vec<SusfsRuleCmd> = if expand_sdcard {
                match &cmd {
                    SusfsRuleCmd::AddSusPath { path } => expand_sdcard_views(path)
                        .into_iter()
                        .map(|p| SusfsRuleCmd::AddSusPath { path: p })
                        .collect(),
                    SusfsRuleCmd::AddSusPathLoop { path } => expand_sdcard_views(path)
                        .into_iter()
                        .map(|p| SusfsRuleCmd::AddSusPathLoop { path: p })
                        .collect(),
                    _ => vec![cmd.clone()],
                }
            } else {
                vec![cmd.clone()]
            };

            let mut lines = read_lines(&rules_path);
            let existing: std::collections::HashSet<String> =
                lines.iter().map(|l| l.trim().to_string()).collect();
            let mut added_lines = Vec::new();
            for c in cmds_to_add {
                let formatted = c.format_line();
                if !existing.contains(&formatted) {
                    lines.push(formatted);
                    added_lines.push(lines.len());
                }
            }
            if !added_lines.is_empty() {
                write_lines(&rules_path, &lines)?;
            }

            let new_line = added_lines.first().copied();
            let (applied, apply_errno, apply_error) = if apply && !added_lines.is_empty() {
                let rep = apply_rules_file(
                    &rules_path,
                    &apply_log_path,
                    "manual",
                    Some(&added_lines),
                );
                let first_err = rep.items.iter().find(|i| !i.ok);
                (
                    rep.failed == 0 && rep.succeeded > 0,
                    first_err.map(|i| i.errno).or(Some(0)),
                    first_err.and_then(|i| i.error_detail.clone()),
                )
            } else {
                (false, None, None)
            };

            let count = added_lines.len();
            let res = MutationResult {
                ok: true,
                action: "add".into(),
                line_no: new_line,
                applied,
                apply_errno,
                apply_error: apply_error.clone(),
                live_undone: false,
                reboot_required: false,
                message: if count == 0 {
                    "Rule already exists in susfs.rules.".into()
                } else if apply && !applied {
                    format!(
                        "Saved {count} rule(s), but live apply returned {}",
                        apply_error.unwrap_or_else(|| "error".into())
                    )
                } else if applied {
                    format!("Added and applied {count} rule(s).")
                } else {
                    format!("Added {count} rule(s).")
                },
            };
            let val = serde_json::to_value(&res).map_err(|e| e.to_string())?;
            print_fn(json, &val, &res.message)
        }
        SusfsAction::Toggle {
            line,
            enabled,
            apply,
        } => {
            if line == 0 {
                return Err("line numbers are 1-based".into());
            }
            let mut lines = read_lines(&rules_path);
            let idx = line - 1;
            if idx >= lines.len() {
                return Err(format!("line {line} out of range (file has {} lines)", lines.len()));
            }
            let trimmed = lines[idx].trim().to_string();
            let body = trimmed
                .strip_prefix("#off ")
                .or_else(|| trimmed.strip_prefix("#off\t"))
                .unwrap_or(&trimmed)
                .trim()
                .to_string();
            let cmd = parse_rule_command(&body)?;
            lines[idx] = if enabled {
                cmd.format_line()
            } else {
                format!("#off {}", cmd.format_line())
            };
            write_lines(&rules_path, &lines)?;

            let mut applied = false;
            let mut apply_errno = None;
            let mut apply_error = None;
            let mut live_undone = false;
            let mut reboot_required = false;
            let mut message = if enabled {
                format!("Enabled rule at line {line}.")
            } else {
                format!("Disabled rule at line {line}.")
            };

            if enabled && apply {
                let rep =
                    apply_rules_file(&rules_path, &apply_log_path, "manual", Some(&[line]));
                if let Some(item) = rep.items.first() {
                    applied = item.ok;
                    apply_errno = Some(item.errno);
                    apply_error = item.error_detail.clone();
                    if item.ok {
                        message = format!("Enabled and applied rule at line {line}.");
                    } else {
                        message = format!(
                            "Enabled rule at line {line}, apply returned {}.",
                            item.error_detail.as_deref().unwrap_or("error")
                        );
                    }
                }
            } else if !enabled {
                let (undone, reboot, note) = try_undo_rule_live(&cmd);
                live_undone = undone;
                reboot_required = reboot;
                message = note;
            }

            let res = MutationResult {
                ok: true,
                action: "toggle".into(),
                line_no: Some(line),
                applied,
                apply_errno,
                apply_error,
                live_undone,
                reboot_required,
                message,
            };
            let val = serde_json::to_value(&res).map_err(|e| e.to_string())?;
            print_fn(json, &val, &res.message)
        }
        SusfsAction::Delete { line, live } => {
            if line == 0 {
                return Err("line numbers are 1-based".into());
            }
            let mut lines = read_lines(&rules_path);
            let idx = line - 1;
            if idx >= lines.len() {
                return Err(format!("line {line} out of range (file has {} lines)", lines.len()));
            }
            let removed = lines.remove(idx);
            let trimmed = removed.trim();
            let was_enabled = !trimmed.starts_with("#off");
            let body = trimmed
                .strip_prefix("#off ")
                .or_else(|| trimmed.strip_prefix("#off\t"))
                .unwrap_or(trimmed);
            let parsed = parse_rule_command(body).ok();
            write_lines(&rules_path, &lines)?;

            let (live_undone, reboot_required, message) = if live && was_enabled {
                if let Some(ref cmd) = parsed {
                    try_undo_rule_live(cmd)
                } else {
                    (false, false, format!("Removed line {line}."))
                }
            } else {
                (false, false, format!("Removed rule at line {line}."))
            };

            let res = MutationResult {
                ok: true,
                action: "delete".into(),
                line_no: Some(line),
                applied: false,
                apply_errno: None,
                apply_error: None,
                live_undone,
                reboot_required,
                message,
            };
            let val = serde_json::to_value(&res).map_err(|e| e.to_string())?;
            print_fn(json, &val, &res.message)
        }
        SusfsAction::DeleteLive { kind, target } => {
            proc_delete_rule(&kind, &target)?;
            let res = MutationResult {
                ok: true,
                action: "delete_live".into(),
                line_no: None,
                applied: false,
                apply_errno: None,
                apply_error: None,
                live_undone: true,
                reboot_required: false,
                message: format!("Deleted live {kind} rule '{target}' from kernel."),
            };
            let val = serde_json::to_value(&res).map_err(|e| e.to_string())?;
            print_fn(json, &val, &res.message)
        }
        SusfsAction::Adopt { rule } => {
            let cmd = parse_rule_command(rule.trim())?;
            let mut lines = read_lines(&rules_path);
            lines.push(cmd.format_line());
            let new_line = lines.len();
            write_lines(&rules_path, &lines)?;
            let res = MutationResult {
                ok: true,
                action: "adopt".into(),
                line_no: Some(new_line),
                applied: false,
                apply_errno: None,
                apply_error: None,
                live_undone: false,
                reboot_required: false,
                message: format!("Adopted live rule into susfs.rules at line {new_line}."),
            };
            let val = serde_json::to_value(&res).map_err(|e| e.to_string())?;
            print_fn(json, &val, &res.message)
        }
        SusfsAction::SetRaw { content_b64 } => {
            let bytes = decode_base64(&content_b64)?;
            let text = String::from_utf8(bytes).map_err(|_| "rules file must be valid UTF-8")?;
            let parsed = parse_rules_content(&text);
            if !parsed.errors.is_empty() {
                let summary = parsed
                    .errors
                    .iter()
                    .map(|e| format!("Line {}: {}", e.line_no, e.message))
                    .collect::<Vec<_>>()
                    .join("; ");
                return Err(format!("Validation failed (file not saved): {summary}"));
            }
            write_rules_atomic(&rules_path, &text)?;
            let res = MutationResult {
                ok: true,
                action: "set_raw".into(),
                line_no: None,
                applied: false,
                apply_errno: None,
                apply_error: None,
                live_undone: false,
                reboot_required: false,
                message: format!("Saved {} validated rule(s).", parsed.rules.len()),
            };
            let val = serde_json::to_value(&res).map_err(|e| e.to_string())?;
            print_fn(json, &val, &res.message)
        }
        SusfsAction::Setting {
            key,
            value,
            value2,
            save,
        } => {
            let cmd = match key.as_str() {
                "hide_mounts" => {
                    let b = value == "1" || value.eq_ignore_ascii_case("true");
                    SusfsRuleCmd::HideSusMntsForNonSuProcs { enabled: b }
                }
                "enable_log" => {
                    let b = value == "1" || value.eq_ignore_ascii_case("true");
                    SusfsRuleCmd::EnableLog { enabled: b }
                }
                "avc_spoof" => {
                    let b = value == "1" || value.eq_ignore_ascii_case("true");
                    SusfsRuleCmd::EnableAvcLogSpoofing { enabled: b }
                }
                "uname" => {
                    let ver = value2.unwrap_or_else(|| "default".into());
                    parse_rule_command(&format!(
                        "set_uname {} {}",
                        if value.contains(' ') {
                            format!("'{value}'")
                        } else {
                            value
                        },
                        if ver.contains(' ') {
                            format!("'{ver}'")
                        } else {
                            ver
                        }
                    ))?
                }
                "bootconfig" => parse_rule_command(&format!("set_cmdline_or_bootconfig '{value}'"))?,
                other => return Err(format!("unknown setting key '{other}'")),
            };

            let mut line_no = None;
            if save {
                let mut lines = read_lines(&rules_path);
                line_no = Some(upsert_setting_line(&mut lines, &cmd));
                write_lines(&rules_path, &lines)?;
            }

            let (applied, apply_errno, apply_error) = match execute_rule_cmd(&cmd) {
                Ok(()) => (true, Some(0), None),
                Err(code) => (false, Some(code), Some(format_errno(code))),
            };

            let res = MutationResult {
                ok: applied || save,
                action: "setting".into(),
                line_no,
                applied,
                apply_errno,
                apply_error: apply_error.clone(),
                live_undone: false,
                reboot_required: key == "bootconfig",
                message: if applied {
                    format!("Applied setting '{key}'{}.", if save { " and saved to susfs.rules" } else { "" })
                } else {
                    format!(
                        "Setting '{key}' supercall returned {}{}.",
                        apply_error.unwrap_or_else(|| "error".into()),
                        if save { " (saved to susfs.rules)" } else { "" }
                    )
                },
            };
            let val = serde_json::to_value(&res).map_err(|e| e.to_string())?;
            print_fn(json, &val, &res.message)
        }
        SusfsAction::Advanced { kind, op, value } => {
            proc_advanced_cmd(&kind, &op, value.as_deref())?;
            let res = MutationResult {
                ok: true,
                action: "advanced".into(),
                line_no: None,
                applied: true,
                apply_errno: Some(0),
                apply_error: None,
                live_undone: false,
                reboot_required: false,
                message: format!("Executed {op} on {kind}."),
            };
            let val = serde_json::to_value(&res).map_err(|e| e.to_string())?;
            print_fn(json, &val, &res.message)
        }
        SusfsAction::ApplyPreset { id, apply } => {
            let presets = builtin_presets();
            let preset = presets
                .iter()
                .find(|p| p.id == id)
                .ok_or_else(|| format!("unknown preset '{id}'"))?;
            let mut lines = read_lines(&rules_path);
            let existing_normalized: std::collections::HashSet<String> = lines
                .iter()
                .map(|l| l.trim().to_string())
                .collect();
            let mut added_lines = Vec::new();
            for pr in &preset.rules {
                let cmd = parse_rule_command(&pr.rule)?;
                let formatted = cmd.format_line();
                if !existing_normalized.contains(&formatted) {
                    lines.push(formatted);
                    added_lines.push(lines.len());
                }
            }
            if !added_lines.is_empty() {
                write_lines(&rules_path, &lines)?;
            }
            let mut applied_ok = false;
            if apply && !added_lines.is_empty() {
                let rep = apply_rules_file(
                    &rules_path,
                    &apply_log_path,
                    "manual",
                    Some(&added_lines),
                );
                applied_ok = rep.failed == 0;
            }
            let res = MutationResult {
                ok: true,
                action: "apply_preset".into(),
                line_no: added_lines.first().copied(),
                applied: applied_ok,
                apply_errno: None,
                apply_error: None,
                live_undone: false,
                reboot_required: false,
                message: format!(
                    "Added {} new rule(s) from preset '{}'{}.",
                    added_lines.len(),
                    preset.id,
                    if apply && !added_lines.is_empty() {
                        " and applied"
                    } else {
                        ""
                    }
                ),
            };
            let val = serde_json::to_value(&res).map_err(|e| e.to_string())?;
            print_fn(json, &val, &res.message)
        }
        SusfsAction::ScanZygiskMaps { save, apply } => {
            let discovered = scan_zygisk_module_maps(Path::new("/data/adb/modules"));
            let mut lines = read_lines(&rules_path);
            let existing: std::collections::HashSet<String> =
                lines.iter().map(|l| l.trim().to_string()).collect();

            let mut candidates = Vec::new();
            let mut added_lines = Vec::new();
            for path in &discovered {
                let cmd = SusfsRuleCmd::AddSusMap { path: path.clone() };
                let formatted = cmd.format_line();
                let already_saved = existing.contains(&formatted);
                candidates.push(serde_json::json!({
                    "path": path,
                    "rule": formatted,
                    "already_saved": already_saved,
                }));
                if save && !already_saved {
                    lines.push(formatted);
                    added_lines.push(lines.len());
                }
            }
            if save && !added_lines.is_empty() {
                write_lines(&rules_path, &lines)?;
            }
            let mut applied_count = 0usize;
            if save && apply && !added_lines.is_empty() {
                let rep = apply_rules_file(
                    &rules_path,
                    &apply_log_path,
                    "manual",
                    Some(&added_lines),
                );
                applied_count = rep.succeeded;
            }
            let out = serde_json::json!({
                "ok": true,
                "discovered_count": discovered.len(),
                "added_count": added_lines.len(),
                "applied_count": applied_count,
                "candidates": candidates,
                "message": if save {
                    format!("Saved {} new Zygisk map rule(s) ({} applied live).", added_lines.len(), applied_count)
                } else {
                    format!("Found {} Zygisk library map candidate(s).", discovered.len())
                },
            });
            let human = out["message"].as_str().unwrap_or("scan complete").to_string();
            print_fn(json, &out, &human)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_decoder_roundtrips_utf8_rules() {
        let encoded = "YWRkX3N1c19wYXRoIC9kYXRhL2xvY2FsL3RtcC9mcmlkYQo=";
        let decoded = String::from_utf8(decode_base64(encoded).unwrap()).unwrap();
        assert_eq!(decoded, "add_sus_path /data/local/tmp/frida\n");
    }
}
