pub mod fingerprint;
pub mod schema;
pub mod validate;

pub use fingerprint::{is_aosp_build_id, parse_fingerprint, release_api_levels, ParsedFingerprint};
pub use schema::{
    AbiInfo, ApiLevels, BootState, BuildInfo, HardwareInfo, KernelInfo, Meta, Partitions, Profile,
    SocInfo,
};
pub use validate::{
    expand_boot_props, expand_late_abi_props, expand_late_emu_cleanup_props,
    expand_system_build_prop_overrides, validate_profile, CoherenceIssue, PropMutations,
    ValidationReport,
};
