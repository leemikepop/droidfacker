# Phase 1 Live AVD Verification Notes (API 36.0 x86_64)

Date: 2026-12-04  
Target: Throwaway `system-images;android-36;google_apis_playstore;x86_64` AVD (`6.6.66-android15-8-gb66429556fb8-ab13070261`), rooted with `avd-kernelsu-x86_64` `kernelsu-next-susfs-v3.4.2-110-g2eed7e95` (`susfs_guard_lkm_avd` SUSFS v2.3.0), no Zygisk loader installed yet.  
Module tested: `dist/droidfacker-v0.1.0.zip` (`fix/phase1-avd-findings`, profile auto-selected: `pixel7-api36`, `abi_mode = hybrid`).

---

## 1. Execution Results

- **`post-fs-data` (`apply-boot`)**:
  - Auto-detected `live_sdk = 36` → selected `pixel7-api36`.
  - Rebuilt 8 property context areas (`bootloader_prop`, `build_odm_prop`, `build_prop`, `build_vendor_prop`,
    `default_prop`, `fingerprint_prop`, `soc_prop`, `userdebug_or_eng_prop`): **70 properties set, 0 skipped**.
  - Patched and bind-mounted `/system/build.prop` (`12 keys updated, 0 appended`, `selinux_labeled: true`,
    `bind_mounted: true`, RO ext4 mount with `u:object_r:system_file:s0`).
  - Wrote `/data/adb/droidfacker/runtime/zygisk.json`.
  - Note: Alphabetically, `droidfacker/post-fs-data.sh` executes **before** `susfs_guard_lkm_avd/post-fs-data.sh`,
    so `susfs.loaded` was `false` at `post-fs-data` and `true` (`v2.3.0`) by `service`.
- **`service` (`apply-late`, `abi_mode = hybrid`)**:
  - Rebuilt 4 context areas (`build_prop`, `build_vendor_prop`, `dalvik_config_prop`, `default_prop`):
    **11 properties set, 3 deleted** (`ro.dalvik.vm.isa.arm`, `ro.dalvik.vm.isa.arm64`,
    `ro.enable.native.bridge.exec`), **0 skipped**.
  - Verified that deleting native-bridge properties after zygote boot does **not** break `libndk_translation.so`:
    `droidtells` `armOnly` launched and completed normally (`collection_ms: 1351`).
- **Forensic self-audit (`droidfackerd audit`)**:
  - **`audited 353 property area(s): 353 clean, 0 failed`** across the entire live `/dev/__properties__` tree
    (validates magic/version, `header.serial == 0`, zeroed dirty backup, `ro.*` counter == 0, `ro.*` zero-padded
    tails, zero holes, zero empty leaves, BST ordering, and AOSP `property_info` routing consistency).

---

## 2. Before vs After (`droidtells` M1 + ADT Offline)

| Metric | Stock API 36.0 (`universal`) | After `droidfacker` (`universal`) | Stock API 36.0 (`armOnly`) | After `droidfacker` (`armOnly`) |
| :--- | :--- | :--- | :--- | :--- |
| `Build.*` identity | `sdk_gphone64_x86_64` / `emu64xa` | `Pixel 7` / `panther` (`BP2A.250605.031.A2`) | `sdk_gphone64_x86_64` / `emu64xa` | `Pixel 7` / `panther` (`BP2A.250605.031.A2`) |
| `prop.ro.product.first_api_level` / `ro.vendor.api_level` | `36` / `202504` | `33` / `33` | `36` / `202504` | `33` / `33` |
| `/system/build.prop` synced | No | Yes (12 keys updated, RO bind-mount) | No | Yes |
| `native_bridge_props` finding | Fired | **Eliminated** | Fired | **Eliminated** |
| `mixed_arm_x86_abis` finding | Fired | Fired (Java `Build.SUPPORTED_ABIS` cached in zygote; native `ro.product.cpu.abilist=arm64-v8a`) | Fired | Fired (same) |
| `translator_mapped` finding | Fired (`libndk_translation.so`) | Fired (SUSFS `sus_map` not yet wired via supercall) | Fired | Fired (same) |
| `isa_kernel_mismatch` finding | N/A | N/A | Fired | Fired (no Zygisk loader installed yet) |
| `partition_fingerprint_mismatch` (M1) | None | 1.5 (known `droidtells` M1 FP on genuine `generic_system_google`; 0.0 under M2a) | None | 1.5 (same M1 FP) |
| **ADT offline** | `review` (4.0) | **`low_risk` (2.0)** | `review` (4.0) | **`low_risk` (2.0)** |

---

## 4. Phase 1.5 Live Verification (SUSFS v2.3.0 Supercalls + Zygisk-Next 1.5.3 + `df-zygisk`)

Date: 2026-12-04 (`feat/phase1.5-susfs-zygisk`)  
Stack: Throwaway API 36.0 `google_apis_playstore` x86_64 AVD + `kernelsu-next-susfs-v3.4.2-110-g2eed7e95`
(SUSFS v2.3.0 `GKI-LKM`) + `Zygisk-Next 1.5.3 (880-22a1bf5-release)` + `droidfacker-v0.1.0.zip`.

### Verified Component Outcomes
- **SUSFS v2.3.0 native Rust supercalls (`df-vfs/src/susfs.rs`)**:
  - `CMD_SUSFS_SET_UNAME` (`6.1.162-android14-11-g9dd05ae3a1de-ab16261587`, `default`) → `err = 0`.
  - `CMD_SUSFS_HIDE_SUS_MNTS_FOR_NON_SU_PROCS(true)` → `err = 0`.
  - `CMD_SUSFS_ADD_SUS_MAP(/system/lib64/libndk_translation.so)` → `err = 0` (`native.maps.translators = []`
    in **both** `universal` and `armOnly`!).
  - Zero warnings in `service.log`.
- **`df-zygisk` (`zygisk/x86_64.so` + `zygisk/arm64-v8a.so` via Zygisk-Next 1.5.3)**:
  - Companion (`zn-zygisk-companion64 droidfacker`) streamed `/data/adb/droidfacker/runtime/zygisk.json` cleanly.
  - JNI alignment of `Build.SUPPORTED_ABIS` / `SUPPORTED_64_BIT_ABIS` / `SUPPORTED_32_BIT_ABIS` → `["arm64-v8a"]`,
    matching `prop.ro.product.cpu.abilist = "arm64-v8a"` (`mixed_arm_x86_abis` eliminated!).
  - In-process `dl_iterate_phdr` ELF64 GOT patcher (`crates/df-zygisk/src/elf_got.rs`) patched `uname` and
    `syscall` GOT slots inside `libndk_translation.so` even after SUSFS `add_sus_map` hid it from
    `/proc/self/maps` — **zero `libc.so` hooks**, **zero COW property areas**.
  - On `armOnly` (`instruction_set == "arm64"`): `native.uname.machine` became `"aarch64"` (`isa_kernel_mismatch`
    eliminated!); on `universal` (`instruction_set == "x86_64"`): `df-zygisk` unloaded via `DLCLOSE` after JNI
    ABI alignment, leaving `native.uname.machine = "x86_64"` matching `compiled_abi = "x86_64"`.
- **Forensic property audit (`droidfackerd audit`)**:
  - **`audited 353 property area(s): 353 clean, 0 failed`**.

### Phase 1.5 Final Scoreboard (`droidtells` M1 + ADT Offline)

| Target / Flavor | Stock API 36.0 AVD | Real Phones (Xiaomi 12 / Pixel 7) | **API 36.0 AVD + `droidfacker` Phase 1.5** |
| :--- | :--- | :--- | :--- |
| `universal` (`droidtells` M1) | `review`, 4.0 (`abi_translation=4.0`) | `likely_real`, 1.5 (`build_coherence=1.5`*) | **`likely_real`, 1.5 (`abi_translation=0.0`, `build_coherence=1.5`*)** |
| `universal` (ADT offline) | `review`, 4.0 | `low_risk`, 0 | **`low_risk`, 0** |
| `armOnly` (`droidtells` M1) | `likely_virtual`, 4.0 (`abi_translation=4.0`) | `likely_real`, 1.5 (`build_coherence=1.5`*) | **`likely_real`, 1.5 (`abi_translation=0.0`, `build_coherence=1.5`*)** |
| `armOnly` (ADT offline) | `review`, 4.0 | `low_risk`, 0 | **`low_risk`, 0** |

*\*`build_coherence=1.5` (`partition_fingerprint_mismatch`) is `droidtells` M1's documented false positive on
genuine `google/generic_system_google/generic` system images (fixed to `0.0` in `droidtells` M2a).*

### Key Engineering Lessons Recorded for Future Agents
1. **Never store or call Zygisk `ApiTable` after `postAppSpecialize` returns**: Zygisk-Next tears down
   `api_table` after specialization; attempting lazy `pltHookRegister` inside a later `android_dlopen_ext`
   hook causes SIGSEGV.
2. **Interaction between SUSFS `add_sus_map` and `/proc/self/maps`-based PLT hookers (`lsplt`)**: Once
   SUSFS hides `libndk_translation.so` from `/proc/self/maps`, `lsplt` cannot locate it. Walking loaded
   objects via `dl_iterate_phdr` (`elf_got.rs`) locates `libndk_translation.so` directly in linker memory and
   patches its GOT entries cleanly without touching `libc.so`.

