//! Dual-ABI (`arm64-v8a` + `x86_64`) Zygisk v4 module for `droidfacker`.
//!
//! Design guardrails:
//! - Strictly NO COW property areas and NO hooks on `libc.so` `__system_property_*` functions.
//! - Unloads cleanly (`DLCLOSE_MODULE_LIBRARY`) in every non-targeted process.
//! - Phase 1 scope: non-property runtime tells (`uname().machine` / `release` via PLT hook in
//!   target app libraries to neutralize `isa_kernel_mismatch` on x86_64 `armOnly` processes).

pub mod policy;
#[cfg(target_os = "android")]
mod elf_got;
#[cfg(target_os = "android")]
mod zygisk_abi;

pub use policy::{copy_cstr_truncated, matches_target_package, ZygiskPolicy};
