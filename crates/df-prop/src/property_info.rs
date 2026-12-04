use crate::format::{align_up_4, read_u32_le, write_u32_le, PropError};

const HEADER_SIZE: usize = 24;
const TRIE_NODE_SIZE: usize = 28;
const PROP_ENTRY_SIZE: usize = 16;

/// Parsed view over Android's `/dev/__properties__/property_info` binary trie.
/// Matches AOSP `system/core/property_service/libpropertyinfoparser/property_info_parser.{h,cpp}`.
#[derive(Debug, Clone)]
pub struct PropertyInfoDb {
    bytes: Vec<u8>,
    contexts: Vec<String>,
    root_offset: u32,
}

#[derive(Debug, Clone, Copy)]
struct RawPropEntry {
    name_offset: u32,
    namelen: u32,
    context_index: u32,
    #[allow(dead_code)]
    type_index: u32,
}

#[derive(Debug, Clone, Copy)]
struct RawTrieNode {
    property_entry: u32,
    num_child_nodes: u32,
    child_nodes: u32,
    num_prefixes: u32,
    prefix_entries: u32,
    num_exact_matches: u32,
    exact_match_entries: u32,
}

impl PropertyInfoDb {
    pub fn parse(bytes: Vec<u8>) -> Result<Self, PropError> {
        if bytes.len() < HEADER_SIZE {
            return Err(PropError::InvalidPropertyInfo(
                "file smaller than 24-byte header".into(),
            ));
        }
        let current_version = read_u32_le(&bytes, 0)?;
        let min_version = read_u32_le(&bytes, 4)?;
        let size = read_u32_le(&bytes, 8)? as usize;
        let contexts_offset = read_u32_le(&bytes, 12)? as usize;
        let _types_offset = read_u32_le(&bytes, 16)? as usize;
        let root_offset = read_u32_le(&bytes, 20)?;

        if min_version > 1 || current_version == 0 {
            return Err(PropError::InvalidPropertyInfo(format!(
                "unsupported property_info version {current_version} (min {min_version})"
            )));
        }
        if size > bytes.len() {
            return Err(PropError::InvalidPropertyInfo(format!(
                "declared size {size} exceeds buffer len {}",
                bytes.len()
            )));
        }

        let num_contexts = read_u32_le(&bytes, contexts_offset)? as usize;
        let mut contexts = Vec::with_capacity(num_contexts);
        for i in 0..num_contexts {
            let str_off = read_u32_le(&bytes, contexts_offset + 4 + i * 4)? as usize;
            let s = read_cstr(&bytes, str_off)?;
            contexts.push(s.to_string());
        }

        Ok(Self {
            bytes,
            contexts,
            root_offset,
        })
    }

    pub fn contexts(&self) -> &[String] {
        &self.contexts
    }

    /// Exact port of AOSP `PropertyInfoArea::GetPropertyInfoIndexes`.
    pub fn lookup_context(&self, name: &str) -> Option<&str> {
        let mut current_node = self.read_trie_node(self.root_offset).ok()?;
        let mut best_ctx_idx: u32 = u32::MAX;
        let mut remaining = name;

        loop {
            // Apply prefix match for prefix delimited with '.'
            if let Ok(node_entry) = self.read_prop_entry(current_node.property_entry) {
                if node_entry.context_index != u32::MAX {
                    best_ctx_idx = node_entry.context_index;
                }
            }

            // Check prefixes at this node (longer than the node itself)
            self.check_prefix_match(remaining, &current_node, &mut best_ctx_idx);

            let Some(dot) = remaining.find('.') else {
                break;
            };
            let segment = &remaining[..dot];
            let Some(child) = self.find_child(&current_node, segment) else {
                break;
            };
            current_node = child;
            remaining = &remaining[dot + 1..];
        }

        // At leaf node: check exact matches first
        for i in 0..(current_node.num_exact_matches as usize) {
            if let Ok(entry) = self.read_exact_match(&current_node, i) {
                if let Ok(entry_name) = read_cstr(&self.bytes, entry.name_offset as usize) {
                    if entry_name == remaining {
                        if entry.context_index != u32::MAX {
                            best_ctx_idx = entry.context_index;
                        }
                        return self.context_by_index(best_ctx_idx);
                    }
                }
            }
        }

        // Check prefix matches for prefixes not delimited with '.'
        self.check_prefix_match(remaining, &current_node, &mut best_ctx_idx);
        self.context_by_index(best_ctx_idx)
    }

    fn context_by_index(&self, idx: u32) -> Option<&str> {
        if idx == u32::MAX {
            return None;
        }
        self.contexts.get(idx as usize).map(String::as_str)
    }

    fn check_prefix_match(&self, remaining: &str, node: &RawTrieNode, best_ctx: &mut u32) {
        let rem_len = remaining.len();
        for i in 0..(node.num_prefixes as usize) {
            let Ok(entry) = self.read_prefix(node, i) else {
                continue;
            };
            let plen = entry.namelen as usize;
            if plen > rem_len {
                continue;
            }
            if let Ok(prefix_str) = read_cstr(&self.bytes, entry.name_offset as usize) {
                if remaining.starts_with(prefix_str) {
                    if entry.context_index != u32::MAX {
                        *best_ctx = entry.context_index;
                    }
                    return;
                }
            }
        }
    }

    fn read_trie_node(&self, offset: u32) -> Result<RawTrieNode, PropError> {
        let off = offset as usize;
        if off + TRIE_NODE_SIZE > self.bytes.len() {
            return Err(PropError::InvalidPropertyInfo(format!(
                "trie node out of bounds at {off}"
            )));
        }
        Ok(RawTrieNode {
            property_entry: read_u32_le(&self.bytes, off)?,
            num_child_nodes: read_u32_le(&self.bytes, off + 4)?,
            child_nodes: read_u32_le(&self.bytes, off + 8)?,
            num_prefixes: read_u32_le(&self.bytes, off + 12)?,
            prefix_entries: read_u32_le(&self.bytes, off + 16)?,
            num_exact_matches: read_u32_le(&self.bytes, off + 20)?,
            exact_match_entries: read_u32_le(&self.bytes, off + 24)?,
        })
    }

    fn read_prop_entry(&self, offset: u32) -> Result<RawPropEntry, PropError> {
        let off = offset as usize;
        if off + PROP_ENTRY_SIZE > self.bytes.len() {
            return Err(PropError::InvalidPropertyInfo(format!(
                "property entry out of bounds at {off}"
            )));
        }
        Ok(RawPropEntry {
            name_offset: read_u32_le(&self.bytes, off)?,
            namelen: read_u32_le(&self.bytes, off + 4)?,
            context_index: read_u32_le(&self.bytes, off + 8)?,
            type_index: read_u32_le(&self.bytes, off + 12)?,
        })
    }

    /// In AOSP `property_info_parser.h`, `prefix_entries` is a `uint32_t[]` of offsets to `PropertyEntry`.
    fn read_prefix(&self, node: &RawTrieNode, index: usize) -> Result<RawPropEntry, PropError> {
        let entry_off = read_u32_le(&self.bytes, node.prefix_entries as usize + index * 4)?;
        self.read_prop_entry(entry_off)
    }

    /// In AOSP `property_info_parser.h`, `exact_match_entries` is a `uint32_t[]` of offsets to `PropertyEntry`.
    fn read_exact_match(&self, node: &RawTrieNode, index: usize) -> Result<RawPropEntry, PropError> {
        let entry_off = read_u32_le(&self.bytes, node.exact_match_entries as usize + index * 4)?;
        self.read_prop_entry(entry_off)
    }

    fn find_child(&self, node: &RawTrieNode, segment: &str) -> Option<RawTrieNode> {
        let mut lo = 0usize;
        let mut hi = node.num_child_nodes as usize;
        let array_off = node.child_nodes as usize;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let child_off = read_u32_le(&self.bytes, array_off + mid * 4).ok()?;
            let child = self.read_trie_node(child_off).ok()?;
            let entry = self.read_prop_entry(child.property_entry).ok()?;
            let child_name = read_cstr(&self.bytes, entry.name_offset as usize).ok()?;
            match segment.cmp(child_name) {
                std::cmp::Ordering::Equal => return Some(child),
                std::cmp::Ordering::Less => hi = mid,
                std::cmp::Ordering::Greater => lo = mid + 1,
            }
        }
        None
    }

    /// Builds a valid AOSP-format `property_info` binary blob for host unit tests.
    /// Rules are `(pattern, is_exact, context)`.
    pub fn build_test_blob(default_context: &str, rules: &[(&str, bool, &str)]) -> Vec<u8> {
        let mut buf = vec![0u8; HEADER_SIZE];

        let push_cstr = |b: &mut Vec<u8>, s: &str| -> u32 {
            let off = b.len() as u32;
            b.extend_from_slice(s.as_bytes());
            b.push(0);
            while !b.len().is_multiple_of(4) {
                b.push(0);
            }
            off
        };

        let mut ctx_list: Vec<String> = vec![default_context.to_string()];
        for (_, _, c) in rules {
            if !ctx_list.iter().any(|x| x == c) {
                ctx_list.push((*c).to_string());
            }
        }
        let ctx_str_offs: Vec<u32> = ctx_list.iter().map(|c| push_cstr(&mut buf, c)).collect();

        let contexts_offset = buf.len() as u32;
        buf.extend_from_slice(&(ctx_list.len() as u32).to_le_bytes());
        for off in &ctx_str_offs {
            buf.extend_from_slice(&off.to_le_bytes());
        }

        let types_offset = buf.len() as u32;
        buf.extend_from_slice(&0u32.to_le_bytes());

        // Separate prefixes (sorted longest-to-shortest like AOSP) and exact matches
        let mut prefixes: Vec<(&str, u32)> = Vec::new();
        let mut exacts: Vec<(&str, u32)> = Vec::new();
        for (pat, is_exact, ctx) in rules {
            let idx = ctx_list.iter().position(|c| c == ctx).unwrap() as u32;
            if *is_exact {
                exacts.push((*pat, idx));
            } else {
                prefixes.push((*pat, idx));
            }
        }
        prefixes.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then_with(|| a.0.cmp(b.0)));
        exacts.sort_by(|a, b| a.0.cmp(b.0));

        let root_name_off = push_cstr(&mut buf, "root");
        let root_entry_off = buf.len() as u32;
        buf.extend_from_slice(&root_name_off.to_le_bytes());
        buf.extend_from_slice(&4u32.to_le_bytes());
        buf.extend_from_slice(&0u32.to_le_bytes());
        buf.extend_from_slice(&u32::MAX.to_le_bytes());

        // Emit each prefix PropertyEntry, then store its offset array (matching AOSP)
        let mut prefix_entry_offs = Vec::with_capacity(prefixes.len());
        for (pat, ctx_idx) in &prefixes {
            let name_off = push_cstr(&mut buf, pat);
            let eoff = buf.len() as u32;
            buf.extend_from_slice(&name_off.to_le_bytes());
            buf.extend_from_slice(&(pat.len() as u32).to_le_bytes());
            buf.extend_from_slice(&ctx_idx.to_le_bytes());
            buf.extend_from_slice(&u32::MAX.to_le_bytes());
            prefix_entry_offs.push(eoff);
        }
        let prefixes_offset = buf.len() as u32;
        for off in &prefix_entry_offs {
            buf.extend_from_slice(&off.to_le_bytes());
        }

        // Emit each exact PropertyEntry, then store its offset array (matching AOSP)
        let mut exact_entry_offs = Vec::with_capacity(exacts.len());
        for (pat, ctx_idx) in &exacts {
            let name_off = push_cstr(&mut buf, pat);
            let eoff = buf.len() as u32;
            buf.extend_from_slice(&name_off.to_le_bytes());
            buf.extend_from_slice(&(pat.len() as u32).to_le_bytes());
            buf.extend_from_slice(&ctx_idx.to_le_bytes());
            buf.extend_from_slice(&u32::MAX.to_le_bytes());
            exact_entry_offs.push(eoff);
        }
        let exacts_offset = buf.len() as u32;
        for off in &exact_entry_offs {
            buf.extend_from_slice(&off.to_le_bytes());
        }

        let root_offset = buf.len() as u32;
        buf.extend_from_slice(&root_entry_off.to_le_bytes());
        buf.extend_from_slice(&0u32.to_le_bytes());
        buf.extend_from_slice(&0u32.to_le_bytes());
        buf.extend_from_slice(&(prefixes.len() as u32).to_le_bytes());
        buf.extend_from_slice(&prefixes_offset.to_le_bytes());
        buf.extend_from_slice(&(exacts.len() as u32).to_le_bytes());
        buf.extend_from_slice(&exacts_offset.to_le_bytes());

        let total_size = align_up_4(buf.len());
        buf.resize(total_size, 0);

        write_u32_le(&mut buf, 0, 1);
        write_u32_le(&mut buf, 4, 1);
        write_u32_le(&mut buf, 8, total_size as u32);
        write_u32_le(&mut buf, 12, contexts_offset);
        write_u32_le(&mut buf, 16, types_offset);
        write_u32_le(&mut buf, 20, root_offset);

        buf
    }
}

fn read_cstr(bytes: &[u8], offset: usize) -> Result<&str, PropError> {
    let tail = bytes.get(offset..).ok_or_else(|| {
        PropError::InvalidPropertyInfo(format!("string offset {offset} out of bounds"))
    })?;
    let nul = tail.iter().position(|&b| b == 0).ok_or_else(|| {
        PropError::InvalidPropertyInfo(format!("unterminated string at {offset}"))
    })?;
    std::str::from_utf8(&tail[..nul])
        .map_err(|_| PropError::InvalidPropertyInfo(format!("non-UTF8 string at {offset}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_blob_lookup_prefix_exact_and_default() {
        let blob = PropertyInfoDb::build_test_blob(
            "u:object_r:default_prop:s0",
            &[
                ("ro.build.", false, "u:object_r:build_prop:s0"),
                ("ro.build.fingerprint", true, "u:object_r:fingerprint_prop:s0"),
                ("ro.dalvik.vm.", false, "u:object_r:dalvik_config_prop:s0"),
            ],
        );
        let db = PropertyInfoDb::parse(blob).expect("parse should succeed");
        assert_eq!(
            db.lookup_context("ro.build.fingerprint"),
            Some("u:object_r:fingerprint_prop:s0")
        );
        assert_eq!(
            db.lookup_context("ro.build.id"),
            Some("u:object_r:build_prop:s0")
        );
        assert_eq!(
            db.lookup_context("ro.dalvik.vm.native.bridge"),
            Some("u:object_r:dalvik_config_prop:s0")
        );
        assert_eq!(
            db.lookup_context("persist.unknown.key"),
            Some("u:object_r:default_prop:s0")
        );
    }
}
