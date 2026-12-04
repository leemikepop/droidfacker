use std::cmp::Ordering;
use thiserror::Error;

/// Bionic `prop_area` constants (Android 11-17).
pub const PROP_AREA_HEADER_SIZE: usize = 128;
pub const PROP_AREA_MAGIC: u32 = 0x504f_5250; // "PROP"
pub const PROP_AREA_VERSION: u32 = 0xfc6e_d0ab;
pub const DEFAULT_PROP_AREA_SIZE: usize = 128 * 1024;

/// Inside `data` (starting at file offset 128):
/// - [0..20): root `prop_bt` (`prop_trie_node`)
/// - [20..112): 92-byte `dirty_backup_area` (`PROP_VALUE_MAX`)
/// - [112..): first allocated object
pub const PROP_BT_HEADER_SIZE: usize = 20;
pub const PROP_VALUE_MAX: usize = 92;
pub const DIRTY_BACKUP_OFFSET: usize = PROP_BT_HEADER_SIZE;
pub const FIRST_OBJ_OFFSET: usize = PROP_BT_HEADER_SIZE + PROP_VALUE_MAX; // 112

/// `prop_info` layout:
/// - [0..4): serial (`u32`)
/// - [4..96): value[92] OR long_property { error_message[56], offset: u32, pad[32] }
/// - [96..): NUL-terminated full property name
pub const PROP_INFO_HEADER_SIZE: usize = 4 + PROP_VALUE_MAX; // 96
pub const K_LONG_FLAG: u32 = 1 << 16;
pub const K_DIRTY_FLAG: u32 = 1;
pub const K_LONG_LEGACY_ERROR: &[u8] = b"Must use __system_property_read_callback()";
pub const K_LONG_LEGACY_ERROR_BUF_SIZE: usize = 56;
pub const K_LONG_OFFSET_FIELD_POS: usize = 4 + K_LONG_LEGACY_ERROR_BUF_SIZE; // 60 in prop_info

#[derive(Debug, Error)]
pub enum PropError {
    #[error("I/O error on {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("invalid prop_area header: {0}")]
    InvalidAreaHeader(String),
    #[error("invalid prop_area structure: {0}")]
    InvalidAreaData(String),
    #[error("prop_area capacity exceeded (need {needed} bytes, capacity {capacity} bytes)")]
    AreaFull { needed: usize, capacity: usize },
    #[error("invalid property_info file: {0}")]
    InvalidPropertyInfo(String),
    #[error("no SELinux context found for property '{0}'")]
    UnknownContext(String),
    #[error("invalid property name or value: {0}")]
    InvalidProperty(String),
}

/// Exact Bionic `cmp_prop_name` ordering: shorter segment first, then lexicographical byte order.
pub fn cmp_prop_name(a: &[u8], b: &[u8]) -> Ordering {
    a.len().cmp(&b.len()).then_with(|| a.cmp(b))
}

#[inline]
pub const fn align_up_4(n: usize) -> usize {
    (n + 3) & !3
}

#[inline]
pub fn read_u32_le(buf: &[u8], offset: usize) -> Result<u32, PropError> {
    let slice = buf
        .get(offset..offset + 4)
        .ok_or_else(|| PropError::InvalidAreaData(format!("u32 out of bounds at {offset}")))?;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

#[inline]
pub fn write_u32_le(buf: &mut [u8], offset: usize, val: u32) {
    buf[offset..offset + 4].copy_from_slice(&val.to_le_bytes());
}

/// Compute pristine `serial` for an `ro.*` property (update counter = 0, dirty = 0).
#[inline]
pub fn pristine_ro_serial(value_len: usize) -> u32 {
    if value_len >= PROP_VALUE_MAX {
        ((K_LONG_LEGACY_ERROR.len() as u32) << 24) | K_LONG_FLAG
    } else {
        (value_len as u32) << 24
    }
}

/// Compute clean `serial` for a non-`ro.` property, preserving its counter (clearing dirty bit).
#[inline]
pub fn clean_rw_serial(value_len: usize, prev_serial: Option<u32>) -> u32 {
    let counter = prev_serial.map(|s| s & 0x00fe_fffe).unwrap_or(0);
    if value_len >= PROP_VALUE_MAX {
        ((K_LONG_LEGACY_ERROR.len() as u32) << 24) | K_LONG_FLAG | counter
    } else {
        ((value_len as u32) << 24) | counter
    }
}
