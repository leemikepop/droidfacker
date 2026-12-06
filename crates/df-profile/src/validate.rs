use crate::fingerprint::{is_aosp_build_id, parse_fingerprint, release_api_levels};
use crate::schema::Profile;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoherenceIssue {
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationReport {
    pub profile_id: String,
    pub ok: bool,
    pub issues: Vec<CoherenceIssue>,
}

/// Property mutations to apply via `df-prop`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PropMutations {
    pub set: BTreeMap<String, String>,
    pub delete: Vec<String>,
}

/// Validates a device profile against every `droidtells` `build_coherence` v1 + v2 check,
/// plus ABI sanity and optional live AVD `SDK_INT` matching.
pub fn validate_profile(profile: &Profile, live_sdk: Option<u32>) -> ValidationReport {
    let mut issues = Vec::new();
    let b = &profile.build;

    if profile.meta.target_sdk != b.sdk_int {
        issues.push(CoherenceIssue {
            code: "target_sdk_mismatch".into(),
            message: format!(
                "meta.target_sdk ({}) != build.sdk_int ({})",
                profile.meta.target_sdk, b.sdk_int
            ),
        });
    }

    if let Some(sdk) = live_sdk {
        if sdk != b.sdk_int {
            issues.push(CoherenceIssue {
                code: "live_sdk_mismatch".into(),
                message: format!(
                    "profile build.sdk_int ({}) != live device SDK_INT ({sdk}); applying would trigger release_sdk_mismatch",
                    b.sdk_int
                ),
            });
        }
    }

    let parsed = match parse_fingerprint(&b.fingerprint) {
        Some(p) => Some(p),
        None => {
            issues.push(CoherenceIssue {
                code: "fingerprint_unparseable".into(),
                message: format!("cannot parse build.fingerprint: {}", b.fingerprint),
            });
            None
        }
    };

    if let Some(ref p) = parsed {
        let checks = [
            ("brand", &p.brand, &b.brand),
            ("product", &p.product, &b.product),
            ("device", &p.device, &b.device),
            ("release", &p.release, &b.release),
            ("id", &p.id, &b.id),
            ("incremental", &p.incremental, &b.incremental),
            ("type", &p.build_type, &b.build_type),
            ("tags", &p.tags, &b.tags),
        ];
        for (field, fp_val, build_val) in checks {
            if fp_val != build_val {
                issues.push(CoherenceIssue {
                    code: "fingerprint_incoherent".into(),
                    message: format!(
                        "fingerprint.{field} ({fp_val}) != build.{field} ({build_val})"
                    ),
                });
            }
        }

        // release_sdk_mismatch
        if let Some(valid_apis) = release_api_levels(&p.release) {
            let effective_sdk = live_sdk.unwrap_or(b.sdk_int);
            if !valid_apis.contains(&effective_sdk) {
                issues.push(CoherenceIssue {
                    code: "release_sdk_mismatch".into(),
                    message: format!(
                        "fingerprint release '{}' maps to {:?}, incompatible with SDK {}",
                        p.release, valid_apis, effective_sdk
                    ),
                });
            }
        }

        // partition_identity_mismatch (vendor, odm, vendor_dlkm)
        let part = &profile.partitions;
        let vendor_fps = [
            ("vendor", Some(part.vendor_fingerprint.as_str())),
            ("odm", part.odm_fingerprint.as_deref()),
            ("vendor_dlkm", part.vendor_dlkm_fingerprint.as_deref()),
        ];
        let mut parsed_vendor = Vec::new();
        for (name, opt_fp) in vendor_fps {
            if let Some(fp_str) = opt_fp {
                match parse_fingerprint(fp_str) {
                    Some(vp) => parsed_vendor.push((name, vp)),
                    None => issues.push(CoherenceIssue {
                        code: "partition_fingerprint_unparseable".into(),
                        message: format!("cannot parse {name} fingerprint: {fp_str}"),
                    }),
                }
            }
        }
        let dev_props: Vec<&str> = [part.vendor_device.as_deref(), part.odm_device.as_deref()]
            .into_iter()
            .flatten()
            .collect();

        if !parsed_vendor.is_empty() || !dev_props.is_empty() {
            let claimed_dev = p.device.to_ascii_lowercase();
            let claimed_brand = p.brand.to_ascii_lowercase();
            let fp_dev_matches = parsed_vendor
                .iter()
                .any(|(_, vp)| vp.device.to_ascii_lowercase() == claimed_dev);
            let prop_dev_matches = dev_props
                .iter()
                .any(|d| d.to_ascii_lowercase() == claimed_dev)
                && parsed_vendor
                    .iter()
                    .all(|(_, vp)| vp.brand.to_ascii_lowercase() == claimed_brand);
            if !fp_dev_matches && !prop_dev_matches {
                issues.push(CoherenceIssue {
                    code: "partition_identity_mismatch".into(),
                    message: format!(
                        "claimed device '{}' does not match vendor/odm partition identity",
                        p.device
                    ),
                });
            }
        }

        // partition_build_mismatch (system, system_ext, product)
        let claimed_aosp = is_aosp_build_id(&p.id);
        let sys_fps = [
            ("system", Some(part.system_fingerprint.as_str())),
            ("system_ext", part.system_ext_fingerprint.as_deref()),
            ("product", part.product_fingerprint.as_deref()),
        ];
        for (name, opt_fp) in sys_fps {
            if let Some(fp_str) = opt_fp {
                match parse_fingerprint(fp_str) {
                    Some(sp) => {
                        if sp.release != p.release || (claimed_aosp && sp.id != p.id) {
                            issues.push(CoherenceIssue {
                                code: "partition_build_mismatch".into(),
                                message: format!(
                                    "{name} fingerprint ({}/{}) disagrees with claimed ({}/{})",
                                    sp.release, sp.id, p.release, p.id
                                ),
                            });
                        }
                    }
                    None => issues.push(CoherenceIssue {
                        code: "partition_fingerprint_unparseable".into(),
                        message: format!("cannot parse {name} fingerprint: {fp_str}"),
                    }),
                }
            }
        }

        // vendor_build_newer_than_system
        if let Some(claimed_apis) = release_api_levels(&p.release) {
            let max_claimed = *claimed_apis.iter().max().unwrap_or(&0);
            let mut vendor_rels: Vec<(&str, String)> = Vec::new();
            for (name, opt_fp) in [
                ("vendor", Some(part.vendor_fingerprint.as_str())),
                ("odm", part.odm_fingerprint.as_deref()),
                ("vendor_dlkm", part.vendor_dlkm_fingerprint.as_deref()),
                ("odm_dlkm", part.odm_dlkm_fingerprint.as_deref()),
                ("system_dlkm", part.system_dlkm_fingerprint.as_deref()),
            ] {
                if let Some(fp_str) = opt_fp {
                    if let Some(vp) = parse_fingerprint(fp_str) {
                        vendor_rels.push((name, vp.release));
                    }
                }
            }
            if let Some(ref vr) = part.vendor_release {
                vendor_rels.push(("vendor_release", vr.clone()));
            }
            for (src, rel) in vendor_rels {
                if let Some(v_apis) = release_api_levels(&rel) {
                    let min_vendor = *v_apis.iter().min().unwrap_or(&0);
                    if min_vendor > max_claimed {
                        issues.push(CoherenceIssue {
                            code: "vendor_build_newer_than_system".into(),
                            message: format!(
                                "{src} release '{rel}' (API >= {min_vendor}) is newer than claimed release '{}' (API <= {max_claimed})",
                                p.release
                            ),
                        });
                    }
                }
            }
        }

        // partition_props_incoherent
        if claimed_aosp {
            for (key, opt_id) in [
                ("system_build_id", part.system_build_id.as_deref()),
                ("system_ext_build_id", part.system_ext_build_id.as_deref()),
                ("product_build_id", part.product_build_id.as_deref()),
            ] {
                if let Some(pid) = opt_id {
                    if pid != p.id {
                        issues.push(CoherenceIssue {
                            code: "partition_props_incoherent".into(),
                            message: format!("{key} ({pid}) != claimed build.id ({})", p.id),
                        });
                    }
                }
            }
        }
    }

    // first_api_after_sdk & vendor_api_level sanity
    let effective_sdk = live_sdk.unwrap_or(b.sdk_int);
    if profile.api_levels.first_api_level > effective_sdk {
        issues.push(CoherenceIssue {
            code: "first_api_after_sdk".into(),
            message: format!(
                "first_api_level ({}) > SDK_INT ({effective_sdk})",
                profile.api_levels.first_api_level
            ),
        });
    }
    if profile.api_levels.vendor_api_level > profile.api_levels.first_api_level {
        issues.push(CoherenceIssue {
            code: "vendor_api_after_first_api".into(),
            message: format!(
                "vendor_api_level ({}) > first_api_level ({}); cannot happen on stock firmware",
                profile.api_levels.vendor_api_level, profile.api_levels.first_api_level
            ),
        });
    }

    // ABI coherence
    let has_arm = profile.abi.abilist.iter().any(|a| a.starts_with("arm"));
    let has_x86 = profile.abi.abilist.iter().any(|a| a.starts_with("x86"));
    if has_arm && has_x86 {
        issues.push(CoherenceIssue {
            code: "mixed_arm_x86_abis".into(),
            message: format!(
                "abi.abilist mixes ARM and x86 architectures: {:?}",
                profile.abi.abilist
            ),
        });
    }

    ValidationReport {
        profile_id: profile.meta.id.clone(),
        ok: issues.is_empty(),
        issues,
    }
}

/// Expands all pre-zygote (`post-fs-data`) property mutations for the profile.
/// Set `include_abi = true` on native `arm64-v8a` AVDs (or when `abi_mode = "boot"`).
/// On `x86_64` AVDs using `abi_mode = "hybrid"`, keep `include_abi = false` here and apply
/// `expand_late_abi_props()` in `service` after zygote initializes `libndk_translation.so`.
pub fn expand_boot_props(profile: &Profile, include_abi: bool) -> PropMutations {
    let mut m = PropMutations::default();
    let b = &profile.build;
    let p = &profile.partitions;

    // Core build & product identity across main + partition namespaces
    let set = &mut m.set;
    set.insert("ro.build.fingerprint".into(), b.fingerprint.clone());
    set.insert("ro.build.id".into(), b.id.clone());
    set.insert("ro.build.display.id".into(), b.id.clone());
    set.insert("ro.build.version.incremental".into(), b.incremental.clone());
    set.insert("ro.build.version.release".into(), b.release.clone());
    set.insert(
        "ro.build.version.release_or_codename".into(),
        b.release_or_codename
            .clone()
            .unwrap_or_else(|| b.release.clone()),
    );
    set.insert("ro.build.type".into(), b.build_type.clone());
    set.insert("ro.build.tags".into(), b.tags.clone());
    set.insert("ro.build.product".into(), b.product.clone());
    set.insert("ro.build.flavor".into(), format!("{}-{}", b.product, b.build_type));

    set.insert("ro.product.brand".into(), b.brand.clone());
    set.insert("ro.product.manufacturer".into(), b.manufacturer.clone());
    set.insert("ro.product.model".into(), b.model.clone());
    set.insert("ro.product.device".into(), b.device.clone());
    set.insert("ro.product.name".into(), b.product.clone());
    set.insert("ro.product.board".into(), b.board.clone());
    set.insert("ro.hardware".into(), b.hardware.clone());
    set.insert("ro.boot.hardware".into(), b.hardware.clone());

    // Partition product properties (init derives ro.product.* from these)
    for ns in ["system", "system_ext", "product", "vendor", "odm"] {
        let dev = match ns {
            "vendor" => p.vendor_device.as_deref().unwrap_or(&b.device),
            "odm" => p.odm_device.as_deref().unwrap_or(&b.device),
            _ => &b.device,
        };
        set.insert(format!("ro.product.{ns}.brand"), b.brand.clone());
        set.insert(format!("ro.product.{ns}.manufacturer"), b.manufacturer.clone());
        set.insert(format!("ro.product.{ns}.model"), b.model.clone());
        set.insert(format!("ro.product.{ns}.device"), dev.to_string());
        set.insert(format!("ro.product.{ns}.name"), b.product.clone());
    }

    // Partition fingerprints
    set.insert("ro.system.build.fingerprint".into(), p.system_fingerprint.clone());
    set.insert("ro.vendor.build.fingerprint".into(), p.vendor_fingerprint.clone());
    if let Some(ref v) = p.system_ext_fingerprint {
        set.insert("ro.system_ext.build.fingerprint".into(), v.clone());
    }
    if let Some(ref v) = p.product_fingerprint {
        set.insert("ro.product.build.fingerprint".into(), v.clone());
    }
    if let Some(ref v) = p.odm_fingerprint {
        set.insert("ro.odm.build.fingerprint".into(), v.clone());
    }
    if let Some(ref v) = p.vendor_dlkm_fingerprint {
        set.insert("ro.vendor_dlkm.build.fingerprint".into(), v.clone());
    }
    if let Some(ref v) = p.odm_dlkm_fingerprint {
        set.insert("ro.odm_dlkm.build.fingerprint".into(), v.clone());
    }
    if let Some(ref v) = p.system_dlkm_fingerprint {
        set.insert("ro.system_dlkm.build.fingerprint".into(), v.clone());
    }

    // Partition build IDs & releases (build_coherence v2)
    set.insert(
        "ro.system.build.id".into(),
        p.system_build_id.clone().unwrap_or_else(|| b.id.clone()),
    );
    set.insert(
        "ro.system_ext.build.id".into(),
        p.system_ext_build_id.clone().unwrap_or_else(|| b.id.clone()),
    );
    set.insert(
        "ro.product.build.id".into(),
        p.product_build_id.clone().unwrap_or_else(|| b.id.clone()),
    );
    if let Some(ref v) = p.vendor_build_id {
        set.insert("ro.vendor.build.id".into(), v.clone());
    }
    if let Some(ref v) = p.vendor_release {
        set.insert("ro.vendor.build.version.release".into(), v.clone());
    }
    set.insert("ro.system.build.version.release".into(), b.release.clone());
    set.insert("ro.system.build.version.incremental".into(), b.incremental.clone());
    set.insert("ro.system.build.type".into(), b.build_type.clone());
    set.insert("ro.system.build.tags".into(), b.tags.clone());

    // API levels
    set.insert(
        "ro.product.first_api_level".into(),
        profile.api_levels.first_api_level.to_string(),
    );
    set.insert(
        "ro.vendor.api_level".into(),
        profile.api_levels.vendor_api_level.to_string(),
    );
    if let Some(v) = profile.api_levels.board_api_level {
        set.insert("ro.board.api_level".into(), v.to_string());
    }
    if let Some(v) = profile.api_levels.board_first_api_level {
        set.insert("ro.board.first_api_level".into(), v.to_string());
    }

    // SoC metadata
    if let Some(ref soc) = profile.soc {
        set.insert("ro.soc.manufacturer".into(), soc.manufacturer.clone());
        set.insert("ro.soc.model".into(), soc.model.clone());
    }

    // Boot state (inspired by sensitive-props)
    if let Some(ref bs) = profile.boot_state {
        if let Some(ref v) = bs.verifiedbootstate {
            set.insert("ro.boot.verifiedbootstate".into(), v.clone());
        }
        if let Some(ref v) = bs.vbmeta_device_state {
            set.insert("ro.boot.vbmeta.device_state".into(), v.clone());
        }
        if let Some(ref v) = bs.flash_locked {
            set.insert("ro.boot.flash.locked".into(), v.clone());
        }
        if let Some(ref v) = bs.debuggable {
            set.insert("ro.debuggable".into(), v.clone());
        }
        if let Some(ref v) = bs.secure {
            set.insert("ro.secure".into(), v.clone());
        }
    }

    // Custom extra overrides
    for (k, v) in &profile.extra_props {
        set.insert(k.clone(), v.clone());
    }

    if include_abi {
        let abi_mut = expand_late_abi_props(profile);
        m.set.extend(abi_mut.set);
        m.delete.extend(abi_mut.delete);
    }

    m
}

/// ABI and native-bridge property mutations (applied at `post-fs-data` on arm64 AVDs,
/// or at `service` in `hybrid` mode on x86_64 AVDs after zygote initializes `libndk_translation`).
pub fn expand_late_abi_props(profile: &Profile) -> PropMutations {
    let mut m = PropMutations::default();
    let abilist = profile.abi.abilist.join(",");
    let abilist64 = profile.abi.abilist64.join(",");
    let abilist32 = profile.abi.abilist32.join(",");

    for prefix in ["ro.product", "ro.system.product", "ro.vendor.product"] {
        m.set.insert(format!("{prefix}.cpu.abilist"), abilist.clone());
        m.set.insert(format!("{prefix}.cpu.abilist64"), abilist64.clone());
        m.set.insert(format!("{prefix}.cpu.abilist32"), abilist32.clone());
    }
    if let Some(primary) = profile.abi.abilist.first() {
        m.set.insert("ro.product.cpu.abi".into(), primary.clone());
    }

    // Match real Pixel 7 / Xiaomi 12 observations: native.bridge = "0", isa/exec absent
    m.set.insert("ro.dalvik.vm.native.bridge".into(), "0".into());
    m.delete.push("ro.dalvik.vm.isa.arm".into());
    m.delete.push("ro.dalvik.vm.isa.arm64".into());
    m.delete.push("ro.enable.native.bridge.exec".into());

    m
}

/// Emulator-specific QEMU properties cleaned in `service` (after `sys.boot_completed=1`)
/// so early-boot HALs and host-GPU transport properties (`ro.boot.qemu.gltransport*`,
/// `ro.kernel.qemu.gles`) remain intact while apps never observe direct QEMU guest tokens.
pub fn expand_late_emu_cleanup_props(profile: &Profile) -> PropMutations {
    let mut m = PropMutations::default();
    m.set
        .insert("ro.boot.hardware".into(), profile.build.hardware.clone());
    m.delete.push("ro.boot.qemu".into());
    m.delete.push("ro.boot.qemu.avd_name".into());
    m.delete.push("ro.kernel.qemu".into());
    m
}

/// Key-value pairs that `/system/build.prop` must match so `system_buildprop_vs_runtime` stays silent.
pub fn expand_system_build_prop_overrides(profile: &Profile) -> BTreeMap<String, String> {
    let b = &profile.build;
    let p = &profile.partitions;
    let mut out = BTreeMap::new();
    out.insert("ro.system.build.fingerprint".into(), p.system_fingerprint.clone());
    out.insert(
        "ro.system.build.id".into(),
        p.system_build_id.clone().unwrap_or_else(|| b.id.clone()),
    );
    out.insert("ro.system.build.version.release".into(), b.release.clone());
    out.insert(
        "ro.system.build.version.release_or_codename".into(),
        b.release_or_codename
            .clone()
            .unwrap_or_else(|| b.release.clone()),
    );
    out.insert("ro.system.build.version.incremental".into(), b.incremental.clone());
    out.insert("ro.system.build.type".into(), b.build_type.clone());
    out.insert("ro.system.build.tags".into(), b.tags.clone());
    out.insert("ro.product.system.brand".into(), b.brand.clone());
    out.insert("ro.product.system.manufacturer".into(), b.manufacturer.clone());
    out.insert("ro.product.system.model".into(), b.model.clone());
    out.insert("ro.product.system.device".into(), b.device.clone());
    out.insert("ro.product.system.name".into(), b.product.clone());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn repo_profile(name: &str) -> Profile {
        let mut p = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        p.pop();
        p.pop();
        p.push("profiles");
        p.push(name);
        Profile::from_file(&p).expect("profile should load")
    }

    #[test]
    fn shipped_profiles_pass_all_coherence_checks() {
        for (file, sdk) in [
            ("pixel7-api36.toml", 36),
            ("pixel7-api37.toml", 37),
            ("xiaomi12-api35.toml", 35),
        ] {
            let prof = repo_profile(file);
            let rep = validate_profile(&prof, Some(sdk));
            assert!(
                rep.ok,
                "profile {file} failed validation: {:?}",
                rep.issues
            );
        }
    }

    #[test]
    fn detects_live_sdk_and_release_mismatch() {
        let prof = repo_profile("xiaomi12-api35.toml");
        let rep = validate_profile(&prof, Some(36));
        assert!(!rep.ok);
        let codes: Vec<&str> = rep.issues.iter().map(|i| i.code.as_str()).collect();
        assert!(codes.contains(&"live_sdk_mismatch"));
        assert!(codes.contains(&"release_sdk_mismatch"));
    }

    #[test]
    fn detects_vendor_newer_than_system_and_vendor_api_after_first() {
        let mut prof = repo_profile("xiaomi12-api35.toml");
        prof.partitions.vendor_fingerprint =
            "Xiaomi/cupid_global/cupid:17/CP3A.261005.002.A1/16269273:user/release-keys".into();
        prof.api_levels.vendor_api_level = 33;
        prof.api_levels.first_api_level = 32;
        let rep = validate_profile(&prof, Some(35));
        let codes: Vec<&str> = rep.issues.iter().map(|i| i.code.as_str()).collect();
        assert!(codes.contains(&"vendor_build_newer_than_system"));
        assert!(codes.contains(&"vendor_api_after_first_api"));
    }

    #[test]
    fn detects_partition_identity_and_build_mismatch() {
        let mut prof = repo_profile("pixel7-api36.toml");
        prof.partitions.vendor_fingerprint =
            "google/emu64xa/emu64xa:16/BP2A.250605.031.A2/13578606:user/release-keys".into();
        prof.partitions.vendor_device = Some("emu64xa".into());
        prof.partitions.odm_fingerprint = None;
        prof.partitions.vendor_dlkm_fingerprint = None;
        prof.partitions.odm_device = None;
        prof.partitions.system_build_id = Some("BE2A.250530.026.D1".into());
        let rep = validate_profile(&prof, Some(36));
        let codes: Vec<&str> = rep.issues.iter().map(|i| i.code.as_str()).collect();
        assert!(codes.contains(&"partition_identity_mismatch"));
        assert!(codes.contains(&"partition_props_incoherent"));
    }

    #[test]
    fn expands_expected_boot_and_abi_props() {
        let prof = repo_profile("pixel7-api36.toml");
        let m = expand_boot_props(&prof, true);
        assert_eq!(
            m.set.get("ro.build.fingerprint").map(String::as_str),
            Some("google/panther/panther:16/BP2A.250605.031.A2/13578606:user/release-keys")
        );
        assert_eq!(
            m.set.get("ro.system.build.fingerprint").map(String::as_str),
            Some("google/generic_system_google/generic:16/BP2A.250605.031.A2/13578606:user/release-keys")
        );
        assert_eq!(m.set.get("ro.boot.hardware").map(String::as_str), Some("panther"));
        assert_eq!(m.set.get("ro.dalvik.vm.native.bridge").map(String::as_str), Some("0"));
        assert!(m.delete.contains(&"ro.dalvik.vm.isa.arm64".to_string()));

        let emu = expand_late_emu_cleanup_props(&prof);
        assert_eq!(emu.set.get("ro.boot.hardware").map(String::as_str), Some("panther"));
        assert!(emu.delete.contains(&"ro.boot.qemu".to_string()));
        assert!(emu.delete.contains(&"ro.boot.qemu.avd_name".to_string()));
        assert!(emu.delete.contains(&"ro.kernel.qemu".to_string()));
    }
}
