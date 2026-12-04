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

## 3. Concrete Next Improvements Identified

1. **Native Rust SUSFS supercall client in `df-vfs/src/susfs.rs`**:
   - `/data/adb/ksud susfs` only exposes `version`, `variant`, `support`, and `unload` — NOT `set_uname`,
     `add_sus_mount`, or `add_sus_map`.
   - Implement direct SUSFS kernel supercalls (`reboot(KSU_INSTALL_MAGIC1, ...)` / `prctl` interface used by
     `ksu_susfs` v2.3.0) natively in Rust for both `arm64-v8a` and `x86_64` so `uname.release`,
     `/system/build.prop` mount hiding, and `libndk_translation.so` `add_sus_map` apply directly.
2. **Eliminate `mixed_arm_x86_abis` on `x86_64` AVDs**:
   - Because `zygote` caches `Build.SUPPORTED_ABIS` at startup before `service.sh`, `hybrid` mode left Java
     `Build.SUPPORTED_ABIS = ["x86_64", "arm64-v8a"]` while native `ro.product.cpu.abilist` became `arm64-v8a`.
   - Test: (a) setting `ro.product.cpu.abilist*` at `post-fs-data` while delaying only `ro.dalvik.vm.*` to
     `service.sh`, or (b) updating `Build.SUPPORTED_ABIS` via `df-zygisk` once a Zygisk loader is installed.
3. **Test `df-zygisk` with a Zygisk loader (ReZygisk / ZygiskNext)** on the throwaway AVD to verify
   `isa_kernel_mismatch` (`armOnly`) drops to 0.
