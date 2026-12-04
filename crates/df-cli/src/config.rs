use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub const DEFAULT_CONFIG_PATH: &str = "/data/adb/droidfacker/config.toml";
pub const DEFAULT_PROFILES_DIR: &str = "/data/adb/droidfacker/profiles";
pub const DEFAULT_RUNTIME_DIR: &str = "/data/adb/droidfacker/runtime";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AbiMode {
    #[default]
    Auto,
    Off,
    Boot,
    Hybrid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ZygiskSection {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub spoof_uname: bool,
    #[serde(default = "default_true")]
    pub spoof_supported_abis_jni: bool,
    #[serde(default = "default_true")]
    pub spoof_gpu: bool,
    #[serde(default = "default_true")]
    pub spoof_sensors: bool,
    #[serde(default)]
    pub target_packages: Vec<String>,
}

impl Default for ZygiskSection {
    fn default() -> Self {
        Self {
            enabled: true,
            spoof_uname: true,
            spoof_supported_abis_jni: true,
            spoof_gpu: true,
            spoof_sensors: true,
            target_packages: vec![
                "io.leemikepop.droidtells".into(),
                "io.leemikepop.droidtells.armonly".into(),
            ],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimeConfig {
    #[serde(default = "default_profile")]
    pub profile: String,
    #[serde(default = "default_profiles_dir")]
    pub profiles_dir: String,
    #[serde(default = "default_runtime_dir")]
    pub runtime_dir: String,
    #[serde(default)]
    pub abi_mode: AbiMode,
    #[serde(default = "default_true")]
    pub sync_system_build_prop: bool,
    #[serde(default = "default_true")]
    pub enable_susfs: bool,
    #[serde(default = "default_true")]
    pub hide_translator_maps: bool,
    #[serde(default = "default_true")]
    pub spoof_proc_hw: bool,
    #[serde(default = "default_true")]
    pub spoof_battery: bool,
    #[serde(default)]
    pub zygisk: ZygiskSection,
}

fn default_profile() -> String {
    "auto".into()
}
fn default_profiles_dir() -> String {
    DEFAULT_PROFILES_DIR.into()
}
fn default_runtime_dir() -> String {
    DEFAULT_RUNTIME_DIR.into()
}
fn default_true() -> bool {
    true
}

impl Default for RuntimeConfig {
    fn default() -> Self {
        Self {
            profile: default_profile(),
            profiles_dir: default_profiles_dir(),
            runtime_dir: default_runtime_dir(),
            abi_mode: AbiMode::Auto,
            sync_system_build_prop: true,
            enable_susfs: true,
            hide_translator_maps: true,
            spoof_proc_hw: true,
            spoof_battery: true,
            zygisk: ZygiskSection::default(),
        }
    }
}

impl RuntimeConfig {
    pub fn load_or_default(path: &Path) -> Result<Self, String> {
        if !path.is_file() {
            return Ok(Self::default());
        }
        let raw = fs::read_to_string(path)
            .map_err(|e| format!("failed to read config {}: {e}", path.display()))?;
        toml::from_str(&raw).map_err(|e| format!("failed to parse config {}: {e}", path.display()))
    }

    pub fn effective_abi_mode(&self) -> AbiMode {
        match self.abi_mode {
            AbiMode::Auto => {
                if cfg!(target_arch = "x86_64") || cfg!(target_arch = "x86") {
                    AbiMode::Hybrid
                } else {
                    AbiMode::Boot
                }
            }
            other => other,
        }
    }

    pub fn resolve_profile_path(&self, live_sdk: Option<u32>) -> Result<PathBuf, String> {
        if self.profile != "auto" {
            let direct = PathBuf::from(&self.profile);
            if direct.is_file() {
                return Ok(direct);
            }
            let by_id = PathBuf::from(&self.profiles_dir).join(format!("{}.toml", self.profile));
            if by_id.is_file() {
                return Ok(by_id);
            }
            return Err(format!(
                "profile '{}' not found (checked direct path and {})",
                self.profile,
                by_id.display()
            ));
        }

        let dir = Path::new(&self.profiles_dir);
        let rd = fs::read_dir(dir)
            .map_err(|e| format!("cannot scan profiles_dir {}: {e}", dir.display()))?;
        let mut candidates: Vec<(PathBuf, u32)> = Vec::new();
        for entry in rd.flatten() {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) != Some("toml") {
                continue;
            }
            if let Ok(prof) = df_profile::Profile::from_file(&path) {
                candidates.push((path, prof.meta.target_sdk));
            }
        }
        candidates.sort_by(|a, b| a.0.cmp(&b.0));

        if let Some(sdk) = live_sdk {
            if let Some((path, _)) = candidates.iter().find(|(_, t)| *t == sdk) {
                return Ok(path.clone());
            }
            return Err(format!(
                "no profile matching live SDK_INT={sdk} found in {}",
                dir.display()
            ));
        }

        candidates
            .into_iter()
            .next()
            .map(|(p, _)| p)
            .ok_or_else(|| format!("no .toml profiles found in {}", dir.display()))
    }
}

/// Compact runtime policy serialized to `<runtime_dir>/zygisk.json` for `df-zygisk`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ZygiskRuntimePolicy {
    pub enabled: bool,
    pub spoof_uname: bool,
    pub uname_machine: String,
    pub uname_release: Option<String>,
    pub spoof_supported_abis_jni: bool,
    pub abilist: Vec<String>,
    pub abilist64: Vec<String>,
    pub abilist32: Vec<String>,
    pub spoof_gpu: bool,
    pub spoof_sensors: bool,
    pub vulkan_vendor_id: Option<u32>,
    pub vulkan_device_id: Option<u32>,
    pub vulkan_device_type: Option<u32>,
    pub vulkan_device_name: Option<String>,
    pub gles_vendor: Option<String>,
    pub gles_renderer: Option<String>,
    pub gles_version: Option<String>,
    pub target_packages: Vec<String>,
}
