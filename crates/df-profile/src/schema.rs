use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ProfileError {
    #[error("failed to read profile file {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("failed to parse TOML profile {path}: {source}")]
    Parse {
        path: String,
        #[source]
        source: toml::de::Error,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Profile {
    pub meta: Meta,
    pub build: BuildInfo,
    pub api_levels: ApiLevels,
    pub partitions: Partitions,
    pub abi: AbiInfo,
    #[serde(default)]
    pub soc: Option<SocInfo>,
    #[serde(default)]
    pub kernel: Option<KernelInfo>,
    #[serde(default)]
    pub boot_state: Option<BootState>,
    #[serde(default)]
    pub hardware: Option<HardwareInfo>,
    #[serde(default)]
    pub extra_props: BTreeMap<String, String>,
}

impl Profile {
    pub fn from_toml_str(s: &str, label: &str) -> Result<Self, ProfileError> {
        toml::from_str(s).map_err(|source| ProfileError::Parse {
            path: label.to_string(),
            source,
        })
    }

    pub fn from_file(path: &Path) -> Result<Self, ProfileError> {
        let content = std::fs::read_to_string(path).map_err(|source| ProfileError::Io {
            path: path.display().to_string(),
            source,
        })?;
        Self::from_toml_str(&content, &path.display().to_string())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Meta {
    pub id: String,
    pub name: String,
    pub target_sdk: u32,
    pub arch: String,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildInfo {
    pub brand: String,
    pub manufacturer: String,
    pub model: String,
    pub device: String,
    pub product: String,
    pub board: String,
    pub hardware: String,
    pub release: String,
    #[serde(default)]
    pub release_or_codename: Option<String>,
    pub sdk_int: u32,
    pub id: String,
    pub incremental: String,
    #[serde(rename = "type")]
    pub build_type: String,
    pub tags: String,
    pub fingerprint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiLevels {
    pub first_api_level: u32,
    pub vendor_api_level: u32,
    #[serde(default)]
    pub board_api_level: Option<u32>,
    #[serde(default)]
    pub board_first_api_level: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Partitions {
    pub system_fingerprint: String,
    #[serde(default)]
    pub system_ext_fingerprint: Option<String>,
    #[serde(default)]
    pub product_fingerprint: Option<String>,
    pub vendor_fingerprint: String,
    #[serde(default)]
    pub odm_fingerprint: Option<String>,
    #[serde(default)]
    pub vendor_dlkm_fingerprint: Option<String>,
    #[serde(default)]
    pub odm_dlkm_fingerprint: Option<String>,
    #[serde(default)]
    pub system_dlkm_fingerprint: Option<String>,

    #[serde(default)]
    pub system_build_id: Option<String>,
    #[serde(default)]
    pub system_ext_build_id: Option<String>,
    #[serde(default)]
    pub product_build_id: Option<String>,
    #[serde(default)]
    pub vendor_build_id: Option<String>,
    #[serde(default)]
    pub vendor_release: Option<String>,
    #[serde(default)]
    pub vendor_device: Option<String>,
    #[serde(default)]
    pub odm_device: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AbiInfo {
    pub abilist: Vec<String>,
    #[serde(default)]
    pub abilist64: Vec<String>,
    #[serde(default)]
    pub abilist32: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SocInfo {
    pub manufacturer: String,
    pub model: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KernelInfo {
    pub uname_release: String,
    pub uname_machine: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BootState {
    #[serde(default)]
    pub verifiedbootstate: Option<String>,
    #[serde(default)]
    pub vbmeta_device_state: Option<String>,
    #[serde(default)]
    pub flash_locked: Option<String>,
    #[serde(default)]
    pub debuggable: Option<String>,
    #[serde(default)]
    pub secure: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HardwareInfo {
    #[serde(default)]
    pub ram_kb: Option<u64>,
    #[serde(default)]
    pub cpu_cores: Option<u32>,
    #[serde(default)]
    pub cpu_max_freq_khz: Option<u32>,
    #[serde(default)]
    pub cpu_hardware: Option<String>,
    #[serde(default)]
    pub cpu_features: Option<String>,
    #[serde(default)]
    pub cpu_implementer: Option<String>,
    #[serde(default)]
    pub cpu_part: Option<String>,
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
    #[serde(default)]
    pub battery_level: Option<u32>,
}
