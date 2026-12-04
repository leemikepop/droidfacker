use crate::area::{PropAreaBuilder, PropAreaView, PropEntry};
use crate::audit::{audit_area, AreaAuditReport};
use crate::format::{PropError, DEFAULT_PROP_AREA_SIZE};
use crate::property_info::PropertyInfoDb;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

pub const DEFAULT_PROPS_DIR: &str = "/dev/__properties__";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ApplySummary {
    pub areas_modified: Vec<String>,
    pub appcompat_areas_modified: Vec<String>,
    pub properties_set: usize,
    pub properties_deleted: usize,
    pub skipped_unmapped: Vec<String>,
}

/// High-level store operating on `/dev/__properties__` (or a mock directory in tests).
pub struct PropStore {
    root: PathBuf,
    info_db: Option<PropertyInfoDb>,
}

impl PropStore {
    pub fn open(root: impl Into<PathBuf>) -> Result<Self, PropError> {
        let root = root.into();
        let info_path = root.join("property_info");
        let info_db = if info_path.is_file() {
            let bytes = fs::read(&info_path).map_err(|source| PropError::Io {
                path: info_path.display().to_string(),
                source,
            })?;
            Some(PropertyInfoDb::parse(bytes)?)
        } else {
            None
        };
        Ok(Self { root, info_db })
    }

    pub fn open_system() -> Result<Self, PropError> {
        Self::open(DEFAULT_PROPS_DIR)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn info_db(&self) -> Option<&PropertyInfoDb> {
        self.info_db.as_ref()
    }

    /// Reads a single property value by routing through `property_info` (with directory fallback).
    pub fn get(&self, name: &str) -> Result<Option<PropEntry>, PropError> {
        if let Some(ctx) = self.resolve_context(name) {
            let path = self.root.join(&ctx);
            if path.is_file() {
                let bytes = fs::read(&path).map_err(|source| PropError::Io {
                    path: path.display().to_string(),
                    source,
                })?;
                if let Ok(view) = PropAreaView::parse(&bytes) {
                    if let Some(entry) = view.get(name)? {
                        return Ok(Some(entry));
                    }
                }
            }
        }
        // Fallback scan if property_info didn't exist
        for (ctx_name, path) in self.list_area_files(&self.root)? {
            let _ = ctx_name;
            let Ok(bytes) = fs::read(&path) else { continue };
            let Ok(view) = PropAreaView::parse(&bytes) else { continue };
            if let Ok(Some(entry)) = view.get(name) {
                return Ok(Some(entry));
            }
        }
        Ok(None)
    }

    /// Batched pristine apply: groups all `set` and `delete` mutations by authoritative SELinux
    /// context area, rebuilds each affected context area cleanly in-place (preserving inode), and
    /// mirrors identical mutations into `appcompat_override/<context>` when present.
    pub fn apply_batch(
        &self,
        sets: &BTreeMap<String, String>,
        deletes: &[String],
    ) -> Result<ApplySummary, PropError> {
        let mut per_area_sets: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
        let mut per_area_dels: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut summary = ApplySummary::default();

        for (k, v) in sets {
            match self.resolve_context(k) {
                Some(ctx) => {
                    per_area_sets
                        .entry(ctx)
                        .or_default()
                        .insert(k.clone(), v.clone());
                }
                None => summary.skipped_unmapped.push(k.clone()),
            }
        }
        for k in deletes {
            if let Some(ctx) = self.resolve_context(k) {
                per_area_dels.entry(ctx).or_default().push(k.clone());
            } else {
                summary.skipped_unmapped.push(k.clone());
            }
        }

        let mut all_areas: Vec<String> = per_area_sets
            .keys()
            .chain(per_area_dels.keys())
            .cloned()
            .collect();
        all_areas.sort();
        all_areas.dedup();

        let appcompat_dir = self.root.join("appcompat_override");

        for area_name in all_areas {
            let area_sets = per_area_sets.get(&area_name);
            let area_dels = per_area_dels.get(&area_name);
            let main_path = self.root.join(&area_name);

            if main_path.is_file() {
                let (n_set, n_del) = self.rebuild_file_in_place(&main_path, area_sets, area_dels)?;
                summary.areas_modified.push(area_name.clone());
                summary.properties_set += n_set;
                summary.properties_deleted += n_del;
            } else if area_sets.is_some_and(|s| !s.is_empty()) {
                // Create context file if it hasn't been materialized yet
                let mut builder = PropAreaBuilder::new(DEFAULT_PROP_AREA_SIZE);
                let mut n_set = 0usize;
                if let Some(s) = area_sets {
                    for (k, v) in s {
                        builder.set(k, v)?;
                        n_set += 1;
                    }
                }
                let buf = builder.build()?;
                fs::write(&main_path, &buf).map_err(|source| PropError::Io {
                    path: main_path.display().to_string(),
                    source,
                })?;
                summary.areas_modified.push(area_name.clone());
                summary.properties_set += n_set;
            }

            // Android 14+ appcompat_override mirror dual-write
            let compat_path = appcompat_dir.join(&area_name);
            if compat_path.is_file() {
                self.rebuild_file_in_place(&compat_path, area_sets, area_dels)?;
                summary.appcompat_areas_modified.push(area_name);
            }
        }

        Ok(summary)
    }

    /// Rebuilds an existing area file strictly in-place (preserving inode and active mmaps).
    fn rebuild_file_in_place(
        &self,
        path: &Path,
        sets: Option<&BTreeMap<String, String>>,
        deletes: Option<&Vec<String>>,
    ) -> Result<(usize, usize), PropError> {
        let existing = fs::read(path).map_err(|source| PropError::Io {
            path: path.display().to_string(),
            source,
        })?;
        let mut builder = PropAreaBuilder::from_existing(&existing)?;

        let mut n_set = 0usize;
        let mut n_del = 0usize;
        if let Some(dels) = deletes {
            for k in dels {
                if builder.delete(k) {
                    n_del += 1;
                }
            }
        }
        if let Some(s) = sets {
            for (k, v) in s {
                builder.set(k, v)?;
                n_set += 1;
            }
        }

        let rebuilt = builder.build()?;
        let mut file = OpenOptions::new()
            .write(true)
            .open(path)
            .map_err(|source| PropError::Io {
                path: path.display().to_string(),
                source,
            })?;
        file.seek(SeekFrom::Start(0)).map_err(|source| PropError::Io {
            path: path.display().to_string(),
            source,
        })?;
        file.write_all(&rebuilt).map_err(|source| PropError::Io {
            path: path.display().to_string(),
            source,
        })?;
        file.sync_data().map_err(|source| PropError::Io {
            path: path.display().to_string(),
            source,
        })?;
        Ok((n_set, n_del))
    }

    /// Runs forensic self-audit across every context area file in `self.root`.
    pub fn audit_all(&self) -> Result<Vec<AreaAuditReport>, PropError> {
        let mut reports = Vec::new();
        for (area_name, path) in self.list_area_files(&self.root)? {
            let bytes = fs::read(&path).map_err(|source| PropError::Io {
                path: path.display().to_string(),
                source,
            })?;
            reports.push(audit_area(&area_name, &bytes, self.info_db.as_ref()));
        }
        Ok(reports)
    }

    fn resolve_context(&self, name: &str) -> Option<String> {
        if let Some(ref db) = self.info_db {
            if let Some(ctx) = db.lookup_context(name) {
                return Some(ctx.to_string());
            }
        }
        // Fallback: find which existing file already contains this key
        if let Ok(files) = self.list_area_files(&self.root) {
            for (area_name, path) in files {
                let Ok(bytes) = fs::read(&path) else { continue };
                let Ok(view) = PropAreaView::parse(&bytes) else { continue };
                if matches!(view.get(name), Ok(Some(_))) {
                    return Some(area_name);
                }
            }
        }
        None
    }

    fn list_area_files(&self, dir: &Path) -> Result<Vec<(String, PathBuf)>, PropError> {
        let mut out = Vec::new();
        let rd = fs::read_dir(dir).map_err(|source| PropError::Io {
            path: dir.display().to_string(),
            source,
        })?;
        for entry in rd.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Some(fname) = path.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            if fname == "property_info" || fname == "properties_serial" {
                continue;
            }
            out.push((fname.to_string(), path));
        }
        out.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn make_temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("df_prop_test_{tag}_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn store_apply_batch_dual_writes_appcompat_and_audits_clean() {
        let root = make_temp_dir("batch");
        let compat = root.join("appcompat_override");
        fs::create_dir_all(&compat).unwrap();

        let blob = PropertyInfoDb::build_test_blob(
            "default_prop",
            &[
                ("ro.build.", false, "build_prop"),
                ("ro.dalvik.vm.", false, "dalvik_config_prop"),
            ],
        );
        fs::write(root.join("property_info"), blob).unwrap();

        // Seed existing build_prop + appcompat mirror + dalvik_config_prop
        let mut b_build = PropAreaBuilder::new(DEFAULT_PROP_AREA_SIZE);
        b_build.set("ro.build.model", "sdk_gphone64_x86_64").unwrap();
        b_build.set("ro.build.id", "BE2A.250530.026.D1").unwrap();
        let build_bytes = b_build.build().unwrap();
        fs::write(root.join("build_prop"), &build_bytes).unwrap();
        fs::write(compat.join("build_prop"), &build_bytes).unwrap();

        let mut b_dalvik = PropAreaBuilder::new(DEFAULT_PROP_AREA_SIZE);
        b_dalvik.set("ro.dalvik.vm.isa.arm64", "x86_64").unwrap();
        b_dalvik.set("ro.dalvik.vm.native.bridge", "libndk_translation.so").unwrap();
        fs::write(root.join("dalvik_config_prop"), b_dalvik.build().unwrap()).unwrap();

        let store = PropStore::open(&root).unwrap();
        let mut sets = BTreeMap::new();
        sets.insert("ro.build.model".into(), "Pixel 7".into());
        sets.insert("ro.build.id".into(), "BP2A.250605.031.A2".into());
        sets.insert("ro.dalvik.vm.native.bridge".into(), "0".into());
        let dels = vec!["ro.dalvik.vm.isa.arm64".into()];

        let summary = store.apply_batch(&sets, &dels).unwrap();
        assert_eq!(summary.properties_set, 3);
        assert_eq!(summary.properties_deleted, 1);
        assert_eq!(summary.appcompat_areas_modified, vec!["build_prop"]);

        // Verify values
        assert_eq!(store.get("ro.build.model").unwrap().unwrap().value, "Pixel 7");
        assert!(store.get("ro.dalvik.vm.isa.arm64").unwrap().is_none());

        // Verify appcompat_override also updated
        let compat_bytes = fs::read(compat.join("build_prop")).unwrap();
        let compat_view = PropAreaView::parse(&compat_bytes).unwrap();
        assert_eq!(compat_view.get("ro.build.model").unwrap().unwrap().value, "Pixel 7");

        // Forensic self-audit must report 100% clean
        let audits = store.audit_all().unwrap();
        assert_eq!(audits.len(), 2);
        for a in &audits {
            assert!(a.ok, "area {} failed audit: {:?}", a.area_name, a.findings);
        }

        let _ = fs::remove_dir_all(&root);
    }
}
