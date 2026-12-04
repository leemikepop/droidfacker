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
    #[serde(default)]
    pub abilist64: Vec<String>,
    #[serde(default)]
    pub abilist32: Vec<String>,
    #[serde(default)]
    pub spoof_gpu: bool,
    #[serde(default)]
    pub spoof_sensors: bool,
    #[serde(default)]
    pub vulkan_vendor_id: Option<u32>,
    #[serde(default)]
    pub vulkan_device_id: Option<u32>,
    #[serde(default)]
    pub vulkan_device_type: Option<u32>,
    #[serde(default)]
    pub vulkan_device_name: Option<String>,
    #[serde(default)]
    pub gles_vendor: Option<String>,
    #[serde(default)]
    pub gles_renderer: Option<String>,
    #[serde(default)]
    pub gles_version: Option<String>,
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

/// Determines whether a process should present an ARM64 `uname().machine` based on
/// its Zygote `instruction_set` (e.g. `"arm64"` for `armOnly` on an x86_64 AVD).
pub fn is_arm_instruction_set(isa: Option<&str>) -> bool {
    matches!(isa, Some("arm64" | "arm")) || cfg!(target_arch = "aarch64")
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
    fn arm_instruction_set_detection() {
        assert!(is_arm_instruction_set(Some("arm64")));
        assert!(is_arm_instruction_set(Some("arm")));
        if !cfg!(target_arch = "aarch64") {
            assert!(!is_arm_instruction_set(Some("x86_64")));
            assert!(!is_arm_instruction_set(None));
        }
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
