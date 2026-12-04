use crate::format::{
    align_up_4, clean_rw_serial, cmp_prop_name, pristine_ro_serial, read_u32_le, write_u32_le,
    PropError, DEFAULT_PROP_AREA_SIZE, FIRST_OBJ_OFFSET, K_LONG_FLAG, K_LONG_LEGACY_ERROR,
    K_LONG_OFFSET_FIELD_POS, PROP_AREA_HEADER_SIZE, PROP_AREA_MAGIC, PROP_AREA_VERSION,
    PROP_BT_HEADER_SIZE, PROP_INFO_HEADER_SIZE, PROP_VALUE_MAX,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A single decoded property record from a Bionic `prop_area`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PropEntry {
    pub name: String,
    pub value: String,
    pub serial: u32,
    pub is_long: bool,
}

/// Read-only parsed view of a Bionic `prop_area` buffer.
pub struct PropAreaView<'a> {
    buf: &'a [u8],
    pub bytes_used: usize,
    pub serial: u32,
}

impl<'a> PropAreaView<'a> {
    pub fn parse(buf: &'a [u8]) -> Result<Self, PropError> {
        if buf.len() < PROP_AREA_HEADER_SIZE + FIRST_OBJ_OFFSET {
            return Err(PropError::InvalidAreaHeader(format!(
                "buffer too small ({} bytes)",
                buf.len()
            )));
        }
        let bytes_used = read_u32_le(buf, 0)? as usize;
        let serial = read_u32_le(buf, 4)?;
        let magic = read_u32_le(buf, 8)?;
        let version = read_u32_le(buf, 12)?;

        if magic != PROP_AREA_MAGIC {
            return Err(PropError::InvalidAreaHeader(format!(
                "bad magic 0x{magic:08x} (expected 0x{PROP_AREA_MAGIC:08x})"
            )));
        }
        if version != PROP_AREA_VERSION {
            return Err(PropError::InvalidAreaHeader(format!(
                "bad version 0x{version:08x} (expected 0x{PROP_AREA_VERSION:08x})"
            )));
        }
        let data_cap = buf.len() - PROP_AREA_HEADER_SIZE;
        if bytes_used < FIRST_OBJ_OFFSET || bytes_used > data_cap {
            return Err(PropError::InvalidAreaHeader(format!(
                "bytes_used {bytes_used} out of range [{FIRST_OBJ_OFFSET}, {data_cap}]"
            )));
        }
        Ok(Self {
            buf,
            bytes_used,
            serial,
        })
    }

    pub fn data(&self) -> &'a [u8] {
        &self.buf[PROP_AREA_HEADER_SIZE..]
    }

    pub fn capacity(&self) -> usize {
        self.buf.len()
    }

    /// Walks the entire trie and returns every live property entry.
    pub fn entries(&self) -> Result<Vec<PropEntry>, PropError> {
        let mut out = Vec::new();
        let data = self.data();
        let root_children = read_u32_le(data, 16)? as usize;
        if root_children != 0 {
            self.walk_node(root_children, &mut out, 0)?;
        }
        Ok(out)
    }

    /// Look up a single property by exact name following Bionic's BST trie traversal.
    pub fn get(&self, name: &str) -> Result<Option<PropEntry>, PropError> {
        let data = self.data();
        let mut current = 0usize; // root prop_bt
        for seg in name.split('.') {
            let child_off = read_u32_le(data, current + 16)? as usize;
            if child_off == 0 {
                return Ok(None);
            }
            match self.find_sibling(child_off, seg.as_bytes())? {
                Some(found) => current = found,
                None => return Ok(None),
            }
        }
        let prop_off = read_u32_le(data, current + 4)? as usize;
        if prop_off == 0 {
            return Ok(None);
        }
        Ok(Some(self.decode_prop_info(prop_off)?))
    }

    fn find_sibling(&self, mut off: usize, target: &[u8]) -> Result<Option<usize>, PropError> {
        let data = self.data();
        let mut steps = 0usize;
        while off != 0 {
            steps += 1;
            if steps > 4096 || off + PROP_BT_HEADER_SIZE > self.bytes_used {
                return Err(PropError::InvalidAreaData(format!(
                    "corrupt BST link at data offset {off}"
                )));
            }
            let namelen = read_u32_le(data, off)? as usize;
            let name_start = off + PROP_BT_HEADER_SIZE;
            let name_end = name_start + namelen;
            if name_end >= self.bytes_used {
                return Err(PropError::InvalidAreaData(format!(
                    "trie node name out of bounds at {off}"
                )));
            }
            let node_name = &data[name_start..name_end];
            match cmp_prop_name(target, node_name) {
                std::cmp::Ordering::Equal => return Ok(Some(off)),
                std::cmp::Ordering::Less => off = read_u32_le(data, off + 8)? as usize,
                std::cmp::Ordering::Greater => off = read_u32_le(data, off + 12)? as usize,
            }
        }
        Ok(None)
    }

    fn walk_node(
        &self,
        off: usize,
        out: &mut Vec<PropEntry>,
        depth: usize,
    ) -> Result<(), PropError> {
        if off == 0 {
            return Ok(());
        }
        if depth > 512 || off + PROP_BT_HEADER_SIZE > self.bytes_used {
            return Err(PropError::InvalidAreaData(format!(
                "trie node out of bounds or cycle at {off}"
            )));
        }
        let data = self.data();
        let prop_off = read_u32_le(data, off + 4)? as usize;
        let left = read_u32_le(data, off + 8)? as usize;
        let right = read_u32_le(data, off + 12)? as usize;
        let children = read_u32_le(data, off + 16)? as usize;

        if left != 0 {
            self.walk_node(left, out, depth + 1)?;
        }
        if prop_off != 0 {
            out.push(self.decode_prop_info(prop_off)?);
        }
        if children != 0 {
            self.walk_node(children, out, depth + 1)?;
        }
        if right != 0 {
            self.walk_node(right, out, depth + 1)?;
        }
        Ok(())
    }

    pub(crate) fn decode_prop_info(&self, off: usize) -> Result<PropEntry, PropError> {
        let data = self.data();
        if off + PROP_INFO_HEADER_SIZE >= self.bytes_used {
            return Err(PropError::InvalidAreaData(format!(
                "prop_info out of bounds at {off}"
            )));
        }
        let serial = read_u32_le(data, off)?;
        let is_long = (serial & K_LONG_FLAG) != 0;

        // Name is NUL-terminated starting at off + 96
        let name_tail = &data[off + PROP_INFO_HEADER_SIZE..self.bytes_used];
        let name_len = name_tail
            .iter()
            .position(|&b| b == 0)
            .ok_or_else(|| PropError::InvalidAreaData(format!("unterminated prop name at {off}")))?;
        let name = std::str::from_utf8(&name_tail[..name_len])
            .map_err(|_| PropError::InvalidAreaData(format!("non-UTF8 prop name at {off}")))?
            .to_string();

        let value = if is_long {
            let rel_off = read_u32_le(data, off + K_LONG_OFFSET_FIELD_POS)? as usize;
            let val_off = off.checked_add(rel_off).ok_or_else(|| {
                PropError::InvalidAreaData(format!("long prop offset overflow at {off}"))
            })?;
            if val_off >= self.bytes_used {
                return Err(PropError::InvalidAreaData(format!(
                    "long prop value offset {val_off} out of bounds"
                )));
            }
            let val_tail = &data[val_off..self.bytes_used];
            let val_len = val_tail.iter().position(|&b| b == 0).ok_or_else(|| {
                PropError::InvalidAreaData(format!("unterminated long value at {val_off}"))
            })?;
            String::from_utf8_lossy(&val_tail[..val_len]).into_owned()
        } else {
            let val_slice = &data[off + 4..off + 4 + PROP_VALUE_MAX];
            let val_len = val_slice
                .iter()
                .position(|&b| b == 0)
                .unwrap_or(PROP_VALUE_MAX);
            String::from_utf8_lossy(&val_slice[..val_len]).into_owned()
        };

        Ok(PropEntry {
            name,
            value,
            serial,
            is_long,
        })
    }
}

/// Pristine Bionic `prop_area` builder/compactor.
///
/// Reconstructs the entire binary arena from a clean map of live properties so that:
/// - `header.serial == 0`
/// - `dirty_backup_area` (`data[20..112]`) is all zero
/// - Every `ro.*` property has `counter == 0` and strictly zero-filled tail padding
/// - Every trie node is strictly BST-ordered (`cmp_prop_name`), with zero empty leaves
/// - Every byte in `data[112..bytes_used]` is reachable (zero holes)
/// - `data[bytes_used..]` is strictly zero
#[derive(Debug, Clone)]
pub struct PropAreaBuilder {
    capacity: usize,
    entries: BTreeMap<String, (String, Option<u32>)>,
}

impl PropAreaBuilder {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(PROP_AREA_HEADER_SIZE + FIRST_OBJ_OFFSET),
            entries: BTreeMap::new(),
        }
    }

    pub fn from_existing(buf: &[u8]) -> Result<Self, PropError> {
        let view = PropAreaView::parse(buf)?;
        let mut builder = Self::new(buf.len());
        for entry in view.entries()? {
            builder
                .entries
                .insert(entry.name, (entry.value, Some(entry.serial)));
        }
        Ok(builder)
    }

    pub fn set(&mut self, name: impl Into<String>, value: impl Into<String>) -> Result<(), PropError> {
        let name = name.into();
        let value = value.into();
        if name.is_empty()
            || name.starts_with('.')
            || name.ends_with('.')
            || name.contains("..")
            || name.as_bytes().contains(&0)
            || value.as_bytes().contains(&0)
        {
            return Err(PropError::InvalidProperty(format!(
                "invalid name/value for '{name}'"
            )));
        }
        let prev_serial = self.entries.get(&name).and_then(|(_, s)| *s);
        self.entries.insert(name, (value, prev_serial));
        Ok(())
    }

    pub fn delete(&mut self, name: &str) -> bool {
        self.entries.remove(name).is_some()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Builds a freshly compacted, forensically pristine `prop_area` buffer of `self.capacity` bytes.
    pub fn build(&self) -> Result<Vec<u8>, PropError> {
        let mut buf = vec![0u8; self.capacity];
        let data_cap = self.capacity - PROP_AREA_HEADER_SIZE;

        // Build an in-memory trie first so we can emit balanced BST levels with zero empty leaves.
        #[derive(Default)]
        struct MemNode {
            prop: Option<(String, String, Option<u32>)>,
            children: BTreeMap<Vec<u8>, MemNode>,
        }

        let mut root = MemNode::default();
        for (name, (val, prev_serial)) in &self.entries {
            let mut cur = &mut root;
            for seg in name.split('.') {
                cur = cur.children.entry(seg.as_bytes().to_vec()).or_default();
            }
            cur.prop = Some((name.clone(), val.clone(), *prev_serial));
        }

        struct Alloc<'a> {
            data: &'a mut [u8],
            used: usize,
            cap: usize,
        }
        impl<'a> Alloc<'a> {
            fn alloc(&mut self, raw_size: usize) -> Result<usize, PropError> {
                let sz = align_up_4(raw_size);
                if self.used + sz > self.cap {
                    return Err(PropError::AreaFull {
                        needed: PROP_AREA_HEADER_SIZE + self.used + sz,
                        capacity: PROP_AREA_HEADER_SIZE + self.cap,
                    });
                }
                let off = self.used;
                self.used += sz;
                Ok(off)
            }
        }

        fn emit_bst(
            alloc: &mut Alloc<'_>,
            items: &[(&[u8], &MemNode)],
        ) -> Result<u32, PropError> {
            if items.is_empty() {
                return Ok(0);
            }
            let mid = items.len() / 2;
            let (seg, node) = items[mid];

            // Allocate prop_bt for this segment
            let bt_off = alloc.alloc(PROP_BT_HEADER_SIZE + seg.len() + 1)?;
            write_u32_le(alloc.data, bt_off, seg.len() as u32);
            alloc.data[bt_off + PROP_BT_HEADER_SIZE..bt_off + PROP_BT_HEADER_SIZE + seg.len()]
                .copy_from_slice(seg);
            alloc.data[bt_off + PROP_BT_HEADER_SIZE + seg.len()] = 0;

            // Emit prop_info if present on this node
            if let Some((ref full_name, ref value, prev_serial)) = node.prop {
                let name_bytes = full_name.as_bytes();
                let val_bytes = value.as_bytes();
                let is_ro = full_name.starts_with("ro.");
                let is_long = val_bytes.len() >= PROP_VALUE_MAX;

                let pi_off = alloc.alloc(PROP_INFO_HEADER_SIZE + name_bytes.len() + 1)?;
                let serial = if is_ro {
                    pristine_ro_serial(val_bytes.len())
                } else {
                    clean_rw_serial(val_bytes.len(), prev_serial)
                };
                write_u32_le(alloc.data, pi_off, serial);

                if is_long {
                    alloc.data[pi_off + 4..pi_off + 4 + K_LONG_LEGACY_ERROR.len()]
                        .copy_from_slice(K_LONG_LEGACY_ERROR);
                    // Allocate long string right after prop_info
                    let long_off = alloc.alloc(val_bytes.len() + 1)?;
                    alloc.data[long_off..long_off + val_bytes.len()].copy_from_slice(val_bytes);
                    alloc.data[long_off + val_bytes.len()] = 0;
                    let rel = (long_off - pi_off) as u32;
                    write_u32_le(alloc.data, pi_off + K_LONG_OFFSET_FIELD_POS, rel);
                } else {
                    alloc.data[pi_off + 4..pi_off + 4 + val_bytes.len()].copy_from_slice(val_bytes);
                    // Remaining tail bytes are already zeroed in freshly allocated buffer
                }

                alloc.data[pi_off + PROP_INFO_HEADER_SIZE
                    ..pi_off + PROP_INFO_HEADER_SIZE + name_bytes.len()]
                    .copy_from_slice(name_bytes);
                alloc.data[pi_off + PROP_INFO_HEADER_SIZE + name_bytes.len()] = 0;

                write_u32_le(alloc.data, bt_off + 4, pi_off as u32);
            }

            // Emit children BST (sorted by exact Bionic cmp_prop_name!)
            if !node.children.is_empty() {
                let mut child_vec: Vec<(&[u8], &MemNode)> = node
                    .children
                    .iter()
                    .map(|(k, v)| (k.as_slice(), v))
                    .collect();
                child_vec.sort_by(|a, b| cmp_prop_name(a.0, b.0));
                let children_off = emit_bst(alloc, &child_vec)?;
                write_u32_le(alloc.data, bt_off + 16, children_off);
            }

            let left_off = emit_bst(alloc, &items[..mid])?;
            let right_off = emit_bst(alloc, &items[mid + 1..])?;
            write_u32_le(alloc.data, bt_off + 8, left_off);
            write_u32_le(alloc.data, bt_off + 12, right_off);

            Ok(bt_off as u32)
        }

        let bytes_used = {
            let mut alloc = Alloc {
                data: &mut buf[PROP_AREA_HEADER_SIZE..],
                used: FIRST_OBJ_OFFSET,
                cap: data_cap,
            };
            if !root.children.is_empty() {
                let mut top_vec: Vec<(&[u8], &MemNode)> = root
                    .children
                    .iter()
                    .map(|(k, v)| (k.as_slice(), v))
                    .collect();
                top_vec.sort_by(|a, b| cmp_prop_name(a.0, b.0));
                let root_children_off = emit_bst(&mut alloc, &top_vec)?;
                write_u32_le(alloc.data, 16, root_children_off);
            }
            alloc.used
        };

        // Write pristine 128-byte header
        write_u32_le(&mut buf, 0, bytes_used as u32);
        write_u32_le(&mut buf, 4, 0); // header serial == 0
        write_u32_le(&mut buf, 8, PROP_AREA_MAGIC);
        write_u32_le(&mut buf, 12, PROP_AREA_VERSION);

        Ok(buf)
    }

    pub fn build_default() -> Result<Vec<u8>, PropError> {
        PropAreaBuilder::new(DEFAULT_PROP_AREA_SIZE).build()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_short_and_long_properties() {
        let mut b = PropAreaBuilder::new(DEFAULT_PROP_AREA_SIZE);
        let long_val = "a".repeat(140);
        b.set("ro.build.fingerprint", "google/panther/panther:16/BP2A.250605.031.A2/13578606:user/release-keys").unwrap();
        b.set("ro.build.id", "BP2A.250605.031.A2").unwrap();
        b.set("ro.build.long_prop", &long_val).unwrap();
        b.set("ro.product.model", "Pixel 7").unwrap();
        b.set("ro.product.device", "panther").unwrap();

        let buf = b.build().unwrap();
        let view = PropAreaView::parse(&buf).unwrap();
        assert_eq!(view.serial, 0);

        let fp = view.get("ro.build.fingerprint").unwrap().unwrap();
        assert_eq!(
            fp.value,
            "google/panther/panther:16/BP2A.250605.031.A2/13578606:user/release-keys"
        );
        assert_eq!(fp.serial & 0x00ff_ffff, 0); // pristine counter == 0
        assert!(!fp.is_long);

        let lp = view.get("ro.build.long_prop").unwrap().unwrap();
        assert_eq!(lp.value, long_val);
        assert!(lp.is_long);
        assert_eq!(lp.serial & 0x00fe_ffff, 0); // counter == 0, only K_LONG_FLAG set

        assert_eq!(view.entries().unwrap().len(), 5);
    }

    #[test]
    fn delete_and_rebuild_removes_entries_cleanly() {
        let mut b = PropAreaBuilder::new(DEFAULT_PROP_AREA_SIZE);
        b.set("ro.dalvik.vm.isa.arm", "x86").unwrap();
        b.set("ro.dalvik.vm.isa.arm64", "x86_64").unwrap();
        b.set("ro.dalvik.vm.native.bridge", "libndk_translation.so").unwrap();
        let buf1 = b.build().unwrap();

        let mut b2 = PropAreaBuilder::from_existing(&buf1).unwrap();
        assert!(b2.delete("ro.dalvik.vm.isa.arm"));
        assert!(b2.delete("ro.dalvik.vm.isa.arm64"));
        b2.set("ro.dalvik.vm.native.bridge", "0").unwrap();
        let buf2 = b2.build().unwrap();

        let view2 = PropAreaView::parse(&buf2).unwrap();
        assert!(view2.get("ro.dalvik.vm.isa.arm").unwrap().is_none());
        assert!(view2.get("ro.dalvik.vm.isa.arm64").unwrap().is_none());
        let nb = view2.get("ro.dalvik.vm.native.bridge").unwrap().unwrap();
        assert_eq!(nb.value, "0");
        assert_eq!(nb.serial, 1 << 24);
    }
}
