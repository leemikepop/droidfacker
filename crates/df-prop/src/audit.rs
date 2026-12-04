use crate::area::PropAreaView;
use crate::format::{
    align_up_4, cmp_prop_name, read_u32_le, DIRTY_BACKUP_OFFSET, FIRST_OBJ_OFFSET, K_LONG_FLAG,
    K_LONG_LEGACY_ERROR_BUF_SIZE, K_LONG_OFFSET_FIELD_POS, PROP_BT_HEADER_SIZE,
    PROP_INFO_HEADER_SIZE, PROP_VALUE_MAX,
};
use crate::property_info::PropertyInfoDb;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditFinding {
    pub code: String,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AreaAuditReport {
    pub area_name: String,
    pub ok: bool,
    pub entry_count: usize,
    pub bytes_used: usize,
    pub findings: Vec<AuditFinding>,
}

/// Runs the exact forensic `prop_area` checks described in `droidtells` `spoof_traces`
/// (#3 `ro_pristine_serial` / `ro_pristine_padding`, #4 `prop_area_layout`, #5 `prop_routing_consistency`).
pub fn audit_area(
    area_name: &str,
    buf: &[u8],
    prop_info_db: Option<&PropertyInfoDb>,
) -> AreaAuditReport {
    let mut findings = Vec::new();
    let view = match PropAreaView::parse(buf) {
        Ok(v) => v,
        Err(e) => {
            return AreaAuditReport {
                area_name: area_name.to_string(),
                ok: false,
                entry_count: 0,
                bytes_used: 0,
                findings: vec![AuditFinding {
                    code: "header_invalid".into(),
                    detail: e.to_string(),
                }],
            };
        }
    };

    if view.serial != 0 {
        findings.push(AuditFinding {
            code: "header_serial_nonzero".into(),
            detail: format!("per-context area header serial is {}", view.serial),
        });
    }

    let data = view.data();
    // Trailing garbage after bytes_used
    if data[view.bytes_used..].iter().any(|&b| b != 0) {
        findings.push(AuditFinding {
            code: "trailing_bytes_nonzero".into(),
            detail: format!(
                "non-zero bytes found after bytes_used ({})",
                view.bytes_used
            ),
        });
    }

    // Track reachable byte coverage in data[FIRST_OBJ_OFFSET..bytes_used]
    let mut covered = vec![false; view.bytes_used];
    for b in covered.iter_mut().take(FIRST_OBJ_OFFSET) {
        *b = true;
    }

    let mut entry_count = 0usize;
    let mut all_ro = true;

    struct WalkCtx<'a> {
        area_name: &'a str,
        view: &'a PropAreaView<'a>,
        prop_info_db: Option<&'a PropertyInfoDb>,
        covered: &'a mut [bool],
        findings: &'a mut Vec<AuditFinding>,
        entry_count: &'a mut usize,
        all_ro: &'a mut bool,
    }

    fn mark_range(covered: &mut [bool], start: usize, len: usize, findings: &mut Vec<AuditFinding>, what: &str) {
        let aligned = align_up_4(len);
        let end = start.saturating_add(aligned).min(covered.len());
        for (i, slot) in covered[start..end].iter_mut().enumerate() {
            if *slot {
                findings.push(AuditFinding {
                    code: "overlapping_allocation".into(),
                    detail: format!("{what} overlaps existing object at data offset {}", start + i),
                });
                break;
            }
            *slot = true;
        }
    }

    fn walk_bst(
        ctx: &mut WalkCtx<'_>,
        off: usize,
        min_bound: Option<&[u8]>,
        max_bound: Option<&[u8]>,
        depth: usize,
    ) {
        if off == 0 {
            return;
        }
        if depth > 512 || off + PROP_BT_HEADER_SIZE > ctx.view.bytes_used {
            ctx.findings.push(AuditFinding {
                code: "corrupt_trie_offset".into(),
                detail: format!("trie node at {off} out of bounds or cyclic"),
            });
            return;
        }
        let data = ctx.view.data();
        let Ok(namelen) = read_u32_le(data, off).map(|v| v as usize) else {
            return;
        };
        let name_start = off + PROP_BT_HEADER_SIZE;
        let name_end = name_start + namelen;
        if name_end >= ctx.view.bytes_used {
            ctx.findings.push(AuditFinding {
                code: "corrupt_trie_name".into(),
                detail: format!("trie node name at {off} exceeds bytes_used"),
            });
            return;
        }
        let seg = &data[name_start..name_end];
        mark_range(
            ctx.covered,
            off,
            PROP_BT_HEADER_SIZE + namelen + 1,
            ctx.findings,
            "prop_bt",
        );

        // Verify BST ordering against ancestor bounds
        if let Some(lo) = min_bound {
            if cmp_prop_name(seg, lo) != std::cmp::Ordering::Greater {
                ctx.findings.push(AuditFinding {
                    code: "bst_order_violation".into(),
                    detail: format!(
                        "segment '{}' is not > lower bound '{}'",
                        String::from_utf8_lossy(seg),
                        String::from_utf8_lossy(lo)
                    ),
                });
            }
        }
        if let Some(hi) = max_bound {
            if cmp_prop_name(seg, hi) != std::cmp::Ordering::Less {
                ctx.findings.push(AuditFinding {
                    code: "bst_order_violation".into(),
                    detail: format!(
                        "segment '{}' is not < upper bound '{}'",
                        String::from_utf8_lossy(seg),
                        String::from_utf8_lossy(hi)
                    ),
                });
            }
        }

        let prop_off = read_u32_le(data, off + 4).unwrap_or(0) as usize;
        let left = read_u32_le(data, off + 8).unwrap_or(0) as usize;
        let right = read_u32_le(data, off + 12).unwrap_or(0) as usize;
        let children = read_u32_le(data, off + 16).unwrap_or(0) as usize;

        if prop_off == 0 && children == 0 {
            ctx.findings.push(AuditFinding {
                code: "empty_trie_leaf".into(),
                detail: format!(
                    "trie leaf '{}' at {off} has neither prop nor children",
                    String::from_utf8_lossy(seg)
                ),
            });
        }

        if prop_off != 0 {
            inspect_prop_info(ctx, prop_off);
        }

        if children != 0 {
            walk_bst(ctx, children, None, None, depth + 1);
        }
        if left != 0 {
            walk_bst(ctx, left, min_bound, Some(seg), depth + 1);
        }
        if right != 0 {
            walk_bst(ctx, right, Some(seg), max_bound, depth + 1);
        }
    }

    fn inspect_prop_info(ctx: &mut WalkCtx<'_>, off: usize) {
        let data = ctx.view.data();
        let entry = match ctx.view.decode_prop_info(off) {
            Ok(e) => e,
            Err(e) => {
                ctx.findings.push(AuditFinding {
                    code: "corrupt_prop_info".into(),
                    detail: format!("prop_info at {off}: {e}"),
                });
                return;
            }
        };
        *ctx.entry_count += 1;
        let is_ro = entry.name.starts_with("ro.");
        if !is_ro {
            *ctx.all_ro = false;
        }

        mark_range(
            ctx.covered,
            off,
            PROP_INFO_HEADER_SIZE + entry.name.len() + 1,
            ctx.findings,
            &format!("prop_info({})", entry.name),
        );

        let serial = entry.serial;
        let is_long = (serial & K_LONG_FLAG) != 0;
        let counter = serial & 0x00fe_ffff;

        if is_ro && counter != 0 {
            ctx.findings.push(AuditFinding {
                code: "ro_nonzero_counter".into(),
                detail: format!(
                    "{} has serial 0x{serial:08x} (counter {counter} != 0)",
                    entry.name
                ),
            });
        }

        if is_long {
            // Check error_message tail and padding after long_property.offset
            let err_slice = &data[off + 4..off + 4 + K_LONG_LEGACY_ERROR_BUF_SIZE];
            let err_nul = err_slice.iter().position(|&b| b == 0).unwrap_or(K_LONG_LEGACY_ERROR_BUF_SIZE);
            if is_ro && err_slice[err_nul..].iter().any(|&b| b != 0) {
                ctx.findings.push(AuditFinding {
                    code: "ro_nonzero_tail".into(),
                    detail: format!("{} has non-zero padding in long error_message", entry.name),
                });
            }
            if is_ro && data[off + K_LONG_OFFSET_FIELD_POS + 4..off + PROP_INFO_HEADER_SIZE].iter().any(|&b| b != 0) {
                ctx.findings.push(AuditFinding {
                    code: "ro_nonzero_tail".into(),
                    detail: format!("{} has non-zero padding after long_property.offset", entry.name),
                });
            }
            if let Ok(rel_off) = read_u32_le(data, off + K_LONG_OFFSET_FIELD_POS) {
                let val_off = off + rel_off as usize;
                mark_range(
                    ctx.covered,
                    val_off,
                    entry.value.len() + 1,
                    ctx.findings,
                    &format!("long_value({})", entry.name),
                );
            }
        } else {
            // Short property: verify value[len..92] is zero for ro.*
            let val_slice = &data[off + 4..off + 4 + PROP_VALUE_MAX];
            let declared_len = ((serial >> 24) as usize).min(PROP_VALUE_MAX);
            if is_ro && val_slice[declared_len..].iter().any(|&b| b != 0) {
                ctx.findings.push(AuditFinding {
                    code: "ro_nonzero_tail".into(),
                    detail: format!(
                        "{} has non-zero tail bytes after length {declared_len}",
                        entry.name
                    ),
                });
            }
        }

        // Verify property_info routing consistency when db is supplied
        if let Some(db) = ctx.prop_info_db {
            match db.lookup_context(&entry.name) {
                Some(expected) if expected == ctx.area_name => {}
                Some(expected) => ctx.findings.push(AuditFinding {
                    code: "routing_mismatch".into(),
                    detail: format!(
                        "{} resides in '{}' but property_info routes it to '{expected}'",
                        entry.name, ctx.area_name
                    ),
                }),
                None => ctx.findings.push(AuditFinding {
                    code: "routing_unmapped".into(),
                    detail: format!("{} has no context route in property_info", entry.name),
                }),
            }
        }
    }

    let root_children = read_u32_le(data, 16).unwrap_or(0) as usize;
    if root_children != 0 {
        let mut ctx = WalkCtx {
            area_name,
            view: &view,
            prop_info_db,
            covered: &mut covered,
            findings: &mut findings,
            entry_count: &mut entry_count,
            all_ro: &mut all_ro,
        };
        walk_bst(&mut ctx, root_children, None, None, 0);
    }

    // Dirty backup area should be empty in ro.*-only areas
    if entry_count > 0
        && all_ro
        && data[DIRTY_BACKUP_OFFSET..FIRST_OBJ_OFFSET]
            .iter()
            .any(|&b| b != 0)
    {
        findings.push(AuditFinding {
            code: "dirty_backup_nonempty".into(),
            detail: "dirty_backup_area is non-empty in an ro.*-only context area".into(),
        });
    }

    // Check for unreachable holes below bytes_used
    let uncovered = covered[FIRST_OBJ_OFFSET..view.bytes_used]
        .iter()
        .filter(|&&c| !c)
        .count();
    if uncovered > 0 {
        findings.push(AuditFinding {
            code: "arena_hole_detected".into(),
            detail: format!(
                "{uncovered} unreachable bytes below bytes_used ({})",
                view.bytes_used
            ),
        });
    }

    AreaAuditReport {
        area_name: area_name.to_string(),
        ok: findings.is_empty(),
        entry_count,
        bytes_used: view.bytes_used,
        findings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::area::PropAreaBuilder;
    use crate::format::{write_u32_le, DEFAULT_PROP_AREA_SIZE, PROP_AREA_HEADER_SIZE};

    #[test]
    fn pristine_rebuilt_area_passes_all_forensic_checks() {
        let db = PropertyInfoDb::parse(PropertyInfoDb::build_test_blob(
            "u:object_r:build_prop:s0",
            &[("ro.build.", false, "u:object_r:build_prop:s0")],
        ))
        .unwrap();

        let mut b = PropAreaBuilder::new(DEFAULT_PROP_AREA_SIZE);
        b.set("ro.build.fingerprint", "google/panther/panther:16/BP2A.250605.031.A2/13578606:user/release-keys").unwrap();
        b.set("ro.build.id", "BP2A.250605.031.A2").unwrap();
        b.set("ro.build.version.release", "16").unwrap();
        b.set("ro.build.very_long_property_test", "x".repeat(120)).unwrap();

        let buf = b.build().unwrap();
        let report = audit_area("u:object_r:build_prop:s0", &buf, Some(&db));
        assert!(report.ok, "expected pristine audit, got {:?}", report.findings);
        assert_eq!(report.entry_count, 4);
    }

    #[test]
    fn auditor_catches_nonzero_counter_tail_dirty_backup_and_holes() {
        let mut b = PropAreaBuilder::new(DEFAULT_PROP_AREA_SIZE);
        b.set("ro.build.id", "BP2A.250605.031.A2").unwrap();
        let mut buf = b.build().unwrap();

        // Corrupt 1: bump header serial
        write_u32_le(&mut buf, 4, 2);
        // Corrupt 2: dirty backup byte
        buf[PROP_AREA_HEADER_SIZE + DIRTY_BACKUP_OFFSET] = b'X';
        // Corrupt 3: extend bytes_used to create an unreachable hole
        let old_used = u32::from_le_bytes(buf[0..4].try_into().unwrap());
        write_u32_le(&mut buf, 0, old_used + 32);

        let report = audit_area("u:object_r:build_prop:s0", &buf, None);
        assert!(!report.ok);
        let codes: Vec<&str> = report.findings.iter().map(|f| f.code.as_str()).collect();
        assert!(codes.contains(&"header_serial_nonzero"));
        assert!(codes.contains(&"dirty_backup_nonempty"));
        assert!(codes.contains(&"arena_hole_detected"));
    }

    #[test]
    fn auditor_catches_ro_counter_and_tail_leak_like_naive_resetprop() {
        let mut b = PropAreaBuilder::new(DEFAULT_PROP_AREA_SIZE);
        b.set("ro.build.model", "Pixel 7").unwrap();
        let mut buf = b.build().unwrap();

        // Locate prop_info for ro.build.model via trie
        let view = PropAreaView::parse(&buf).unwrap();
        let data = view.data();
        let root_c = u32::from_le_bytes(data[16..20].try_into().unwrap()) as usize;
        let c1 = u32::from_le_bytes(data[root_c + 16..root_c + 20].try_into().unwrap()) as usize;
        let c2 = u32::from_le_bytes(data[c1 + 16..c1 + 20].try_into().unwrap()) as usize;
        let pi_off = u32::from_le_bytes(data[c2 + 4..c2 + 8].try_into().unwrap()) as usize;

        // Simulate counter=2 and leftover tail byte from an older longer value
        let abs = PROP_AREA_HEADER_SIZE + pi_off;
        let cur_serial = u32::from_le_bytes(buf[abs..abs + 4].try_into().unwrap());
        write_u32_le(&mut buf, abs, cur_serial | 2);
        buf[abs + 4 + 20] = b'Z';

        let report = audit_area("u:object_r:build_prop:s0", &buf, None);
        let codes: Vec<&str> = report.findings.iter().map(|f| f.code.as_str()).collect();
        assert!(codes.contains(&"ro_nonzero_counter"));
        assert!(codes.contains(&"ro_nonzero_tail"));
    }
}
