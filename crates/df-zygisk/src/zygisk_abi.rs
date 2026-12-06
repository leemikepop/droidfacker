//! Minimal, zero-dependency Zygisk v4 C ABI implementation for Android (`aarch64` + `x86_64`).
//!
//! Guardrails:
//! - Strictly NO COW property areas and NO hooks on `libc.so` or `__system_property_*`.
//! - Unloads cleanly (`OPTION_DLCLOSE_MODULE_LIBRARY`) in every non-targeted process.
//! - Only invokes Zygisk `ApiTable` callbacks inside `preAppSpecialize` / `postAppSpecialize`
//!   (never stores or dereferences `ApiTable` after specialization returns).
//! - Phase 1.5 capabilities:
//!   1. Aligns Java `Build.SUPPORTED_ABIS` / `SUPPORTED_64_BIT_ABIS` / `SUPPORTED_32_BIT_ABIS`
//!      with `ro.product.cpu.abilist` (matching post-boot `service.sh` cleanup in `hybrid` mode).
//!   2. When running an ARM guest process (`instruction_set == "arm64"` / `"arm"`), PLT-hooks
//!      `uname` in `libndk_translation*.so` / `libhoudini*.so` during `postAppSpecialize` so
//!      ARM64 guest code sees `utsname.machine == "aarch64"` (zero `isa_kernel_mismatch`).

use crate::elf_got::{find_lib_exec_addr, patch_loaded_libs, GotPatchTarget};
use crate::gpu;
use crate::policy::{
    copy_cstr_truncated, is_arm_instruction_set, matches_target_package, ZygiskPolicy,
    ZYGISK_POLICY_PATH,
};
use crate::sensors;
use std::ffi::{c_char, c_int, c_long, c_void, CStr, CString};
use std::fs;
use std::io::{Read, Write};
use std::os::unix::io::FromRawFd;
use std::ptr;
use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::OnceLock;

const ZYGISK_API_VERSION: c_long = 4;
const OPTION_DLCLOSE_MODULE_LIBRARY: c_int = 1;

// Verified JNI vtable indices from Android NDK jni.h
const JNI_FIND_CLASS: usize = 6;
const JNI_EXCEPTION_CLEAR: usize = 17;
const JNI_DELETE_LOCAL_REF: usize = 23;
const JNI_GET_STATIC_FIELD_ID: usize = 144;
const JNI_SET_STATIC_OBJECT_FIELD: usize = 154;
const JNI_NEW_STRING_UTF: usize = 167;
const JNI_GET_STRING_UTF_CHARS: usize = 169;
const JNI_RELEASE_STRING_UTF_CHARS: usize = 170;
const JNI_NEW_OBJECT_ARRAY: usize = 172;
const JNI_SET_OBJECT_ARRAY_ELEMENT: usize = 174;
const JNI_EXCEPTION_CHECK: usize = 228;

type JniEnv = *mut *const *const c_void;
type Jclass = *mut c_void;
type JfieldId = *mut c_void;
type Jobject = *mut c_void;
type JobjectArray = *mut c_void;
type Jstring = *mut c_void;
type Jint = i32;
type Jsize = i32;
type Jboolean = u8;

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
    register_module: Option<unsafe extern "C" fn(*mut ApiTable, *mut ModuleAbi) -> bool>,
    hook_jni_native_methods: Option<unsafe extern "C" fn(JniEnv, *const c_char, *mut c_void, c_int)>,
    plt_hook_register: Option<
        unsafe extern "C" fn(libc::dev_t, libc::ino_t, *const c_char, *mut c_void, *mut *mut c_void),
    >,
    exempt_fd: Option<unsafe extern "C" fn(c_int) -> bool>,
    plt_hook_commit: Option<unsafe extern "C" fn() -> bool>,
    connect_companion: Option<unsafe extern "C" fn(*mut c_void) -> c_int>,
    set_option: Option<unsafe extern "C" fn(*mut c_void, c_int)>,
    get_module_dir: Option<unsafe extern "C" fn(*mut c_void) -> c_int>,
    get_flags: Option<unsafe extern "C" fn(*mut c_void) -> u32>,
}

struct ModuleState {
    api: *mut ApiTable,
    env: JniEnv,
    active_policy: Option<ZygiskPolicy>,
    is_arm_guest: bool,
    is_target_package: bool,
}

struct ActiveRuntime {
    policy: ZygiskPolicy,
    is_arm_guest: bool,
}

#[repr(C)]
struct JniNativeMethod {
    name: *const c_char,
    signature: *const c_char,
    fn_ptr: *mut c_void,
}

static ACTIVE_RUNTIME: OnceLock<ActiveRuntime> = OnceLock::new();
static ORIG_UNAME: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static ORIG_SYSCALL: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static ORIG_NLOADER_DLOPEN: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static ORIG_NLOADER_DLOPEN_EXT: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static ORIG_TRANS_DLOPEN: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static ORIG_TRANS_DLOPEN_EXT: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static LOADER_DLOPEN: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static LOADER_ANDROID_DLOPEN_EXT: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static NLOADER_CALLER_ADDR: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static TRANS_CALLER_ADDR: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static ORIG_JNI_GLES20_GET_STRING: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static ORIG_JNI_GLES10_GET_STRING: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static ORIG_JNI_GLIMPL_GET_STRING: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());

/// Companion handler (runs as root inside Zygisk companion daemon).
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
    let env = env_raw.cast::<*const *const c_void>();
    if api.is_null() {
        return;
    }
    let Some(register_fn) = (*api).register_module else {
        return;
    };
    let state = Box::new(ModuleState {
        api,
        env,
        active_policy: None,
        is_arm_guest: false,
        is_target_package: false,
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
    if !register_fn(api, abi_ptr) {
        let _ = Box::from_raw(abi_ptr);
        let _ = Box::from_raw(state_ptr.cast::<ModuleState>());
    }
}

unsafe fn set_dlclose(api: *mut ApiTable) {
    if let Some(f) = (*api).set_option {
        f((*api).impl_ptr, OPTION_DLCLOSE_MODULE_LIBRARY);
    }
}

unsafe extern "C" fn pre_server_specialize(
    impl_ptr: *mut c_void,
    _args: *mut ServerSpecializeArgsV1,
) {
    let state = &mut *impl_ptr.cast::<ModuleState>();
    set_dlclose(state.api);
}

unsafe extern "C" fn post_server_specialize(
    _impl_ptr: *mut c_void,
    _args: *const ServerSpecializeArgsV1,
) {
}

unsafe extern "C" fn pre_app_specialize(impl_ptr: *mut c_void, args: *mut AppSpecializeArgsV4) {
    let state = &mut *impl_ptr.cast::<ModuleState>();
    if args.is_null() || (*args).nice_name.is_null() {
        set_dlclose(state.api);
        return;
    }

    let Some(process_name) = jstring_to_rust(state.env, *(*args).nice_name) else {
        set_dlclose(state.api);
        return;
    };

    let isa = if !(*args).instruction_set.is_null() {
        jstring_to_rust(state.env, *(*args).instruction_set)
    } else {
        None
    };

    let uid = if !(*args).uid.is_null() {
        *(*args).uid
    } else {
        0
    };

    match fetch_policy_from_companion(state.api) {
        Some(p) if p.enabled && matches_target_package(&process_name, &p.target_packages) => {
            state.is_arm_guest = is_arm_instruction_set(isa.as_deref());
            state.is_target_package = true;
            state.active_policy = Some(p);
        }
        Some(p)
            if p.enabled
                && uid >= 10000
                && p.spoof_supported_abis_jni
                && !p.abilist.is_empty() =>
        {
            // One-shot JNI ABI alignment for non-targeted user apps so Java Build.SUPPORTED_ABIS*
            // and Build.CPU_ABI* agree with global ro.product.cpu.abilist* in hybrid mode; the
            // library immediately unloads via dlclose in post_app_specialize with zero resident hooks.
            state.is_arm_guest = false;
            state.is_target_package = false;
            state.active_policy = Some(p);
        }
        _ => {
            set_dlclose(state.api);
        }
    }
}

unsafe extern "C" fn post_app_specialize(
    impl_ptr: *mut c_void,
    _args: *const AppSpecializeArgsV4,
) {
    let state = &mut *impl_ptr.cast::<ModuleState>();
    let Some(policy) = state.active_policy.take() else {
        return;
    };

    // 1. Align Java Build.SUPPORTED_ABIS* and Build.CPU_ABI* with ro.product.cpu.abilist*
    if policy.spoof_supported_abis_jni && !policy.abilist.is_empty() {
        spoof_build_supported_abis(state.env, &policy);
    }

    if !state.is_target_package {
        set_dlclose(state.api);
        return;
    }

    let need_uname = policy.spoof_uname && state.is_arm_guest;
    let need_gpu = policy.spoof_gpu && gpu::hooks::init(&policy);
    let need_sensors = policy.spoof_sensors;

    if !need_uname && !need_gpu && !need_sensors {
        // Nothing needs to remain resident in this process.
        set_dlclose(state.api);
        return;
    }

    let _ = ACTIVE_RUNTIME.set(ActiveRuntime {
        policy,
        is_arm_guest: state.is_arm_guest,
    });

    // 2. For ARM guest processes (e.g. armOnly via libndk_translation), patch GOT/PLT entries for
    //    `uname` and `syscall` inside `libndk_translation*.so` via `dl_iterate_phdr` (works even
    //    when SUSFS `add_sus_map` has already hidden `libndk_translation.so` from `/proc/self/maps`!).
    if need_uname {
        let targets = [
            GotPatchTarget {
                symbol: "uname",
                replacement: hooked_uname as *mut c_void,
                original_out: &ORIG_UNAME,
            },
            GotPatchTarget {
                symbol: "syscall",
                replacement: hooked_syscall as *mut c_void,
                original_out: &ORIG_SYSCALL,
            },
        ];
        let patched = patch_loaded_libs(should_plt_hook_uname, &targets);
        if patched == 0 {
            install_translator_uname_plt_hooks(state.api);
        }
    }

    // 3 & 4. Install Phase 2 system-library PLT hooks (`libsensor.so`, `libandroid_runtime.so`,
    //    `libnativeloader.so`) through Zygisk's own `plt_hook_register` + `plt_hook_commit` inside
    //    `post_app_specialize` so they coordinate cleanly with Zygisk-Next's `exp_hook`/`lsplt`
    //    page protections (avoiding any `SEGV_ACCERR` when Zygisk-Next restores its own hooks in
    //    `libandroid_runtime.so` after specialization).
    let mut pending_plt: Vec<(fn(&str) -> bool, &'static str, *mut c_void, &'static AtomicPtr<c_void>)> =
        Vec::new();

    if need_sensors {
        sensors::hooks::init();
        pending_plt.push((
            is_sensor_lib,
            "recv",
            sensors::hooks::hook_recv_ptr(),
            sensors::hooks::orig_recv(),
        ));
        pending_plt.push((
            is_sensor_lib,
            "recvfrom",
            sensors::hooks::hook_recvfrom_ptr(),
            sensors::hooks::orig_recvfrom(),
        ));
    }

    if need_gpu {
        // Hook Java GLES20/GLES10/GLImpl.glGetString via official Zygisk JNI hook API
        // (zero inline hooks, zero libc.so hooks, catches Java off-screen EGL pbuffer probes).
        install_gles_jni_hooks(state.api, state.env);

        pending_plt.push((
            is_android_runtime_lib,
            "glGetString",
            gpu::hooks::hook_gl_get_string_ptr(),
            gpu::hooks::orig_gl_get_string(),
        ));
        pending_plt.push((
            is_android_runtime_lib,
            "eglGetProcAddress",
            gpu::hooks::hook_egl_get_proc_ptr(),
            gpu::hooks::orig_egl_get_proc(),
        ));
        pending_plt.push((
            is_android_runtime_lib,
            "vkGetPhysicalDeviceProperties",
            gpu::hooks::hook_vk_get_props_ptr(),
            gpu::hooks::orig_vk_get_props(),
        ));
        pending_plt.push((
            is_android_runtime_lib,
            "vkGetPhysicalDeviceProperties2",
            gpu::hooks::hook_vk_get_props2_ptr(),
            gpu::hooks::orig_vk_get_props2(),
        ));
        pending_plt.push((
            is_android_runtime_lib,
            "vkGetInstanceProcAddr",
            gpu::hooks::hook_vk_gipa_ptr(),
            gpu::hooks::orig_vk_gipa(),
        ));

        // Resolve Bionic's __loader_* symbols (checking libdl_android.so / ld-android.so too)
        // for namespace-safe late app `.so` GOT hooking.
        let (has_dlopen, has_dlopen_ext) = init_bionic_loader_hooks();
        if has_dlopen || has_dlopen_ext {
            let nl_caller = find_lib_exec_addr(is_nativeloader_lib);
            if !nl_caller.is_null() {
                NLOADER_CALLER_ADDR.store(nl_caller as *mut c_void, Ordering::Release);
                if has_dlopen {
                    pending_plt.push((
                        is_nativeloader_lib,
                        "dlopen",
                        hooked_nloader_dlopen as *mut c_void,
                        &ORIG_NLOADER_DLOPEN,
                    ));
                }
                if has_dlopen_ext {
                    pending_plt.push((
                        is_nativeloader_lib,
                        "android_dlopen_ext",
                        hooked_nloader_android_dlopen_ext as *mut c_void,
                        &ORIG_NLOADER_DLOPEN_EXT,
                    ));
                }
            }
            // Translator libraries may be hidden from /proc/self/maps by SUSFS; patch via elf_got.
            let tr_caller = find_lib_exec_addr(is_translator_lib);
            if !tr_caller.is_null() {
                TRANS_CALLER_ADDR.store(tr_caller as *mut c_void, Ordering::Release);
                let mut tr_targets = Vec::new();
                if has_dlopen {
                    tr_targets.push(GotPatchTarget {
                        symbol: "dlopen",
                        replacement: hooked_trans_dlopen as *mut c_void,
                        original_out: &ORIG_TRANS_DLOPEN,
                    });
                }
                if has_dlopen_ext {
                    tr_targets.push(GotPatchTarget {
                        symbol: "android_dlopen_ext",
                        replacement: hooked_trans_android_dlopen_ext as *mut c_void,
                        original_out: &ORIG_TRANS_DLOPEN_EXT,
                    });
                }
                if !tr_targets.is_empty() {
                    let _ = patch_loaded_libs(is_translator_lib, &tr_targets);
                }
            }
        }

        let _ = gpu::hooks::patch_translator_proxies();
        let _ = gpu::hooks::patch_app_libs();
    }

    if !pending_plt.is_empty() {
        commit_zygisk_plt_hooks(state.api, &pending_plt);
    }
}

unsafe fn install_gles_jni_hooks(api: *mut ApiTable, env: JniEnv) {
    if env.is_null() {
        return;
    }
    let Some(hook_jni) = (*api).hook_jni_native_methods else {
        return;
    };
    let m_name = CString::new("glGetString").unwrap();
    let m_sig = CString::new("(I)Ljava/lang/String;").unwrap();

    let entries: [(&str, *mut c_void, &'static AtomicPtr<c_void>); 3] = [
        (
            "android/opengl/GLES20",
            hooked_jni_gles20_gl_get_string as *mut c_void,
            &ORIG_JNI_GLES20_GET_STRING,
        ),
        (
            "android/opengl/GLES10",
            hooked_jni_gles10_gl_get_string as *mut c_void,
            &ORIG_JNI_GLES10_GET_STRING,
        ),
        (
            "com/google/android/gles_jni/GLImpl",
            hooked_jni_glimpl_gl_get_string as *mut c_void,
            &ORIG_JNI_GLIMPL_GET_STRING,
        ),
    ];

    for (cls_name, hook_fn, orig_atom) in entries {
        if let Ok(c_cls) = CString::new(cls_name) {
            let mut method = JniNativeMethod {
                name: m_name.as_ptr(),
                signature: m_sig.as_ptr(),
                fn_ptr: hook_fn,
            };
            hook_jni(
                env,
                c_cls.as_ptr(),
                (&mut method as *mut JniNativeMethod).cast::<c_void>(),
                1,
            );
            let _ = jni_clear_if_exception(env);
            if !method.fn_ptr.is_null() && method.fn_ptr != hook_fn {
                orig_atom.store(method.fn_ptr, Ordering::Release);
            }
        }
    }
}

unsafe fn jni_gles_gl_get_string_common(
    env: JniEnv,
    cls_or_obj: Jobject,
    name: Jint,
    orig_atom: &AtomicPtr<c_void>,
) -> Jstring {
    if let Some(spoofed) = gpu::hooks::gles_override_cstr(name as u32) {
        if !env.is_null() {
            let new_string_utf: unsafe extern "C" fn(JniEnv, *const c_char) -> Jstring =
                std::mem::transmute(jni_slot(env, JNI_NEW_STRING_UTF));
            let jstr = new_string_utf(env, spoofed.as_ptr());
            if !jstr.is_null() && !jni_clear_if_exception(env) {
                return jstr;
            }
        }
    }
    let orig_ptr = orig_atom.load(Ordering::Acquire);
    if !orig_ptr.is_null() {
        let orig: unsafe extern "C" fn(JniEnv, Jobject, Jint) -> Jstring =
            std::mem::transmute(orig_ptr);
        return orig(env, cls_or_obj, name);
    }
    ptr::null_mut()
}

unsafe extern "C" fn hooked_jni_gles20_gl_get_string(
    env: JniEnv,
    cls: Jobject,
    name: Jint,
) -> Jstring {
    jni_gles_gl_get_string_common(env, cls, name, &ORIG_JNI_GLES20_GET_STRING)
}

unsafe extern "C" fn hooked_jni_gles10_gl_get_string(
    env: JniEnv,
    cls: Jobject,
    name: Jint,
) -> Jstring {
    jni_gles_gl_get_string_common(env, cls, name, &ORIG_JNI_GLES10_GET_STRING)
}

unsafe extern "C" fn hooked_jni_glimpl_gl_get_string(
    env: JniEnv,
    obj: Jobject,
    name: Jint,
) -> Jstring {
    jni_gles_gl_get_string_common(env, obj, name, &ORIG_JNI_GLIMPL_GET_STRING)
}

fn is_sensor_lib(path: &str) -> bool {
    path.ends_with("/libsensor.so")
}

fn is_android_runtime_lib(path: &str) -> bool {
    path.ends_with("/libandroid_runtime.so") || path.ends_with("/libandroid_graphics.so")
}

fn is_nativeloader_lib(path: &str) -> bool {
    path.ends_with("/libnativeloader.so")
}

fn is_translator_lib(path: &str) -> bool {
    if !path.ends_with(".so") || path.ends_with("/libc.so") || path.ends_with("/libdl.so") {
        return false;
    }
    path.contains("libndk_translation") || path.contains("libhoudini")
}

unsafe fn init_bionic_loader_hooks() -> (bool, bool) {
    let s_dlopen = CString::new("__loader_dlopen").unwrap();
    let s_dlopen_ext = CString::new("__loader_android_dlopen_ext").unwrap();
    let p_dlopen = gpu::hooks::resolve_bionic_loader_symbol(s_dlopen.as_ptr());
    let p_dlopen_ext = gpu::hooks::resolve_bionic_loader_symbol(s_dlopen_ext.as_ptr());
    if !p_dlopen.is_null() {
        LOADER_DLOPEN.store(p_dlopen, Ordering::Release);
    }
    if !p_dlopen_ext.is_null() {
        LOADER_ANDROID_DLOPEN_EXT.store(p_dlopen_ext, Ordering::Release);
    }
    (!p_dlopen.is_null(), !p_dlopen_ext.is_null())
}

/// Registers and commits PLT hooks via Zygisk's `ApiTable` while keeping all `old_fn` out-slots
/// pinned in memory across `plt_hook_commit()`.
unsafe fn commit_zygisk_plt_hooks(
    api: *mut ApiTable,
    specs: &[(fn(&str) -> bool, &'static str, *mut c_void, &'static AtomicPtr<c_void>)],
) {
    let (Some(reg_fn), Some(commit_fn)) = ((*api).plt_hook_register, (*api).plt_hook_commit) else {
        return;
    };
    let Ok(maps) = fs::read_to_string("/proc/self/maps") else {
        return;
    };

    // Keep boxed out-slots and CStrings pinned in memory until after commit_fn() completes.
    let mut pinned_slots: Vec<(Box<*mut c_void>, CString, &'static AtomicPtr<c_void>)> = Vec::new();
    let mut seen: Vec<(libc::dev_t, libc::ino_t, &'static str)> = Vec::new();

    for line in maps.lines() {
        let Some((dev, ino, path)) = parse_maps_lib_entry(line) else {
            continue;
        };
        for &(pred, sym, replacement, orig_atom) in specs {
            if !pred(path) || seen.contains(&(dev, ino, sym)) {
                continue;
            }
            let Ok(c_sym) = CString::new(sym) else {
                continue;
            };
            seen.push((dev, ino, sym));
            let mut slot = Box::new(ptr::null_mut::<c_void>());
            let slot_ptr: *mut *mut c_void = &mut *slot;
            reg_fn(dev, ino, c_sym.as_ptr(), replacement, slot_ptr);
            pinned_slots.push((slot, c_sym, orig_atom));
        }
    }

    if !pinned_slots.is_empty() && commit_fn() {
        for (slot, _c_sym, orig_atom) in pinned_slots {
            let old = *slot;
            if !old.is_null() {
                let _ = orig_atom.compare_exchange(
                    ptr::null_mut(),
                    old,
                    Ordering::Release,
                    Ordering::Relaxed,
                );
            }
        }
    }
}

unsafe fn call_loader_dlopen(
    filename: *const c_char,
    flags: c_int,
    caller: *const c_void,
    fallback: &AtomicPtr<c_void>,
) -> *mut c_void {
    let loader_fn = LOADER_DLOPEN.load(Ordering::Acquire);
    let handle = if !loader_fn.is_null() && !caller.is_null() {
        let f: unsafe extern "C" fn(*const c_char, c_int, *const c_void) -> *mut c_void =
            std::mem::transmute(loader_fn);
        f(filename, flags, caller)
    } else {
        let orig_ptr = fallback.load(Ordering::Acquire);
        if !orig_ptr.is_null() {
            let orig: unsafe extern "C" fn(*const c_char, c_int) -> *mut c_void =
                std::mem::transmute(orig_ptr);
            orig(filename, flags)
        } else {
            libc::dlopen(filename, flags)
        }
    };
    if !handle.is_null() {
        let _ = gpu::hooks::patch_app_libs();
    }
    handle
}

unsafe fn call_loader_android_dlopen_ext(
    filename: *const c_char,
    flags: c_int,
    extinfo: *const c_void,
    caller: *const c_void,
    fallback: &AtomicPtr<c_void>,
) -> *mut c_void {
    let loader_fn = LOADER_ANDROID_DLOPEN_EXT.load(Ordering::Acquire);
    let handle = if !loader_fn.is_null() && !caller.is_null() {
        let f: unsafe extern "C" fn(
            *const c_char,
            c_int,
            *const c_void,
            *const c_void,
        ) -> *mut c_void = std::mem::transmute(loader_fn);
        f(filename, flags, extinfo, caller)
    } else {
        let orig_ptr = fallback.load(Ordering::Acquire);
        if orig_ptr.is_null() {
            return ptr::null_mut();
        }
        let orig: unsafe extern "C" fn(*const c_char, c_int, *const c_void) -> *mut c_void =
            std::mem::transmute(orig_ptr);
        orig(filename, flags, extinfo)
    };
    if !handle.is_null() {
        let _ = gpu::hooks::patch_app_libs();
    }
    handle
}

unsafe extern "C" fn hooked_nloader_dlopen(filename: *const c_char, flags: c_int) -> *mut c_void {
    call_loader_dlopen(
        filename,
        flags,
        NLOADER_CALLER_ADDR.load(Ordering::Acquire),
        &ORIG_NLOADER_DLOPEN,
    )
}

unsafe extern "C" fn hooked_nloader_android_dlopen_ext(
    filename: *const c_char,
    flags: c_int,
    extinfo: *const c_void,
) -> *mut c_void {
    call_loader_android_dlopen_ext(
        filename,
        flags,
        extinfo,
        NLOADER_CALLER_ADDR.load(Ordering::Acquire),
        &ORIG_NLOADER_DLOPEN_EXT,
    )
}

unsafe extern "C" fn hooked_trans_dlopen(filename: *const c_char, flags: c_int) -> *mut c_void {
    call_loader_dlopen(
        filename,
        flags,
        TRANS_CALLER_ADDR.load(Ordering::Acquire),
        &ORIG_TRANS_DLOPEN,
    )
}

unsafe extern "C" fn hooked_trans_android_dlopen_ext(
    filename: *const c_char,
    flags: c_int,
    extinfo: *const c_void,
) -> *mut c_void {
    call_loader_android_dlopen_ext(
        filename,
        flags,
        extinfo,
        TRANS_CALLER_ADDR.load(Ordering::Acquire),
        &ORIG_TRANS_DLOPEN_EXT,
    )
}

unsafe fn install_translator_uname_plt_hooks(api: *mut ApiTable) {
    let (Some(reg_fn), Some(commit_fn)) = ((*api).plt_hook_register, (*api).plt_hook_commit) else {
        return;
    };
    let Ok(maps) = fs::read_to_string("/proc/self/maps") else {
        return;
    };
    let mut seen: Vec<(libc::dev_t, libc::ino_t)> = Vec::new();
    let sym_uname = CString::new("uname").unwrap();
    let mut hooked_any = false;

    for line in maps.lines() {
        let Some((dev, ino, path)) = parse_maps_lib_entry(line) else {
            continue;
        };
        if !should_plt_hook_uname(path) || seen.contains(&(dev, ino)) {
            continue;
        }
        seen.push((dev, ino));
        let mut old_fn: *mut c_void = ptr::null_mut();
        reg_fn(
            dev,
            ino,
            sym_uname.as_ptr(),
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
            hooked_any = true;
        }
    }
    if hooked_any {
        let _ = commit_fn();
    }
}

unsafe fn apply_uname_spoof(buf: *mut libc::utsname) {
    if buf.is_null() {
        return;
    }
    if let Some(rt) = ACTIVE_RUNTIME.get() {
        if rt.is_arm_guest && !rt.policy.uname_machine.is_empty() {
            let dst = std::slice::from_raw_parts_mut(
                (*buf).machine.as_mut_ptr().cast::<u8>(),
                (*buf).machine.len(),
            );
            copy_cstr_truncated(dst, &rt.policy.uname_machine);
        }
        if let Some(ref rel) = rt.policy.uname_release {
            let dst = std::slice::from_raw_parts_mut(
                (*buf).release.as_mut_ptr().cast::<u8>(),
                (*buf).release.len(),
            );
            copy_cstr_truncated(dst, rel);
        }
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
    if rc == 0 {
        apply_uname_spoof(buf);
    }
    rc
}

unsafe extern "C" fn hooked_syscall(
    number: c_long,
    a1: usize,
    a2: usize,
    a3: usize,
    a4: usize,
    a5: usize,
    a6: usize,
) -> c_long {
    let orig_ptr = ORIG_SYSCALL.load(Ordering::Acquire);
    let rc = if !orig_ptr.is_null() {
        let orig: unsafe extern "C" fn(c_long, usize, usize, usize, usize, usize, usize) -> c_long =
            std::mem::transmute(orig_ptr);
        orig(number, a1, a2, a3, a4, a5, a6)
    } else {
        libc::syscall(number, a1, a2, a3, a4, a5, a6)
    };
    if number == libc::SYS_uname && rc == 0 {
        apply_uname_spoof(a1 as *mut libc::utsname);
    }
    rc
}

#[inline]
unsafe fn jni_slot(env: JniEnv, slot: usize) -> *const c_void {
    *(*env).add(slot)
}

unsafe fn jni_clear_if_exception(env: JniEnv) -> bool {
    let check: unsafe extern "C" fn(JniEnv) -> Jboolean =
        std::mem::transmute(jni_slot(env, JNI_EXCEPTION_CHECK));
    if check(env) != 0 {
        let clear: unsafe extern "C" fn(JniEnv) =
            std::mem::transmute(jni_slot(env, JNI_EXCEPTION_CLEAR));
        clear(env);
        return true;
    }
    false
}

unsafe fn spoof_build_supported_abis(env: JniEnv, policy: &ZygiskPolicy) {
    if env.is_null() {
        return;
    }
    let find_class: unsafe extern "C" fn(JniEnv, *const c_char) -> Jclass =
        std::mem::transmute(jni_slot(env, JNI_FIND_CLASS));
    let get_static_field: unsafe extern "C" fn(JniEnv, Jclass, *const c_char, *const c_char) -> JfieldId =
        std::mem::transmute(jni_slot(env, JNI_GET_STATIC_FIELD_ID));
    let set_static_obj: unsafe extern "C" fn(JniEnv, Jclass, JfieldId, Jobject) =
        std::mem::transmute(jni_slot(env, JNI_SET_STATIC_OBJECT_FIELD));
    let new_obj_array: unsafe extern "C" fn(JniEnv, Jsize, Jclass, Jobject) -> JobjectArray =
        std::mem::transmute(jni_slot(env, JNI_NEW_OBJECT_ARRAY));
    let set_array_elem: unsafe extern "C" fn(JniEnv, JobjectArray, Jsize, Jobject) =
        std::mem::transmute(jni_slot(env, JNI_SET_OBJECT_ARRAY_ELEMENT));
    let new_string_utf: unsafe extern "C" fn(JniEnv, *const c_char) -> Jstring =
        std::mem::transmute(jni_slot(env, JNI_NEW_STRING_UTF));
    let delete_local_ref: unsafe extern "C" fn(JniEnv, Jobject) =
        std::mem::transmute(jni_slot(env, JNI_DELETE_LOCAL_REF));

    let cls_build_name = CString::new("android/os/Build").unwrap();
    let cls_str_name = CString::new("java/lang/String").unwrap();
    let sig_str_arr = CString::new("[Ljava/lang/String;").unwrap();
    let sig_str = CString::new("Ljava/lang/String;").unwrap();

    let build_cls = find_class(env, cls_build_name.as_ptr());
    if build_cls.is_null() || jni_clear_if_exception(env) {
        return;
    }
    let str_cls = find_class(env, cls_str_name.as_ptr());
    if str_cls.is_null() || jni_clear_if_exception(env) {
        delete_local_ref(env, build_cls);
        return;
    }

    let fields: [(&str, &[String]); 3] = [
        ("SUPPORTED_ABIS", &policy.abilist),
        ("SUPPORTED_64_BIT_ABIS", &policy.abilist64),
        ("SUPPORTED_32_BIT_ABIS", &policy.abilist32),
    ];

    for (field_name, items) in fields {
        let Ok(c_field) = CString::new(field_name) else {
            continue;
        };
        let fid = get_static_field(env, build_cls, c_field.as_ptr(), sig_str_arr.as_ptr());
        if fid.is_null() || jni_clear_if_exception(env) {
            continue;
        }
        let arr = new_obj_array(env, items.len() as Jsize, str_cls, ptr::null_mut());
        if arr.is_null() || jni_clear_if_exception(env) {
            continue;
        }
        for (idx, item) in items.iter().enumerate() {
            if let Ok(c_item) = CString::new(item.as_str()) {
                let jstr = new_string_utf(env, c_item.as_ptr());
                if !jstr.is_null() && !jni_clear_if_exception(env) {
                    set_array_elem(env, arr, idx as Jsize, jstr);
                    delete_local_ref(env, jstr);
                }
            }
        }
        set_static_obj(env, build_cls, fid, arr);
        let _ = jni_clear_if_exception(env);
        delete_local_ref(env, arr);
    }

    // Align deprecated Build.CPU_ABI and Build.CPU_ABI2 matching AOSP Build.java:
    // on 64-bit VMs these come from SUPPORTED_64_BIT_ABIS[0] and SUPPORTED_64_BIT_ABIS[1] (or "").
    let vm_abis = if !policy.abilist64.is_empty() {
        &policy.abilist64
    } else {
        &policy.abilist
    };
    let cpu_abi = vm_abis.first().map(String::as_str).unwrap_or("");
    let cpu_abi2 = vm_abis.get(1).map(String::as_str).unwrap_or("");
    for (field_name, value) in [("CPU_ABI", cpu_abi), ("CPU_ABI2", cpu_abi2)] {
        if let (Ok(c_field), Ok(c_val)) = (CString::new(field_name), CString::new(value)) {
            let fid = get_static_field(env, build_cls, c_field.as_ptr(), sig_str.as_ptr());
            if !fid.is_null() && !jni_clear_if_exception(env) {
                let jstr = new_string_utf(env, c_val.as_ptr());
                if !jstr.is_null() && !jni_clear_if_exception(env) {
                    set_static_obj(env, build_cls, fid, jstr);
                    let _ = jni_clear_if_exception(env);
                    delete_local_ref(env, jstr);
                }
            }
        }
    }

    delete_local_ref(env, str_cls);
    delete_local_ref(env, build_cls);
}

unsafe fn jstring_to_rust(env: JniEnv, jstr: Jstring) -> Option<String> {
    if env.is_null() || jstr.is_null() {
        return None;
    }
    let get_utf: unsafe extern "C" fn(JniEnv, Jstring, *mut Jboolean) -> *const c_char =
        std::mem::transmute(jni_slot(env, JNI_GET_STRING_UTF_CHARS));
    let rel_utf: unsafe extern "C" fn(JniEnv, Jstring, *const c_char) =
        std::mem::transmute(jni_slot(env, JNI_RELEASE_STRING_UTF_CHARS));

    let cptr = get_utf(env, jstr, ptr::null_mut());
    if cptr.is_null() {
        return None;
    }
    let s = CStr::from_ptr(cptr).to_string_lossy().into_owned();
    rel_utf(env, jstr, cptr);
    Some(s)
}

unsafe fn fetch_policy_from_companion(api: *mut ApiTable) -> Option<ZygiskPolicy> {
    let connect_fn = (*api).connect_companion?;
    let fd = connect_fn((*api).impl_ptr);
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

fn should_plt_hook_uname(path: &str) -> bool {
    if !path.ends_with(".so") || path.ends_with("/libc.so") {
        return false;
    }
    path.contains("libndk_translation") || path.contains("libhoudini")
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
