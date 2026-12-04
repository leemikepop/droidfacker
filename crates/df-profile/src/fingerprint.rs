use serde::{Deserialize, Serialize};

/// Parsed fields of an Android build fingerprint:
/// `brand/product/device:release/id/incremental:type/tags`
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedFingerprint {
    pub brand: String,
    pub product: String,
    pub device: String,
    pub release: String,
    pub id: String,
    pub incremental: String,
    pub build_type: String,
    pub tags: String,
}

/// Parses a standard 8-field Android build fingerprint.
pub fn parse_fingerprint(fp: &str) -> Option<ParsedFingerprint> {
    let mut colon_parts = fp.split(':');
    let left = colon_parts.next()?;
    let mid = colon_parts.next()?;
    let right = colon_parts.next()?;
    if colon_parts.next().is_some() {
        return None;
    }

    let left_parts: Vec<&str> = left.split('/').collect();
    let mid_parts: Vec<&str> = mid.split('/').collect();
    let right_parts: Vec<&str> = right.split('/').collect();

    if left_parts.len() != 3 || mid_parts.len() != 3 || right_parts.len() != 2 {
        return None;
    }
    if left_parts.iter().any(|s| s.is_empty())
        || mid_parts.iter().any(|s| s.is_empty())
        || right_parts.iter().any(|s| s.is_empty())
    {
        return None;
    }

    Some(ParsedFingerprint {
        brand: left_parts[0].to_string(),
        product: left_parts[1].to_string(),
        device: left_parts[2].to_string(),
        release: mid_parts[0].to_string(),
        id: mid_parts[1].to_string(),
        incremental: mid_parts[2].to_string(),
        build_type: right_parts[0].to_string(),
        tags: right_parts[1].to_string(),
    })
}

/// Maps an Android release string (e.g. "12", "15", "16", "16.1", "17") to valid SDK API levels.
/// Mirrors `droidtells` M2a `release_api_levels`:
/// 10 -> [29], 11 -> [30], 12 -> [31, 32], >= 13 -> [m + 20].
pub fn release_api_levels(release: &str) -> Option<Vec<u32>> {
    let major_str = release.split('.').next()?;
    if major_str.is_empty() || !major_str.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let major: u32 = major_str.parse().ok()?;
    match major {
        10 => Some(vec![29]),
        11 => Some(vec![30]),
        12 => Some(vec![31, 32]),
        m if m >= 13 => Some(vec![m + 20]),
        _ => None,
    }
}

/// Checks whether a build ID (or any `-`-separated segment of it) matches AOSP format:
/// `^[A-Z][A-Z0-9]{3}\.\d{6}\.\d{3}(\.[A-Z0-9]+)?$`
pub fn is_aosp_build_id(build_id: &str) -> bool {
    build_id.split('-').any(is_aosp_segment)
}

fn is_aosp_segment(seg: &str) -> bool {
    let parts: Vec<&str> = seg.split('.').collect();
    if parts.len() != 3 && parts.len() != 4 {
        return false;
    }
    let p0 = parts[0].as_bytes();
    if p0.len() != 4
        || !p0[0].is_ascii_uppercase()
        || !p0[1..].iter().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
    {
        return false;
    }
    let p1 = parts[1].as_bytes();
    if p1.len() != 6 || !p1.iter().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let p2 = parts[2].as_bytes();
    if p2.len() != 3 || !p2.iter().all(|b| b.is_ascii_digit()) {
        return false;
    }
    if parts.len() == 4 {
        let p3 = parts[3].as_bytes();
        if p3.is_empty() || !p3.iter().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit()) {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_valid_fingerprint() {
        let fp = "google/panther/panther:16/BP2A.250605.031.A2/13578606:user/release-keys";
        let p = parse_fingerprint(fp).expect("should parse");
        assert_eq!(p.brand, "google");
        assert_eq!(p.product, "panther");
        assert_eq!(p.device, "panther");
        assert_eq!(p.release, "16");
        assert_eq!(p.id, "BP2A.250605.031.A2");
        assert_eq!(p.incremental, "13578606");
        assert_eq!(p.build_type, "user");
        assert_eq!(p.tags, "release-keys");
    }

    #[test]
    fn reject_invalid_fingerprints() {
        assert!(parse_fingerprint("invalid").is_none());
        assert!(parse_fingerprint("a/b:15/id/inc:user/release-keys").is_none());
        assert!(parse_fingerprint("a/b/:15/id/inc:user/release-keys").is_none());
    }

    #[test]
    fn release_api_mapping() {
        assert_eq!(release_api_levels("10"), Some(vec![29]));
        assert_eq!(release_api_levels("11"), Some(vec![30]));
        assert_eq!(release_api_levels("12"), Some(vec![31, 32]));
        assert_eq!(release_api_levels("15"), Some(vec![35]));
        assert_eq!(release_api_levels("16.1"), Some(vec![36]));
        assert_eq!(release_api_levels("17"), Some(vec![37]));
        assert_eq!(release_api_levels("Baklava"), None);
        assert_eq!(release_api_levels("8.1"), None);
    }

    #[test]
    fn aosp_build_id_matching() {
        assert!(is_aosp_build_id("CP3A.261005.002.A1"));
        assert!(is_aosp_build_id("AQ3A.250226.002"));
        assert!(is_aosp_build_id("SKQ1.230401.001"));
        assert!(!is_aosp_build_id("73.0.A.2.53"));
        assert!(!is_aosp_build_id("FP6.QREL.16.95.0"));
        assert!(!is_aosp_build_id("V1UGS35H.38-11-5-2"));
    }
}
