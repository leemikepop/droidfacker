//! Dual-ABI (`arm64-v8a` + `x86_64`) Zygisk v4 module for `droidfacker`.
//!
//! Design guardrails:
//! - Strictly NO COW property areas, NO inline `.text` hooks, and NO hooks on `libc.so`.
//! - Unloads cleanly (`DLCLOSE_MODULE_LIBRARY`) in every non-targeted process.
//! - Phase 1.5: `Build.SUPPORTED_ABIS*` JNI alignment + `uname`/`syscall` GOT hooks in native
//!   bridge translators for ARM guest processes on x86_64 AVDs.
//! - Phase 2: Pure GOT/PLT Vulkan (`VkPhysicalDeviceProperties*`), GLES (`glGetString`), and
//!   MEMS sensor (`libsensor.so` `recv`/`recvfrom`) spoofing.

pub mod gpu;
pub mod policy;
pub mod sensors;
#[cfg(target_os = "android")]
mod elf_got;
#[cfg(target_os = "android")]
mod zygisk_abi;

pub use policy::{copy_cstr_truncated, matches_target_package, ZygiskPolicy};
