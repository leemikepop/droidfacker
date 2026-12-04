use serde::{Deserialize, Serialize};

pub const ZYGISK_POLICY_PATH: &str = "/data/adb/droidfacker/runtime/zygisk.json";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ZygiskPolicy {
    pub enabled: bool,
    pub spoof_uname: bool,
    pub uname_machine: String,
    pub uname_release: Option<String>,
    pub spoof_supported_abis_jni: bool,
    pub abilist: Vec<String>,
    pub target_packages: Vec<String>,
}

/// Checks whether an app process `nice_name` (e.g. `io.leemikepop.droidtells` or
/// `io.leemikepop.droidtells:remote`) matches the configured target list.
pub fn matches_target_package(process_name: &str, targets: &[String]) -> bool {
    let base_pkg = process_name.split(':').next().unwrap_or(process_name);
    for t in targets {
        if t == "*" || t == base_pkg || t == process_name {
            return true;
        }
    }
    false
}

/// Copies a Rust `&str` safely into a fixed-size C `char[N]` buffer (such as `utsname.machine`)
/// with guaranteed NUL termination and zero-padded tail.
pub fn copy_cstr_truncated(dst: &mut [u8], value: &str) {
    if dst.is_empty() {
        return;
    }
    dst.fill(0);
    let max_len = dst.len() - 1;
    let bytes = value.as_bytes();
    let n = bytes.len().min(max_len);
    dst[..n].copy_from_slice(&bytes[..n]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_package_matching_handles_subprocesses_and_wildcard() {
        let targets = vec![
            "io.leemikepop.droidtells".into(),
            "io.leemikepop.droidtells.armonly".into(),
        ];
        assert!(matches_target_package("io.leemikepop.droidtells", &targets));
        assert!(matches_target_package("io.leemikepop.droidtells:probe", &targets));
        assert!(matches_target_package("io.leemikepop.droidtells.armonly", &targets));
        assert!(!matches_target_package("com.android.settings", &targets));
        assert!(matches_target_package("any.pkg", &["*".into()]));
    }

    #[test]
    fn copy_cstr_zero_pads_and_truncates_safely() {
        let mut buf = [0xAAu8; 8];
        copy_cstr_truncated(&mut buf, "aarch64");
        assert_eq!(&buf, b"aarch64\0");

        let mut short = [0xAAu8; 5];
        copy_cstr_truncated(&mut short, "aarch64");
        assert_eq!(&short, b"aarc\0");
    }
}
