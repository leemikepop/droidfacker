//! Minimal in-process ELF64 GOT/PLT patcher using `dl_iterate_phdr`.
//!
//! Why this exists alongside Zygisk's `pltHookRegister`:
//! When SUSFS `CMD_SUSFS_ADD_SUS_MAP` hides `/system/lib64/libndk_translation.so` from
//! `/proc/self/maps`, `/proc/self/maps`-based PLT hookers (`lsplt`) can no longer see the
//! translator library. `dl_iterate_phdr` walks bionic linker's in-memory `soinfo` list directly
//! and lets us patch `libndk_translation.so`'s own GOT entries for `uname` / `syscall` without
//! touching `libc.so` or adding any executable mappings.

use std::ffi::{c_char, c_int, c_void, CStr};
use std::ptr;
use std::sync::Mutex;

static GOT_PATCH_LOCK: Mutex<()> = Mutex::new(());

const PT_LOAD: u32 = 1;
const PT_DYNAMIC: u32 = 2;
const PT_GNU_RELRO: u32 = 0x6474_e552;
const PF_X: u32 = 1;
const DT_NULL: i64 = 0;
const DT_PLTRELSZ: i64 = 2;
const DT_STRTAB: i64 = 5;
const DT_SYMTAB: i64 = 6;
const DT_RELA: i64 = 7;
const DT_RELASZ: i64 = 8;
const DT_JMPREL: i64 = 23;

#[cfg(target_arch = "x86_64")]
const R_GLOB_DAT: u32 = 6;
#[cfg(target_arch = "x86_64")]
const R_JUMP_SLOT: u32 = 7;

#[cfg(target_arch = "aarch64")]
const R_GLOB_DAT: u32 = 1025;
#[cfg(target_arch = "aarch64")]
const R_JUMP_SLOT: u32 = 1026;

#[repr(C)]
struct Elf64Dyn {
    d_tag: i64,
    d_val: u64,
}

#[repr(C)]
struct Elf64Sym {
    st_name: u32,
    st_info: u8,
    st_other: u8,
    st_shndx: u16,
    st_value: u64,
    st_size: u64,
}

#[repr(C)]
struct Elf64Rela {
    r_offset: u64,
    r_info: u64,
    r_addend: i64,
}

pub struct GotPatchTarget {
    pub symbol: &'static str,
    pub replacement: *mut c_void,
    pub original_out: &'static std::sync::atomic::AtomicPtr<c_void>,
}

struct IterCtx<'a> {
    lib_predicate: fn(&str) -> bool,
    targets: &'a [GotPatchTarget],
    patched_count: usize,
}

/// Returns an address inside the executable segment of the first loaded library matching
/// `lib_predicate`, suitable as `caller_addr` for Bionic's `__loader_dlopen` /
/// `__loader_android_dlopen_ext` / `__loader_dlsym` namespace checks.
pub unsafe fn find_lib_exec_addr(lib_predicate: fn(&str) -> bool) -> *const c_void {
    struct FindCtx {
        lib_predicate: fn(&str) -> bool,
        found: *const c_void,
    }
    unsafe extern "C" fn find_cb(
        info: *mut libc::dl_phdr_info,
        _size: libc::size_t,
        data: *mut c_void,
    ) -> c_int {
        if info.is_null() || data.is_null() {
            return 0;
        }
        let ctx = &mut *data.cast::<FindCtx>();
        let name_ptr = (*info).dlpi_name;
        if name_ptr.is_null() {
            return 0;
        }
        let name = CStr::from_ptr(name_ptr).to_string_lossy();
        if !(ctx.lib_predicate)(&name) {
            return 0;
        }
        let base = (*info).dlpi_addr as usize;
        let phdr = (*info).dlpi_phdr;
        let phnum = (*info).dlpi_phnum as usize;
        if !phdr.is_null() {
            for i in 0..phnum {
                let ph = &*phdr.add(i);
                if ph.p_type == PT_LOAD && (ph.p_flags & PF_X) != 0 {
                    ctx.found = (base + ph.p_vaddr as usize) as *const c_void;
                    return 1;
                }
            }
        }
        ctx.found = base as *const c_void;
        1
    }
    let mut ctx = FindCtx {
        lib_predicate,
        found: ptr::null(),
    };
    libc::dl_iterate_phdr(Some(find_cb), (&mut ctx as *mut FindCtx).cast::<c_void>());
    ctx.found
}

/// Patches GOT/PLT slots matching `targets` in every loaded shared object matching `lib_predicate`.
pub unsafe fn patch_loaded_libs(
    lib_predicate: fn(&str) -> bool,
    targets: &[GotPatchTarget],
) -> usize {
    let _guard = GOT_PATCH_LOCK.lock().ok();
    let mut ctx = IterCtx {
        lib_predicate,
        targets,
        patched_count: 0,
    };
    libc::dl_iterate_phdr(
        Some(iter_cb),
        (&mut ctx as *mut IterCtx<'_>).cast::<c_void>(),
    );
    ctx.patched_count
}

unsafe extern "C" fn iter_cb(
    info: *mut libc::dl_phdr_info,
    _size: libc::size_t,
    data: *mut c_void,
) -> c_int {
    if info.is_null() || data.is_null() {
        return 0;
    }
    let ctx = &mut *data.cast::<IterCtx<'_>>();
    let name_ptr = (*info).dlpi_name;
    if name_ptr.is_null() {
        return 0;
    }
    let name = CStr::from_ptr(name_ptr).to_string_lossy();
    if !(ctx.lib_predicate)(&name) {
        return 0;
    }

    let base = (*info).dlpi_addr as usize;
    let phdr = (*info).dlpi_phdr;
    let phnum = (*info).dlpi_phnum as usize;
    if phdr.is_null() || phnum == 0 {
        return 0;
    }

    let mut dyn_ptr: *const Elf64Dyn = ptr::null();
    let mut relro_start: usize = 0;
    let mut relro_end: usize = 0;
    for i in 0..phnum {
        let ph = &*phdr.add(i);
        if ph.p_type == PT_DYNAMIC {
            dyn_ptr = (base + ph.p_vaddr as usize) as *const Elf64Dyn;
        } else if ph.p_type == PT_GNU_RELRO && ph.p_memsz > 0 {
            relro_start = base + ph.p_vaddr as usize;
            relro_end = relro_start.saturating_add(ph.p_memsz as usize);
        }
    }
    if dyn_ptr.is_null() {
        return 0;
    }

    let mut strtab: usize = 0;
    let mut symtab: usize = 0;
    let mut jmprel: usize = 0;
    let mut pltrelsz: usize = 0;
    let mut rela: usize = 0;
    let mut relasz: usize = 0;

    let mut cur = dyn_ptr;
    loop {
        let tag = (*cur).d_tag;
        let val = (*cur).d_val as usize;
        match tag {
            DT_NULL => break,
            DT_STRTAB => strtab = resolve_addr(base, val),
            DT_SYMTAB => symtab = resolve_addr(base, val),
            DT_JMPREL => jmprel = resolve_addr(base, val),
            DT_PLTRELSZ => pltrelsz = val,
            DT_RELA => rela = resolve_addr(base, val),
            DT_RELASZ => relasz = val,
            _ => {}
        }
        cur = cur.add(1);
    }

    if strtab == 0 || symtab == 0 {
        return 0;
    }

    if jmprel != 0 && pltrelsz > 0 {
        ctx.patched_count += patch_rela_table(
            base,
            strtab,
            symtab,
            jmprel,
            pltrelsz,
            relro_start,
            relro_end,
            ctx.targets,
        );
    }
    if rela != 0 && relasz > 0 {
        ctx.patched_count += patch_rela_table(
            base,
            strtab,
            symtab,
            rela,
            relasz,
            relro_start,
            relro_end,
            ctx.targets,
        );
    }
    0
}

#[inline]
fn resolve_addr(base: usize, val: usize) -> usize {
    if val == 0 {
        0
    } else if val < base {
        base + val
    } else {
        val
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn patch_rela_table(
    base: usize,
    strtab: usize,
    symtab: usize,
    table_addr: usize,
    table_bytes: usize,
    relro_start: usize,
    relro_end: usize,
    targets: &[GotPatchTarget],
) -> usize {
    let entry_size = std::mem::size_of::<Elf64Rela>();
    let count = table_bytes / entry_size;
    let entries = table_addr as *const Elf64Rela;
    let syms = symtab as *const Elf64Sym;
    let page_size = libc::sysconf(libc::_SC_PAGESIZE).max(4096) as usize;
    let mut patched = 0usize;

    for i in 0..count {
        let rel = &*entries.add(i);
        let r_type = (rel.r_info & 0xffff_ffff) as u32;
        if r_type != R_JUMP_SLOT && r_type != R_GLOB_DAT {
            continue;
        }
        let sym_idx = (rel.r_info >> 32) as usize;
        if sym_idx == 0 {
            continue;
        }
        let sym = &*syms.add(sym_idx);
        let sym_name_ptr = (strtab + sym.st_name as usize) as *const c_char;
        let sym_name = CStr::from_ptr(sym_name_ptr).to_string_lossy();

        for target in targets {
            if sym_name == target.symbol {
                let slot_addr = base + rel.r_offset as usize;
                let slot = slot_addr as *mut *mut c_void;
                let page_start = slot_addr & !(page_size - 1);
                let page_end = page_start + page_size;
                // Only re-protect as read-only if the ENTIRE page lies inside PT_GNU_RELRO;
                // otherwise the page may share writable .data/.bss globals.
                let full_page_relro = relro_end > relro_start
                    && page_start >= relro_start
                    && page_end <= relro_end;

                if libc::mprotect(
                    page_start as *mut c_void,
                    page_size,
                    libc::PROT_READ | libc::PROT_WRITE,
                ) == 0
                {
                    let old = ptr::read_volatile(slot);
                    if old != target.replacement {
                        let _ = target.original_out.compare_exchange(
                            ptr::null_mut(),
                            old,
                            std::sync::atomic::Ordering::Release,
                            std::sync::atomic::Ordering::Relaxed,
                        );
                        ptr::write_volatile(slot, target.replacement);
                        patched += 1;
                    }
                    if full_page_relro {
                        let _ =
                            libc::mprotect(page_start as *mut c_void, page_size, libc::PROT_READ);
                    }
                }
            }
        }
    }
    patched
}
