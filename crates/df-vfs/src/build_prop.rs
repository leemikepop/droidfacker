use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use thiserror::Error;

pub const SYSTEM_BUILD_PROP: &str = "/system/build.prop";

#[derive(Debug, Error)]
pub enum VfsError {
    #[error("I/O error on {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("bind-mount failed for {target}: {detail}")]
    Mount { target: String, detail: String },
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BuildPropSyncResult {
    pub staged_path: String,
    pub keys_updated: usize,
    pub keys_appended: usize,
    pub bind_mounted: bool,
    pub selinux_labeled: bool,
}

/// Deterministically rewrites `key=value` entries in a `build.prop` file while preserving
/// comments, ordering, and untouched keys. Missing override keys are appended at the end.
pub fn patch_build_prop_content(
    original: &str,
    overrides: &BTreeMap<String, String>,
) -> (String, usize, usize) {
    let mut seen = BTreeSet::new();
    let mut out = String::with_capacity(original.len() + 256);
    let mut updated = 0usize;

    for raw_line in original.split('\n') {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        let trimmed = line.trim();
        if !trimmed.is_empty() && !trimmed.starts_with('#') {
            if let Some((k, _v)) = trimmed.split_once('=') {
                let key = k.trim();
                if let Some(new_val) = overrides.get(key) {
                    out.push_str(key);
                    out.push('=');
                    out.push_str(new_val);
                    out.push('\n');
                    if seen.insert(key.to_string()) {
                        updated += 1;
                    }
                    continue;
                }
            }
        }
        out.push_str(line);
        out.push('\n');
    }

    // Avoid duplicating a trailing empty newline if original ended with '\n'
    if original.ends_with('\n') && out.ends_with("\n\n") {
        out.pop();
    }

    let mut appended = 0usize;
    for (k, v) in overrides {
        if !seen.contains(k) {
            if !out.ends_with('\n') {
                out.push('\n');
            }
            out.push_str(k);
            out.push('=');
            out.push_str(v);
            out.push('\n');
            appended += 1;
        }
    }

    (out, updated, appended)
}

/// Reads `/system/build.prop`, writes a patched copy to `staged_path`, matches permissions &
/// SELinux `u:object_r:system_file:s0` label, and bind-mounts it over `/system/build.prop`.
pub fn sync_and_bind_mount_system_build_prop(
    source_path: &Path,
    staged_path: &Path,
    overrides: &BTreeMap<String, String>,
    perform_mount: bool,
) -> Result<BuildPropSyncResult, VfsError> {
    let content = fs::read_to_string(source_path).map_err(|source| VfsError::Io {
        path: source_path.display().to_string(),
        source,
    })?;

    let (patched, keys_updated, keys_appended) = patch_build_prop_content(&content, overrides);

    if let Some(parent) = staged_path.parent() {
        fs::create_dir_all(parent).map_err(|source| VfsError::Io {
            path: parent.display().to_string(),
            source,
        })?;
    }
    fs::write(staged_path, patched.as_bytes()).map_err(|source| VfsError::Io {
        path: staged_path.display().to_string(),
        source,
    })?;

    #[allow(unused_mut)]
    let mut selinux_labeled = false;
    #[allow(unused_mut)]
    let mut bind_mounted = false;

    #[cfg(target_os = "android")]
    {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;
        use std::os::unix::fs::PermissionsExt;

        let _ = fs::set_permissions(staged_path, fs::Permissions::from_mode(0o644));
        if let Some(parent) = staged_path.parent() {
            if parent.starts_with("/dev") {
                let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o755));
                if let (Ok(c_dir), Ok(c_attr), Ok(c_ctx)) = (
                    CString::new(parent.as_os_str().as_bytes()),
                    CString::new("security.selinux"),
                    CString::new("u:object_r:system_file:s0"),
                ) {
                    unsafe {
                        libc::lsetxattr(
                            c_dir.as_ptr(),
                            c_attr.as_ptr(),
                            c_ctx.as_ptr().cast(),
                            c_ctx.as_bytes_with_nul().len(),
                            0,
                        );
                    }
                }
            }
        }

        if let (Ok(c_staged), Ok(c_attr), Ok(c_ctx)) = (
            CString::new(staged_path.as_os_str().as_bytes()),
            CString::new("security.selinux"),
            CString::new("u:object_r:system_file:s0"),
        ) {
            // SAFETY: valid NUL-terminated C strings passed to lsetxattr.
            let rc = unsafe {
                libc::lsetxattr(
                    c_staged.as_ptr(),
                    c_attr.as_ptr(),
                    c_ctx.as_ptr().cast(),
                    c_ctx.as_bytes_with_nul().len(),
                    0,
                )
            };
            selinux_labeled = rc == 0;
        }

        if perform_mount {
            let c_src = CString::new(staged_path.as_os_str().as_bytes()).map_err(|e| {
                VfsError::Mount {
                    target: source_path.display().to_string(),
                    detail: e.to_string(),
                }
            })?;
            let c_dst = CString::new(source_path.as_os_str().as_bytes()).map_err(|e| {
                VfsError::Mount {
                    target: source_path.display().to_string(),
                    detail: e.to_string(),
                }
            })?;
            // SAFETY: standard Linux MS_BIND mount syscall.
            let rc = unsafe {
                libc::mount(
                    c_src.as_ptr(),
                    c_dst.as_ptr(),
                    std::ptr::null(),
                    libc::MS_BIND,
                    std::ptr::null(),
                )
            };
            if rc != 0 {
                let err = std::io::Error::last_os_error();
                return Err(VfsError::Mount {
                    target: source_path.display().to_string(),
                    detail: err.to_string(),
                });
            }
            // Remount read-only so it matches /system's RO mount attributes.
            let _ = unsafe {
                libc::mount(
                    std::ptr::null(),
                    c_dst.as_ptr(),
                    std::ptr::null(),
                    libc::MS_BIND | libc::MS_REMOUNT | libc::MS_RDONLY,
                    std::ptr::null(),
                )
            };
            bind_mounted = true;
        }
    }

    #[cfg(not(target_os = "android"))]
    let _ = perform_mount;

    Ok(BuildPropSyncResult {
        staged_path: staged_path.display().to_string(),
        keys_updated,
        keys_appended,
        bind_mounted,
        selinux_labeled,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patch_preserves_comments_and_updates_and_appends() {
        let orig = "# autogenerated\nro.system.build.id=BE2A.250530.026.D1\nro.system.build.fingerprint=google/sdk/emu:16/BE2A/1:user/release-keys\nro.other.prop=keep\n";
        let mut ov = BTreeMap::new();
        ov.insert("ro.system.build.id".into(), "BP2A.250605.031.A2".into());
        ov.insert(
            "ro.system.build.fingerprint".into(),
            "google/generic_system_google/generic:16/BP2A.250605.031.A2/13578606:user/release-keys"
                .into(),
        );
        ov.insert("ro.product.system.device".into(), "panther".into());

        let (patched, updated, appended) = patch_build_prop_content(orig, &ov);
        assert_eq!(updated, 2);
        assert_eq!(appended, 1);
        assert!(patched.contains("# autogenerated\n"));
        assert!(patched.contains("ro.system.build.id=BP2A.250605.031.A2\n"));
        assert!(patched.contains("ro.other.prop=keep\n"));
        assert!(patched.contains("ro.product.system.device=panther\n"));
    }
}
