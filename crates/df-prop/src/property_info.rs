use crate::format::{align_up_4, read_u32_le, write_u32_le, PropError};

const HEADER_SIZE: usize = 24;
const TRIE_NODE_SIZE: usize = 28;
const PROP_ENTRY_SIZE: usize = 16;

/// Parsed view over Android's `/dev/__properties__/property_info` binary trie.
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

    /// Exact port of AOSP `PropertyInfoArea::GetPropertyInfo` context lookup.
    pub fn lookup_context(&self, name: &str) -> Option<&str> {
        let mut current_node = self.read_trie_node(self.root_offset).ok()?;
        let mut best_ctx_idx: Option<u32> = None;

        // Seed with root default context if set
        if let Ok(root_entry) = self.read_prop_entry(current_node.property_entry) {
            if root_entry.context_index != u32::MAX {
                best_ctx_idx = Some(root_entry.context_index);
            }
        }

        let mut remaining = name;
        while !remaining.is_empty() {
            let (segment, rest) = match remaining.find('.') {
                Some(dot) => (&remaining[..dot], &remaining[dot + 1..]),
                None => (remaining, ""),
            };

            // If there is a dot, check if a child node matches this dot-separated segment.
            if remaining.contains('.') {
                if let Some(child) = self.find_child(&current_node, segment) {
                    if let Ok(entry) = self.read_prop_entry(child.property_entry) {
                        if entry.context_index != u32::MAX {
                            best_ctx_idx = Some(entry.context_index);
                        }
                    }
                    current_node = child;
                    remaining = rest;
                    continue;
                }
            }

            // Otherwise check exact matches and prefix matches at `current_node` against `remaining`.
            if let Some(ctx_idx) = self.find_exact_match(&current_node, remaining) {
                if ctx_idx != u32::MAX {
                    best_ctx_idx = Some(ctx_idx);
                    break;
                }
            }
            if let Some(ctx_idx) = self.find_prefix_match(&current_node, remaining) {
                if ctx_idx != u32::MAX {
                    best_ctx_idx = Some(ctx_idx);
                }
            }
            break;
        }

        let idx = best_ctx_idx? as usize;
        self.contexts.get(idx).map(String::as_str)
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

    fn find_exact_match(&self, node: &RawTrieNode, name: &str) -> Option<u32> {
        let mut lo = 0usize;
        let mut hi = node.num_exact_matches as usize;
        let array_off = node.exact_match_entries as usize;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let entry = self
                .read_prop_entry((array_off + mid * PROP_ENTRY_SIZE) as u32)
                .ok()?;
            let entry_name = read_cstr(&self.bytes, entry.name_offset as usize).ok()?;
            match name.cmp(entry_name) {
                std::cmp::Ordering::Equal => return Some(entry.context_index),
                std::cmp::Ordering::Less => hi = mid,
                std::cmp::Ordering::Greater => lo = mid + 1,
            }
        }
        None
    }

    fn find_prefix_match(&self, node: &RawTrieNode, name: &str) -> Option<u32> {
        let array_off = node.prefix_entries as usize;
        let mut best: Option<(usize, u32)> = None;
        for i in 0..(node.num_prefixes as usize) {
            let entry = self
                .read_prop_entry((array_off + i * PROP_ENTRY_SIZE) as u32)
                .ok()?;
            let prefix = read_cstr(&self.bytes, entry.name_offset as usize).ok()?;
            let plen = entry.namelen as usize;
            if name.starts_with(prefix) && best.is_none_or(|(b, _)| plen > b) {
                best = Some((plen, entry.context_index));
            }
        }
        best.map(|(_, idx)| idx)
    }

    /// Builds a minimal valid `property_info` binary blob for host unit tests.
    /// Rules are `(prefix_or_exact, is_exact, context)` attached under the root node,
    /// plus a `default_context`.
    pub fn build_test_blob(
        default_context: &str,
        rules: &[(&str, bool, &str)],
    ) -> Vec<u8> {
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

        // Collect unique contexts
        let mut ctx_list: Vec<String> = vec![default_context.to_string()];
        for (_, _, c) in rules {
            if !ctx_list.iter().any(|x| x == c) {
                ctx_list.push((*c).to_string());
            }
        }
        let ctx_str_offs: Vec<u32> = ctx_list.iter().map(|c| push_cstr(&mut buf, c)).collect();

        // Write contexts table
        let contexts_offset = buf.len() as u32;
        buf.extend_from_slice(&(ctx_list.len() as u32).to_le_bytes());
        for off in &ctx_str_offs {
            buf.extend_from_slice(&off.to_le_bytes());
        }

        // Empty types table
        let types_offset = buf.len() as u32;
        buf.extend_from_slice(&0u32.to_le_bytes());

        // Separate prefixes and exact matches (sorted for binary search on exact matches)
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
        exacts.sort_by(|a, b| a.0.cmp(b.0));

        let root_name_off = push_cstr(&mut buf, "root");
        let prefix_name_offs: Vec<u32> = prefixes
            .iter()
            .map(|(p, _)| push_cstr(&mut buf, p))
            .collect();
        let exact_name_offs: Vec<u32> = exacts
            .iter()
            .map(|(p, _)| push_cstr(&mut buf, p))
            .collect();

        // Root PropertyEntry
        let root_entry_off = buf.len() as u32;
        buf.extend_from_slice(&root_name_off.to_le_bytes());
        buf.extend_from_slice(&4u32.to_le_bytes());
        buf.extend_from_slice(&0u32.to_le_bytes()); // default_context is index 0
        buf.extend_from_slice(&u32::MAX.to_le_bytes());

        let prefixes_offset = buf.len() as u32;
        for ((pat, ctx_idx), name_off) in prefixes.iter().zip(prefix_name_offs.iter()) {
            buf.extend_from_slice(&name_off.to_le_bytes());
            buf.extend_from_slice(&(pat.len() as u32).to_le_bytes());
            buf.extend_from_slice(&ctx_idx.to_le_bytes());
            buf.extend_from_slice(&u32::MAX.to_le_bytes());
        }

        let exacts_offset = buf.len() as u32;
        for ((pat, ctx_idx), name_off) in exacts.iter().zip(exact_name_offs.iter()) {
            buf.extend_from_slice(&name_off.to_le_bytes());
            buf.extend_from_slice(&(pat.len() as u32).to_le_bytes());
            buf.extend_from_slice(&ctx_idx.to_le_bytes());
            buf.extend_from_slice(&u32::MAX.to_le_bytes());
        }

        let root_offset = buf.len() as u32;
        buf.extend_from_slice(&root_entry_off.to_le_bytes());
        buf.extend_from_slice(&0u32.to_le_bytes()); // num_child_nodes
        buf.extend_from_slice(&0u32.to_le_bytes()); // child_nodes
        buf.extend_from_slice(&(prefixes.len() as u32).to_le_bytes());
        buf.extend_from_slice(&prefixes_offset.to_le_bytes());
        buf.extend_from_slice(&(exacts.len() as u32).to_le_bytes());
        buf.extend_from_slice(&exacts_offset.to_le_bytes());

        let total_size = align_up_4(buf.len());
        buf.resize(total_size, 0);

        write_u32_le(&mut buf, 0, 1); // current_version
        write_u32_le(&mut buf, 4, 1); // minimum_supported_version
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
