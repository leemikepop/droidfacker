//! Vulkan (`VkPhysicalDeviceProperties` / `Properties2`) and OpenGL ES (`glGetString`)
//! spoofing helpers and pure GOT/PLT hook handlers (zero inline hooks, zero `libc.so` hooks).

use crate::policy::{copy_cstr_truncated, ZygiskPolicy};
use std::ffi::{c_void, CString};

pub const GL_VENDOR: u32 = 0x1F00;
pub const GL_RENDERER: u32 = 0x1F01;
pub const GL_VERSION: u32 = 0x1F02;

/// Vulkan `VK_PHYSICAL_DEVICE_TYPE_INTEGRATED_GPU = 1`.
pub const VK_PHYSICAL_DEVICE_TYPE_INTEGRATED_GPU: u32 = 1;

/// Leading ABI-exact header of Vulkan `VkPhysicalDeviceProperties` (Vulkan 1.0–1.3).
/// Every field up to `deviceName[256]` is 4-byte aligned with zero padding on 32-bit and 64-bit.
#[repr(C)]
pub struct VkPhysicalDevicePropertiesHeader {
    pub api_version: u32,
    pub driver_version: u32,
    pub vendor_id: u32,
    pub device_id: u32,
    pub device_type: u32,
    pub device_name: [u8; 256],
}

/// Leading ABI-exact header of Vulkan `VkPhysicalDeviceProperties2`.
/// On 64-bit targets: `sType` @ 0, 4-byte pad, `pNext` @ 8, `properties` @ 16.
#[repr(C)]
pub struct VkPhysicalDeviceProperties2Header {
    pub s_type: u32,
    pub p_next: *mut c_void,
    pub properties: VkPhysicalDevicePropertiesHeader,
}

#[derive(Debug, Clone)]
pub struct GpuSpoofState {
    pub vulkan_vendor_id: Option<u32>,
    pub vulkan_device_id: Option<u32>,
    pub vulkan_device_type: u32,
    pub vulkan_device_name: Option<String>,
    pub gles_vendor: Option<CString>,
    pub gles_renderer: Option<CString>,
    pub gles_version: Option<CString>,
}

impl GpuSpoofState {
    pub fn from_policy(policy: &ZygiskPolicy) -> Self {
        Self {
            vulkan_vendor_id: policy.vulkan_vendor_id,
            vulkan_device_id: policy.vulkan_device_id,
            vulkan_device_type: policy
                .vulkan_device_type
                .unwrap_or(VK_PHYSICAL_DEVICE_TYPE_INTEGRATED_GPU),
            vulkan_device_name: policy.vulkan_device_name.clone(),
            gles_vendor: policy
                .gles_vendor
                .as_deref()
                .and_then(|s| CString::new(s).ok()),
            gles_renderer: policy
                .gles_renderer
                .as_deref()
                .and_then(|s| CString::new(s).ok()),
            gles_version: policy
                .gles_version
                .as_deref()
                .and_then(|s| CString::new(s).ok()),
        }
    }

    pub fn has_any_override(&self) -> bool {
        self.vulkan_vendor_id.is_some()
            || self.vulkan_device_name.is_some()
            || self.gles_vendor.is_some()
            || self.gles_renderer.is_some()
            || self.gles_version.is_some()
    }
}

/// Rewrites the identity fields of `VkPhysicalDeviceProperties` in place.
pub fn rewrite_vk_properties_header(
    props: &mut VkPhysicalDevicePropertiesHeader,
    state: &GpuSpoofState,
) {
    if let Some(vid) = state.vulkan_vendor_id {
        props.vendor_id = vid;
    }
    if let Some(did) = state.vulkan_device_id {
        props.device_id = did;
    }
    props.device_type = state.vulkan_device_type;
    if let Some(ref name) = state.vulkan_device_name {
        copy_cstr_truncated(&mut props.device_name, name);
    }
}

/// Returns a spoofed C string for `glGetString(name)` if configured.
pub fn select_gles_override(name: u32, state: &GpuSpoofState) -> Option<&CString> {
    match name {
        GL_VENDOR => state.gles_vendor.as_ref(),
        GL_RENDERER => state.gles_renderer.as_ref(),
        GL_VERSION => state.gles_version.as_ref(),
        _ => None,
    }
}

#[cfg(target_os = "android")]
pub mod hooks {
    use super::*;
    use crate::elf_got::{find_lib_exec_addr, patch_loaded_libs, GotPatchTarget};
    use std::ffi::{c_char, CStr};
    use std::ptr;
    use std::sync::atomic::{AtomicPtr, Ordering};
    use std::sync::OnceLock;

    static GPU_STATE: OnceLock<GpuSpoofState> = OnceLock::new();

    static ORIG_VK_GET_PROPS: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
    static ORIG_VK_GET_PROPS2: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
    static ORIG_VK_GIPA: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
    static ORIG_GL_GET_STRING: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
    static ORIG_EGL_GET_PROC: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
    static ORIG_APP_DLSYM: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
    static LOADER_DLSYM: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
    static APP_CALLER_ADDR: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());

    pub fn init(policy: &ZygiskPolicy) -> bool {
        let state = GpuSpoofState::from_policy(policy);
        if !state.has_any_override() {
            return false;
        }
        let _ = GPU_STATE.set(state);
        // Resolve Bionic's internal __loader_dlsym so caller namespace attribution stays exact.
        let sym = CString::new("__loader_dlsym").unwrap();
        let fn_ptr = unsafe { resolve_bionic_loader_symbol(sym.as_ptr()) };
        if !fn_ptr.is_null() {
            LOADER_DLSYM.store(fn_ptr, Ordering::Release);
        }
        true
    }

    pub fn gles_override_cstr(name: u32) -> Option<&'static CString> {
        GPU_STATE.get().and_then(|s| select_gles_override(name, s))
    }

    /// Resolves Bionic internal `__loader_*` symbols across `RTLD_DEFAULT`, `libdl_android.so`,
    /// and `ld-android.so` (since `__loader_android_dlopen_ext` is exported from `libdl_android.so`,
    /// not `libdl.so`).
    pub unsafe fn resolve_bionic_loader_symbol(sym: *const c_char) -> *mut c_void {
        let direct = libc::dlsym(libc::RTLD_DEFAULT, sym);
        if !direct.is_null() {
            return direct;
        }
        for lib in ["libdl_android.so", "ld-android.so", "libdl.so"] {
            if let Ok(c_lib) = CString::new(lib) {
                let h = libc::dlopen(c_lib.as_ptr(), libc::RTLD_NOW | libc::RTLD_NOLOAD);
                if !h.is_null() {
                    let p = libc::dlsym(h, sym);
                    if !p.is_null() {
                        return p;
                    }
                }
            }
        }
        ptr::null_mut()
    }

    pub fn hook_gl_get_string_ptr() -> *mut c_void {
        hooked_gl_get_string as *mut c_void
    }
    pub fn orig_gl_get_string() -> &'static AtomicPtr<c_void> {
        &ORIG_GL_GET_STRING
    }
    pub fn hook_egl_get_proc_ptr() -> *mut c_void {
        hooked_egl_get_proc_address as *mut c_void
    }
    pub fn orig_egl_get_proc() -> &'static AtomicPtr<c_void> {
        &ORIG_EGL_GET_PROC
    }
    pub fn hook_vk_get_props_ptr() -> *mut c_void {
        hooked_vk_get_physical_device_properties as *mut c_void
    }
    pub fn orig_vk_get_props() -> &'static AtomicPtr<c_void> {
        &ORIG_VK_GET_PROPS
    }
    pub fn hook_vk_get_props2_ptr() -> *mut c_void {
        hooked_vk_get_physical_device_properties2 as *mut c_void
    }
    pub fn orig_vk_get_props2() -> &'static AtomicPtr<c_void> {
        &ORIG_VK_GET_PROPS2
    }
    pub fn hook_vk_gipa_ptr() -> *mut c_void {
        hooked_vk_get_instance_proc_addr as *mut c_void
    }
    pub fn orig_vk_gipa() -> &'static AtomicPtr<c_void> {
        &ORIG_VK_GIPA
    }

    pub unsafe fn patch_translator_proxies() -> usize {
        let gpu_targets = [
            GotPatchTarget {
                symbol: "glGetString",
                replacement: hooked_gl_get_string as *mut c_void,
                original_out: &ORIG_GL_GET_STRING,
            },
            GotPatchTarget {
                symbol: "eglGetProcAddress",
                replacement: hooked_egl_get_proc_address as *mut c_void,
                original_out: &ORIG_EGL_GET_PROC,
            },
            GotPatchTarget {
                symbol: "vkGetPhysicalDeviceProperties",
                replacement: hooked_vk_get_physical_device_properties as *mut c_void,
                original_out: &ORIG_VK_GET_PROPS,
            },
            GotPatchTarget {
                symbol: "vkGetPhysicalDeviceProperties2",
                replacement: hooked_vk_get_physical_device_properties2 as *mut c_void,
                original_out: &ORIG_VK_GET_PROPS2,
            },
            GotPatchTarget {
                symbol: "vkGetInstanceProcAddr",
                replacement: hooked_vk_get_instance_proc_addr as *mut c_void,
                original_out: &ORIG_VK_GIPA,
            },
        ];
        patch_loaded_libs(is_translator_gpu_proxy_lib, &gpu_targets)
    }

    pub unsafe fn patch_app_libs() -> usize {
        if APP_CALLER_ADDR.load(Ordering::Acquire).is_null() {
            let caller = find_lib_exec_addr(is_app_native_lib);
            if !caller.is_null() {
                let _ = APP_CALLER_ADDR.compare_exchange(
                    ptr::null_mut(),
                    caller as *mut c_void,
                    Ordering::Release,
                    Ordering::Relaxed,
                );
            }
        }
        let app_targets = [
            GotPatchTarget {
                symbol: "glGetString",
                replacement: hooked_gl_get_string as *mut c_void,
                original_out: &ORIG_GL_GET_STRING,
            },
            GotPatchTarget {
                symbol: "eglGetProcAddress",
                replacement: hooked_egl_get_proc_address as *mut c_void,
                original_out: &ORIG_EGL_GET_PROC,
            },
            GotPatchTarget {
                symbol: "vkGetPhysicalDeviceProperties",
                replacement: hooked_vk_get_physical_device_properties as *mut c_void,
                original_out: &ORIG_VK_GET_PROPS,
            },
            GotPatchTarget {
                symbol: "vkGetPhysicalDeviceProperties2",
                replacement: hooked_vk_get_physical_device_properties2 as *mut c_void,
                original_out: &ORIG_VK_GET_PROPS2,
            },
            GotPatchTarget {
                symbol: "vkGetInstanceProcAddr",
                replacement: hooked_vk_get_instance_proc_addr as *mut c_void,
                original_out: &ORIG_VK_GIPA,
            },
            GotPatchTarget {
                symbol: "dlsym",
                replacement: hooked_app_dlsym as *mut c_void,
                original_out: &ORIG_APP_DLSYM,
            },
        ];
        patch_loaded_libs(is_app_native_lib, &app_targets)
    }

    fn is_translator_gpu_proxy_lib(path: &str) -> bool {
        if !path.ends_with(".so") || path.contains("droidfacker") {
            return false;
        }
        path.contains("libndk_translation_proxy_libGLES")
            || path.contains("libndk_translation_proxy_libEGL")
            || path.contains("libndk_translation_proxy_libvulkan")
    }

    fn is_app_native_lib(path: &str) -> bool {
        if !path.ends_with(".so") || path.contains("droidfacker") {
            return false;
        }
        path.starts_with("/data/app/")
            || path.starts_with("/data/data/")
            || path.starts_with("/data/user/")
            || path.contains("libndk_translation_proxy_libGLES")
            || path.contains("libndk_translation_proxy_libEGL")
            || path.contains("libndk_translation_proxy_libvulkan")
    }

    unsafe extern "C" fn hooked_vk_get_physical_device_properties(
        physical_device: *mut c_void,
        props: *mut VkPhysicalDevicePropertiesHeader,
    ) {
        let orig_ptr = ORIG_VK_GET_PROPS.load(Ordering::Acquire);
        if !orig_ptr.is_null() {
            let orig: unsafe extern "C" fn(*mut c_void, *mut VkPhysicalDevicePropertiesHeader) =
                std::mem::transmute(orig_ptr);
            orig(physical_device, props);
        }
        if !props.is_null() {
            if let Some(state) = GPU_STATE.get() {
                rewrite_vk_properties_header(&mut *props, state);
            }
        }
    }

    unsafe extern "C" fn hooked_vk_get_physical_device_properties2(
        physical_device: *mut c_void,
        props2: *mut VkPhysicalDeviceProperties2Header,
    ) {
        let orig_ptr = ORIG_VK_GET_PROPS2.load(Ordering::Acquire);
        if !orig_ptr.is_null() {
            let orig: unsafe extern "C" fn(*mut c_void, *mut VkPhysicalDeviceProperties2Header) =
                std::mem::transmute(orig_ptr);
            orig(physical_device, props2);
        }
        if !props2.is_null() {
            if let Some(state) = GPU_STATE.get() {
                rewrite_vk_properties_header(&mut (*props2).properties, state);
            }
        }
    }

    unsafe extern "C" fn hooked_vk_get_instance_proc_addr(
        instance: *mut c_void,
        p_name: *const c_char,
    ) -> *mut c_void {
        let orig_ptr = ORIG_VK_GIPA.load(Ordering::Acquire);
        if orig_ptr.is_null() {
            return ptr::null_mut();
        }
        let orig: unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void =
            std::mem::transmute(orig_ptr);
        let resolved = orig(instance, p_name);
        if resolved.is_null() || p_name.is_null() {
            return resolved;
        }
        if let Ok(sym) = CStr::from_ptr(p_name).to_str() {
            match sym {
                "vkGetPhysicalDeviceProperties" => {
                    let _ = ORIG_VK_GET_PROPS.compare_exchange(
                        ptr::null_mut(),
                        resolved,
                        Ordering::Release,
                        Ordering::Relaxed,
                    );
                    return hooked_vk_get_physical_device_properties as *mut c_void;
                }
                "vkGetPhysicalDeviceProperties2" | "vkGetPhysicalDeviceProperties2KHR" => {
                    let _ = ORIG_VK_GET_PROPS2.compare_exchange(
                        ptr::null_mut(),
                        resolved,
                        Ordering::Release,
                        Ordering::Relaxed,
                    );
                    return hooked_vk_get_physical_device_properties2 as *mut c_void;
                }
                _ => {}
            }
        }
        resolved
    }

    unsafe extern "C" fn hooked_gl_get_string(name: u32) -> *const c_char {
        if let Some(state) = GPU_STATE.get() {
            if let Some(spoofed) = select_gles_override(name, state) {
                return spoofed.as_ptr();
            }
        }
        let orig_ptr = ORIG_GL_GET_STRING.load(Ordering::Acquire);
        if !orig_ptr.is_null() {
            let orig: unsafe extern "C" fn(u32) -> *const c_char = std::mem::transmute(orig_ptr);
            return orig(name);
        }
        ptr::null()
    }

    unsafe extern "C" fn hooked_egl_get_proc_address(procname: *const c_char) -> *mut c_void {
        let orig_ptr = ORIG_EGL_GET_PROC.load(Ordering::Acquire);
        if orig_ptr.is_null() {
            return ptr::null_mut();
        }
        let orig: unsafe extern "C" fn(*const c_char) -> *mut c_void =
            std::mem::transmute(orig_ptr);
        let resolved = orig(procname);
        if resolved.is_null() || procname.is_null() {
            return resolved;
        }
        if let Ok("glGetString") = CStr::from_ptr(procname).to_str() {
            let _ = ORIG_GL_GET_STRING.compare_exchange(
                ptr::null_mut(),
                resolved,
                Ordering::Release,
                Ordering::Relaxed,
            );
            return hooked_gl_get_string as *mut c_void;
        }
        resolved
    }

    unsafe extern "C" fn hooked_app_dlsym(
        handle: *mut c_void,
        symbol: *const c_char,
    ) -> *mut c_void {
        let loader_dlsym = LOADER_DLSYM.load(Ordering::Acquire);
        let caller = APP_CALLER_ADDR.load(Ordering::Acquire);
        let orig_ptr = ORIG_APP_DLSYM.load(Ordering::Acquire);
        let resolved = if !loader_dlsym.is_null() && !caller.is_null() {
            let f: unsafe extern "C" fn(*mut c_void, *const c_char, *const c_void) -> *mut c_void =
                std::mem::transmute(loader_dlsym);
            f(handle, symbol, caller)
        } else if !orig_ptr.is_null() {
            let orig: unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void =
                std::mem::transmute(orig_ptr);
            orig(handle, symbol)
        } else {
            libc::dlsym(handle, symbol)
        };
        if resolved.is_null() || symbol.is_null() {
            return resolved;
        }
        if let Ok(sym) = CStr::from_ptr(symbol).to_str() {
            match sym {
                "vkGetPhysicalDeviceProperties" => {
                    let _ = ORIG_VK_GET_PROPS.compare_exchange(
                        ptr::null_mut(),
                        resolved,
                        Ordering::Release,
                        Ordering::Relaxed,
                    );
                    return hooked_vk_get_physical_device_properties as *mut c_void;
                }
                "vkGetPhysicalDeviceProperties2" | "vkGetPhysicalDeviceProperties2KHR" => {
                    let _ = ORIG_VK_GET_PROPS2.compare_exchange(
                        ptr::null_mut(),
                        resolved,
                        Ordering::Release,
                        Ordering::Relaxed,
                    );
                    return hooked_vk_get_physical_device_properties2 as *mut c_void;
                }
                "vkGetInstanceProcAddr" => {
                    let _ = ORIG_VK_GIPA.compare_exchange(
                        ptr::null_mut(),
                        resolved,
                        Ordering::Release,
                        Ordering::Relaxed,
                    );
                    return hooked_vk_get_instance_proc_addr as *mut c_void;
                }
                "glGetString" => {
                    let _ = ORIG_GL_GET_STRING.compare_exchange(
                        ptr::null_mut(),
                        resolved,
                        Ordering::Release,
                        Ordering::Relaxed,
                    );
                    return hooked_gl_get_string as *mut c_void;
                }
                "eglGetProcAddress" => {
                    let _ = ORIG_EGL_GET_PROC.compare_exchange(
                        ptr::null_mut(),
                        resolved,
                        Ordering::Release,
                        Ordering::Relaxed,
                    );
                    return hooked_egl_get_proc_address as *mut c_void;
                }
                _ => {}
            }
        }
        resolved
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::offset_of;

    #[test]
    fn vulkan_struct_offsets_match_64bit_c_abi() {
        assert_eq!(offset_of!(VkPhysicalDevicePropertiesHeader, api_version), 0);
        assert_eq!(offset_of!(VkPhysicalDevicePropertiesHeader, driver_version), 4);
        assert_eq!(offset_of!(VkPhysicalDevicePropertiesHeader, vendor_id), 8);
        assert_eq!(offset_of!(VkPhysicalDevicePropertiesHeader, device_id), 12);
        assert_eq!(offset_of!(VkPhysicalDevicePropertiesHeader, device_type), 16);
        assert_eq!(offset_of!(VkPhysicalDevicePropertiesHeader, device_name), 20);

        if cfg!(target_pointer_width = "64") {
            assert_eq!(offset_of!(VkPhysicalDeviceProperties2Header, s_type), 0);
            assert_eq!(offset_of!(VkPhysicalDeviceProperties2Header, p_next), 8);
            assert_eq!(offset_of!(VkPhysicalDeviceProperties2Header, properties), 16);
        }
    }

    #[test]
    fn rewrites_swiftshader_cpu_vulkan_to_mali_integrated_gpu() {
        let policy = ZygiskPolicy {
            vulkan_vendor_id: Some(0x13B5),
            vulkan_device_id: Some(0x9091_0000),
            vulkan_device_type: Some(VK_PHYSICAL_DEVICE_TYPE_INTEGRATED_GPU),
            vulkan_device_name: Some("Mali-G710".into()),
            gles_vendor: Some("ARM".into()),
            gles_renderer: Some("Mali-G710".into()),
            ..Default::default()
        };
        let state = GpuSpoofState::from_policy(&policy);

        let mut props = VkPhysicalDevicePropertiesHeader {
            api_version: 0x0040_3000,
            driver_version: 1,
            vendor_id: 0x1AE0, // Google SwiftShader
            device_id: 0xC0DE,
            device_type: 4, // VK_PHYSICAL_DEVICE_TYPE_CPU
            device_name: [0; 256],
        };
        copy_cstr_truncated(&mut props.device_name, "SwiftShader Device (LLVM 10.0.0)");

        rewrite_vk_properties_header(&mut props, &state);
        assert_eq!(props.vendor_id, 0x13B5);
        assert_eq!(props.device_id, 0x9091_0000);
        assert_eq!(props.device_type, VK_PHYSICAL_DEVICE_TYPE_INTEGRATED_GPU);
        let end = props.device_name.iter().position(|&b| b == 0).unwrap();
        assert_eq!(&props.device_name[..end], b"Mali-G710");

        assert_eq!(
            select_gles_override(GL_VENDOR, &state).unwrap().to_str().unwrap(),
            "ARM"
        );
        assert_eq!(
            select_gles_override(GL_RENDERER, &state).unwrap().to_str().unwrap(),
            "Mali-G710"
        );
        assert!(select_gles_override(GL_VERSION, &state).is_none());
    }
}
