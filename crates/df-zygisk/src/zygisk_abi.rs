//! Minimal, zero-dependency Zygisk v4 C ABI implementation for Android (`aarch64` + `x86_64`).

use crate::policy::{copy_cstr_truncated, matches_target_package, ZygiskPolicy, ZYGISK_POLICY_PATH};
use std::ffi::{c_char, c_int, c_long, c_void, CStr, CString};
use std::fs;
use std::io::{Read, Write};
use std::os::unix::io::FromRawFd;
use std::ptr;
use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::OnceLock;

const ZYGISK_API_VERSION: c_long = 4;
const OPTION_DLCLOSE_MODULE_LIBRARY: c_int = 1;

// Opaque JNI types (only the exact function table slots we use)
type JniEnv = *mut *const JniNativeInterface;
type Jstring = *mut c_void;
type Jint = i32;
type Jboolean = u8;
type Jobject = *mut c_void;

#[repr(C)]
struct JniNativeInterface {
    _reserved: [*const c_void; 4],
    _slots_4_to_168: [*const c_void; 165],
    // Slot 169: GetStringUTFChars
    get_string_utf_chars:
        unsafe extern "C" fn(env: JniEnv, string: Jstring, is_copy: *mut Jboolean) -> *const c_char,
    // Slot 170: ReleaseStringUTFChars
    release_string_utf_chars: unsafe extern "C" fn(env: JniEnv, string: Jstring, utf: *const c_char),
}

#[repr(C)]
struct AppSpecializeArgsV4 {
    uid: *mut Jint,
    gid: *mut Jint,
    gids: *mut Jobject,
    runtime_flags: *mut Jint,
    rlimits: *mut Jobject,
    mount_external: *mut Jint,
    se_info: *mut Jstring,
    nice_name: *mut Jstring,
    instruction_set: *mut Jstring,
    app_data_dir: *mut Jstring,
    fds_to_ignore: *const Jobject,
    is_child_zygote: *const Jboolean,
    is_top_app: *const Jboolean,
    pkg_data_info_list: *const Jobject,
    whitelisted_data_info_list: *const Jobject,
    mount_data_storage_dirs: *const Jboolean,
    mount_storage_dirs: *const Jboolean,
}

#[repr(C)]
struct ServerSpecializeArgsV1 {
    uid: *mut Jint,
    gid: *mut Jint,
    gids: *mut Jobject,
    runtime_flags: *mut Jint,
    permitted_capabilities: *mut i64,
    effective_capabilities: *mut i64,
}

#[repr(C)]
struct ModuleAbi {
    api_version: c_long,
    impl_ptr: *mut c_void,
    pre_app_specialize: unsafe extern "C" fn(*mut c_void, *mut AppSpecializeArgsV4),
    post_app_specialize: unsafe extern "C" fn(*mut c_void, *const AppSpecializeArgsV4),
    pre_server_specialize: unsafe extern "C" fn(*mut c_void, *mut ServerSpecializeArgsV1),
    post_server_specialize: unsafe extern "C" fn(*mut c_void, *const ServerSpecializeArgsV1),
}

#[repr(C)]
struct ApiTable {
    impl_ptr: *mut c_void,
    register_module: unsafe extern "C" fn(*mut ApiTable, *mut ModuleAbi) -> bool,
    hook_jni_native_methods:
        unsafe extern "C" fn(JniEnv, *const c_char, *mut c_void, c_int),
    plt_hook_register:
        unsafe extern "C" fn(libc::dev_t, libc::ino_t, *const c_char, *mut c_void, *mut *mut c_void),
    exempt_fd: unsafe extern "C" fn(c_int) -> bool,
    plt_hook_commit: unsafe extern "C" fn() -> bool,
    connect_companion: unsafe extern "C" fn(*mut c_void) -> c_int,
    set_option: unsafe extern "C" fn(*mut c_void, c_int),
    get_module_dir: unsafe extern "C" fn(*mut c_void) -> c_int,
    get_flags: unsafe extern "C" fn(*mut c_void) -> u32,
}

struct ModuleState {
    api: *mut ApiTable,
    env: JniEnv,
    active_policy: Option<ZygiskPolicy>,
}

static ACTIVE_POLICY: OnceLock<ZygiskPolicy> = OnceLock::new();
static ORIG_UNAME: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());

/// Companion handler (runs as root inside Zygisk companion daemon).
/// Streams `/data/adb/droidfacker/runtime/zygisk.json` over the companion socket.
#[no_mangle]
pub unsafe extern "C" fn zygisk_companion_entry(client_fd: c_int) {
    if client_fd < 0 {
        return;
    }
    let mut stream = fs::File::from_raw_fd(client_fd);
    let data = fs::read(ZYGISK_POLICY_PATH).unwrap_or_default();
    let len = data.len() as u32;
    let _ = stream.write_all(&len.to_le_bytes());
    if !data.is_empty() {
        let _ = stream.write_all(&data);
    }
}

/// Main Zygisk v4 module entrypoint invoked inside forked processes.
#[no_mangle]
pub unsafe extern "C" fn zygisk_module_entry(api_raw: *mut c_void, env_raw: *mut c_void) {
    let api = api_raw.cast::<ApiTable>();
    let env = env_raw.cast::<*const JniNativeInterface>();
    if api.is_null() {
        return;
    }
    let state = Box::new(ModuleState {
        api,
        env,
        active_policy: None,
    });
    let state_ptr = Box::into_raw(state).cast::<c_void>();
    let abi = Box::new(ModuleAbi {
        api_version: ZYGISK_API_VERSION,
        impl_ptr: state_ptr,
        pre_app_specialize,
        post_app_specialize,
        pre_server_specialize,
        post_server_specialize,
    });
    let abi_ptr = Box::into_raw(abi);
    let ok = ((*api).register_module)(api, abi_ptr);
    if !ok {
        let _ = Box::from_raw(abi_ptr);
        let _ = Box::from_raw(state_ptr.cast::<ModuleState>());
    }
}

unsafe extern "C" fn pre_server_specialize(impl_ptr: *mut c_void, _args: *mut ServerSpecializeArgsV1) {
    let state = &mut *impl_ptr.cast::<ModuleState>();
    ((*state.api).set_option)((*state.api).impl_ptr, OPTION_DLCLOSE_MODULE_LIBRARY);
}

unsafe extern "C" fn post_server_specialize(_impl_ptr: *mut c_void, _args: *const ServerSpecializeArgsV1) {}

unsafe extern "C" fn pre_app_specialize(impl_ptr: *mut c_void, args: *mut AppSpecializeArgsV4) {
    let state = &mut *impl_ptr.cast::<ModuleState>();
    if args.is_null() || (*args).nice_name.is_null() {
        ((*state.api).set_option)((*state.api).impl_ptr, OPTION_DLCLOSE_MODULE_LIBRARY);
        return;
    }

    let process_name = match jstring_to_rust(state.env, *(*args).nice_name) {
        Some(s) => s,
        None => {
            ((*state.api).set_option)((*state.api).impl_ptr, OPTION_DLCLOSE_MODULE_LIBRARY);
            return;
        }
    };

    let policy = fetch_policy_from_companion(state.api);
    match policy {
        Some(p) if p.enabled && matches_target_package(&process_name, &p.target_packages) => {
            state.active_policy = Some(p);
        }
        _ => {
            // Unload completely in non-targeted processes (zero maps/memory footprint)
            ((*state.api).set_option)((*state.api).impl_ptr, OPTION_DLCLOSE_MODULE_LIBRARY);
        }
    }
}

unsafe extern "C" fn post_app_specialize(impl_ptr: *mut c_void, _args: *const AppSpecializeArgsV4) {
    let state = &mut *impl_ptr.cast::<ModuleState>();
    let Some(policy) = state.active_policy.take() else {
        return;
    };

    if !policy.spoof_uname {
        return;
    }

    let _ = ACTIVE_POLICY.set(policy);

    // Register PLT hook on `uname` for mapped app libraries (and libart/libandroid_runtime if needed),
    // strictly avoiding inline hooks on `libc.so` or any `__system_property_*` symbol.
    if let Ok(maps) = fs::read_to_string("/proc/self/maps") {
        let mut seen: Vec<(libc::dev_t, libc::ino_t)> = Vec::new();
        let sym = CString::new("uname").unwrap();
        for line in maps.lines() {
            if let Some((dev, ino, path)) = parse_maps_lib_entry(line) {
                if !should_plt_hook_path(path) || seen.contains(&(dev, ino)) {
                    continue;
                }
                seen.push((dev, ino));
                let mut old_fn: *mut c_void = ptr::null_mut();
                ((*state.api).plt_hook_register)(
                    dev,
                    ino,
                    sym.as_ptr(),
                    hooked_uname as *mut c_void,
                    &mut old_fn,
                );
                if !old_fn.is_null() {
                    let _ = ORIG_UNAME.compare_exchange(
                        ptr::null_mut(),
                        old_fn,
                        Ordering::Release,
                        Ordering::Relaxed,
                    );
                }
            }
        }
        let _ = ((*state.api).plt_hook_commit)();
    }
}

unsafe extern "C" fn hooked_uname(buf: *mut libc::utsname) -> c_int {
    let orig_ptr = ORIG_UNAME.load(Ordering::Acquire);
    let rc = if !orig_ptr.is_null() {
        let orig: unsafe extern "C" fn(*mut libc::utsname) -> c_int =
            std::mem::transmute(orig_ptr);
        orig(buf)
    } else {
        libc::uname(buf)
    };
    if rc == 0 && !buf.is_null() {
        if let Some(policy) = ACTIVE_POLICY.get() {
            if !policy.uname_machine.is_empty() {
                let dst = std::slice::from_raw_parts_mut(
                    (*buf).machine.as_mut_ptr().cast::<u8>(),
                    (*buf).machine.len(),
                );
                copy_cstr_truncated(dst, &policy.uname_machine);
            }
            if let Some(ref rel) = policy.uname_release {
                let dst = std::slice::from_raw_parts_mut(
                    (*buf).release.as_mut_ptr().cast::<u8>(),
                    (*buf).release.len(),
                );
                copy_cstr_truncated(dst, rel);
            }
        }
    }
    rc
}

unsafe fn jstring_to_rust(env: JniEnv, jstr: Jstring) -> Option<String> {
    if env.is_null() || jstr.is_null() {
        return None;
    }
    let funcs = *env;
    let cptr = ((*funcs).get_string_utf_chars)(env, jstr, ptr::null_mut());
    if cptr.is_null() {
        return None;
    }
    let s = CStr::from_ptr(cptr).to_string_lossy().into_owned();
    ((*funcs).release_string_utf_chars)(env, jstr, cptr);
    Some(s)
}

unsafe fn fetch_policy_from_companion(api: *mut ApiTable) -> Option<ZygiskPolicy> {
    let fd = ((*api).connect_companion)((*api).impl_ptr);
    if fd < 0 {
        return None;
    }
    let mut stream = fs::File::from_raw_fd(fd);
    let mut len_buf = [0u8; 4];
    stream.read_exact(&mut len_buf).ok()?;
    let len = u32::from_le_bytes(len_buf) as usize;
    if len == 0 || len > 1024 * 1024 {
        return None;
    }
    let mut payload = vec![0u8; len];
    stream.read_exact(&mut payload).ok()?;
    serde_json::from_slice(&payload).ok()
}

fn should_plt_hook_path(path: &str) -> bool {
    path.ends_with(".so")
        && (path.starts_with("/data/app/")
            || path.starts_with("/data/local/")
            || path.contains("/lib/arm64/")
            || path.contains("/lib/x86_64/"))
        && !path.ends_with("/libc.so")
}

fn parse_maps_lib_entry(line: &str) -> Option<(libc::dev_t, libc::ino_t, &str)> {
    let mut parts = line.split_whitespace();
    let _addr = parts.next()?;
    let _perms = parts.next()?;
    let _offset = parts.next()?;
    let dev_str = parts.next()?;
    let ino_str = parts.next()?;
    let path = parts.next()?;

    let (maj_hex, min_hex) = dev_str.split_once(':')?;
    let maj = u32::from_str_radix(maj_hex, 16).ok()?;
    let min = u32::from_str_radix(min_hex, 16).ok()?;
    let dev = libc::makedev(maj, min);
    let ino = ino_str.parse::<libc::ino_t>().ok()?;
    Some((dev, ino, path))
}
