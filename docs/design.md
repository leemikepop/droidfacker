# droidfacker — Architecture & Design Specification

Date: 2026-12-04 · Status: Phase 1 Design

## 1. Objective & Scope

`droidfacker` is a pure on-device **KernelSU / Magisk root module** written in **Rust** (Cargo workspace, cross-compiled for both `aarch64-linux-android` and `x86_64-linux-android` with 16 KB ELF page alignment) that makes Android Virtual Devices (AVDs) present a coherent, forensically clean real-device environment to counter `droidtells`.

### Core Constraints
1. **Pure on-device**: No host-side emulator launcher wrapper or console scripts required. Everything executes inside the Android guest via KernelSU/Magisk module hooks (`post-fs-data`, `service`, and optional Zygisk).
2. **Dual-architecture (`arm64-v8a` + `x86_64`)**: First-class support for both arm64 AVDs and x86_64 AVDs (including `avd-kernelsu-x86_64` with `KernelSU`, `KernelSU-Next`, and `kernelsu-next-susfs`).
3. **16 KB page-size safe**: Every executable and shared library links with `-Wl,-z,max-page-size=16384` so API 35/36.0 `_ps16k` and API 37.1/37.2 images boot and execute cleanly.
4. **CLI + TOML first, WebUI-ready**: Single daemon/CLI binary (`droidfackerd`) speaking versioned JSON contracts so a WebUI can later plug in without changing backend logic.
5. **No keybox / attestation forgery**: Out of scope (matches `droidtells`'s non-goals).

---

## 2. Lessons Extracted from Reference Projects

| Project | What We Extract | What We Deliberately Avoid (and Why) |
| :--- | :--- | :--- |
| **`Enginex0/resetprop-rs`** | Pure Rust direct manipulation of Bionic `/dev/__properties__/` (no Magisk/bionic dependency), dual-arch (`aarch64` + `x86_64`), Android 14+ `appcompat_override/` dual-write. | Leaving `ro.*` counter = 2 or dirty/non-zero value tails, leaving arena holes after delete, or `--nuke` substituting names that fail `property_info` libc routing — all caught by `droidtells` `spoof_traces` (`ro_pristine_serial`, `ro_pristine_padding`, `prop_area_layout`, `prop_routing_consistency`). |
| **`Pixel-Props/sensitive-props`** | Early-boot `post-fs-data` execution timing (strictly before `zygote` starts), comprehensive boot-state & build-property coverage (`ro.boot.*`, `ro.build.*`, `ro.debuggable`, `ro.secure`). | Only spoofing partial `ro.build.*` without full partition coherence or `/system/build.prop` synchronization (caught by `build_coherence v2` and `system_buildprop_vs_runtime`). |
| **`Seyud/device_faker`** | Clean TOML profile/template model (`config.toml`), per-package targeting for runtime hooks, Rust Zygisk integration (`zygisk-api-rs` pattern). | **COW (Copy-on-Write) process-private property areas** and **JNI writes to `android.os.Build`** — `droidtells` catches COW immediately via `prop_read_paths_agree` (raw `mmap` ≠ libc/Java) and `prop_pointer_provenance` (`prop_info*` outside shared RO `/dev/__properties__` mapping + anonymous `PROP` magic mapping). Also its releases are arm64-only. |
| **`eltavine/Duck-ToolBox`** | Cargo workspace of single-purpose crates compiled into one JSON CLI binary (`duckd` → `droidfackerd`), strict contract separation between core engine and future WebUI. | Heavy unrelated subsystems (RKP/TrickyStore/chroot) not needed for AVD identity & environment spoofing. |

---

## 3. Threat Model: `droidtells` (M1 + M2a + Planned M2b/M2c)

### Phase 1 Targets (`identity` + `virtual` core)

#### A. `build_coherence` (v1 + M2a v2)
`droidtells` checks:
1. `fingerprint_unparseable` / `fingerprint_incoherent`: `Build.FINGERPRINT` (`brand/product/device:release/id/incremental:type/tags`) must match `Build.BRAND`, `PRODUCT`, `DEVICE`, `RELEASE`, `ID`, `INCREMENTAL`, `TYPE`, `TAGS`.
2. `release_sdk_mismatch`: Fingerprint's `release` must map to live `Build.VERSION.SDK_INT` (e.g., `15 -> 35`, `16 -> 36`, `17 -> 37`).
3. `first_api_after_sdk`: `ro.product.first_api_level <= SDK_INT`, and `ro.vendor.api_level` must remain coherent with `ro.product.first_api_level` / `ro.board.api_level` (never `vendor_api_level > first_api_level` when vendor is frozen).
4. `partition_identity_mismatch`: Claimed device must match `ro.{vendor,odm,vendor_dlkm}.build.fingerprint` device (or `ro.product.{vendor,odm}.device` with matching brand).
5. `partition_build_mismatch`: `ro.{system,system_ext,product}.build.fingerprint` release must match claimed release, and their build ID must match when claimed ID is AOSP-format.
6. `vendor_build_newer_than_system`: No vendor/odm/dlkm release or `ro.vendor.build.version.release` may exceed claimed release (older GRF vendor is valid).
7. `partition_props_incoherent`: `ro.{system,system_ext,product}.build.id` must equal claimed AOSP build ID.

**`droidfacker` Countermeasure (`df-profile`)**:
- Profiles declare a full real-device identity (main build, system/system_ext/product/vendor/odm/dlkm partition fingerprints & IDs, board/vendor/first API levels, SoC fields, boot state).
- Before applying, `df-profile` checks the profile against the live AVD `ro.build.version.sdk` and runs the **exact `build_coherence v2` rule set** as a pre-flight gate. If a profile targets Android 15 (SDK 35) on an API 36 AVD, `df-profile` refuses unless `--adapt-sdk` is explicitly requested (or selects an API-matched profile automatically via `auto_select_by_sdk`).

#### B. `spoof_traces` (M2 Planned — 7 Forensic Checks)
1. **`prop_read_paths_agree`**: Java `Build.*` == native `__system_property_find`/`read_callback` == fresh raw `mmap` of `/dev/__properties__/<context>` == `getprop`.
   - *Countermeasure*: Modify real `/dev/__properties__/` files globally in **`post-fs-data`** before `zygote` starts. Zero Java/JNI overrides, zero COW copies.
2. **`prop_pointer_provenance`**: `prop_info*` returned by libc lies inside a shared RO mapping of `/dev/__properties__/<context>`, and no anonymous mapping starts with magic `0x504f5250`.
   - *Countermeasure*: Real shared mappings remain untouched; no anonymous `prop_area` copies exist.
3. **`ro_pristine_serial` & `ro_pristine_padding`**: Every `ro.*` has update counter `0` (`(serial & 0x00ff_ffff) == 0` for short, `0x0001_0000` for long) and zero-filled `value[len..92]`; `appcompat_override/` matches.
   - *Countermeasure*: `df-prop` writes every `ro.*` with counter `0`, explicitly zeroes all padding bytes `value[len..92]`, and mirrors every mutation to `/dev/__properties__/appcompat_override/<context>` if present.
4. **`prop_area_layout`**: Zero unreachable gaps below `bytes_used`, zero empty trie leaves, per-context `prop_area.serial == 0`, zeroed 92-byte `dirty_backup_area` in `ro.*`-only areas.
   - *Countermeasure*: **Full in-place arena compaction/rebuild** (`PropArea::rebuild`): parse every live `(name, value, serial, is_ro)` entry from the context area, apply all `set`/`delete` mutations in memory, reconstruct a freshly packed Bionic `prop_area` buffer from offset `112` (20B root `prop_bt` + 92B zeroed `dirty_backup_area`), inserting nodes in valid BST order (`len`, then `memcmp`), with `bytes_used` tightly fitted and `prop_area.serial = 0`, then atomically write back / overwrite in-place while no app processes exist (`post-fs-data`).
5. **`prop_routing_consistency`**: Every property stored in a context area must be routed to that exact same context area by `/dev/__properties__/property_info`, and trie BST invariants must hold.
   - *Countermeasure*: `df-prop` parses `/dev/__properties__/property_info` (Bionic `PropertyInfoArea` binary trie) to route every `set` to its exact authoritative context file, never inserts bogus/unroutable names (unlike `--nuke`), and validates BST invariants before writing.
6. **`libc_prop_hook_bytes`**: Prologue bytes of `__system_property_*` match `libc.so` on disk.
   - *Countermeasure*: `droidfacker` **never hooks `libc.so` property APIs**.
7. **`system_buildprop_vs_runtime`**: `ro.system.build.*` / `ro.product.system.*` match `/system/build.prop` on disk.
   - *Countermeasure*: `df-vfs` reads `/system/build.prop`, rewrites matching keys to match the applied profile, writes the patched file into `/data/adb/droidfacker/runtime/system.build.prop` with `0600`/`0644` and `u:object_r:system_file:s0`, bind-mounts it onto `/system/build.prop` during `post-fs-data`, and hides the mount via SUSFS `add_sus_mount` when available.

#### C. `abi_translation` (M1 + M2 — arm64-v8a vs x86_64)
`droidtells` checks:
- `mixed_arm_x86_abis`: `Build.SUPPORTED_ABIS` ∪ `ro.product.cpu.abilist` mixing `arm*` and `x86*`.
- `native_bridge_props`: `ro.dalvik.vm.isa.arm`, `ro.dalvik.vm.isa.arm64`, `ro.enable.native.bridge.exec`, `ro.dalvik.vm.native.bridge`.
- `translator_mapped`: `libndk_translation.so`, `libhoudini.so`, `libnb.so` in `/proc/self/maps`.
- `isa_kernel_mismatch`: `native.compiled_abi` (`arm64-v8a` on `armOnly`) vs `uname().machine` (`x86_64`), plus `AT_HWCAP`.

**Strategy by Architecture**:
1. **On `arm64-v8a` AVDs**:
   - Native `aarch64` kernel and `arm64-v8a` userland: zero native bridge, zero translator library, `compiled_abi == uname.machine` natively!
   - `droidfacker` only needs to normalize `ro.product.cpu.abilist*` to match the real arm64 phone (e.g. `arm64-v8a,armeabi-v7a,armeabi` or `arm64-v8a`) and spoof `uname.release` via SUSFS if desired.
2. **On `x86_64` AVDs (with `libndk_translation.so`)**:
   - **Challenge**: Deleting `ro.dalvik.vm.native.bridge` / `ro.enable.native.bridge.exec` or stripping `x86_64` from `ro.product.cpu.abilist` *before* `zygote` starts can break native-bridge initialization or system apps!
   - **Layered countermeasure (configurable `abi_mode`)**:
     - `abi_mode = "off"`: Do not touch ABI/native-bridge props (safe baseline).
     - `abi_mode = "hybrid"` (default on x86_64):
       1. **Kernel / SUSFS (`df-vfs`)**: Set realistic GKI `uname.release` via SUSFS; add `/system/lib64/libndk_translation.so` and `/system/lib/libndk_translation.so` to SUSFS `sus_map` (hides file-backed maps from `/proc/self/maps` without unmapping!).
       2. **Post-zygote / `service` timing test (`df-prop`)**: After `zygote` and `system_server` have loaded `libndk_translation.so` (`sys.boot_completed=1` or late `service`), evaluate resetting `ro.dalvik.vm.isa.*`, `ro.dalvik.vm.native.bridge`, `ro.enable.native.bridge.exec`, and `ro.product.cpu.abilist*` in `/dev/__properties__/` cleanly via `df-prop` compaction (so newly spawned apps still execute via zygote's already-initialized native bridge, while seeing clean `arm64-v8a` properties across native/raw/getprop!). *Note: `Build.SUPPORTED_ABIS` is cached in `zygote`'s static `Build` class at pre-fork, so `df-zygisk` keeps Java `Build.SUPPORTED_ABIS` aligned with `ro.product.cpu.abilist` ONLY if `post-fs-data` ABI override isn't safe — to be empirically verified on API 36.0 AVD!*
       3. **Zygisk runtime (`df-zygisk`)**: For target packages, intercept `uname()` (when running an `arm64-v8a` translated process, report `machine = "aarch64"` so `isa_kernel_mismatch` disappears!) and filter `libndk_translation.so` from `/proc/self/maps` open/read if SUSFS `sus_map` is unavailable. *Strictly does NOT hook `libc` property functions.*

---

### Phase 2 Targets (`gpu`, `sensors`, `hardware_specs` — Pure On-Device)

| Family | On-Device Mechanism |
| :--- | :--- |
| **`gpu`** | Zygisk / Vulkan layer (`libVkLayer_droidfacker.so` or `vkGetPhysicalDeviceProperties` PLT hook on `libvulkan.so` + EGL/GLES `glGetString` hook) reporting `VK_PHYSICAL_DEVICE_TYPE_INTEGRATED_GPU` (`1`) and the profile's SoC `vendorID` (`0x5143` Qualcomm / `0x13B5` ARM Mali) + realistic `deviceName` and GLES renderer/vendor strings. |
| **`sensors`** | Zygisk hook on `ASensorEventQueue_getEvents` / `SensorEventQueue::read` (or binder/SensorManager Java callback) injecting realistic MEMS thermal noise (Gaussian micro-jitter matching real phone Welford variance) and natural timestamp jitter around 200+ samples, plus filtering emulator-specific sensor names (`Goldfish*`) and aligning feature flags. |
| **`hardware_specs`** | Bind-mounted synthetic `/proc/meminfo` (matching profile RAM), `/proc/cpuinfo` (matching profile SoC cores/features/BogoMIPS without `hypervisor`), sysfs `cpufreq` (`cpuinfo_max_freq` / `scaling_max_freq`) bind-mounts or Zygisk openat redirect, `ro.soc.model`/`ro.soc.manufacturer` props, plus display metrics (`wm size`/`wm density` or `DisplayMetrics`) and `CameraManager` consistency. |

---

## 4. Cargo Workspace Layout

```text
droidfacker/
  Cargo.toml                 # Workspace root
  .cargo/config.toml         # Cross-compile linkers & 16 KB page alignment flags
  docs/
    design.md                # This specification
  profiles/
    pixel7-api37.toml        # Reference profile (Android 17 / SDK 37, from droidtells Pixel 7 partitions)
    pixel7-api36.toml        # Reference profile (Android 16 / SDK 36, official Pixel 7 BP2A.250605.031.A2)
    xiaomi12-api35.toml      # Reference profile (Android 15 / SDK 35, from droidtells baseline-real Xiaomi 12)
  crates/
    df-profile/              # TOML schema, full-partition expansion, build_coherence v2 validator
    df-prop/                 # Pure Rust Bionic prop_area + property_info parser, pristine compactor, auditor
    df-vfs/                  # /system/build.prop sync + bind-mount + SUSFS adapter
    df-cli/                  # `droidfackerd` binary (apply-boot, apply-late, validate, audit, status, --json)
    df-zygisk/               # Dual-arch Zygisk v4 cdylib (uname, maps fallback; Phase 2: GPU/sensors/hw)
  module/
    module.prop
    customize.sh
    post-fs-data.sh
    service.sh
    config.toml              # Default runtime config copied to /data/adb/droidfacker/config.toml
  scripts/
    build.py                 # Builds arm64-v8a + x86_64 binaries & packs KernelSU/Magisk module zip
```

---

## 5. Pristine Property Area Invariants (`df-prop`)

Every context area modified by `df-prop` MUST satisfy all of the following invariants (verified by unit tests on synthetic binary arenas AND by `droidfackerd audit` on-device):

1. `header.magic == 0x504f5250` and `header.version == 0xfc6ed0ab`.
2. `header.serial == 0` (per-context header serial unchanged).
3. `dirty_backup_area` (`data[20..112]`) is all zero bytes in `ro.*`-only areas.
4. `bytes_used >= 112` and every byte in `data[112..bytes_used]` belongs to a reachable `prop_trie_node`, `prop_info`, or long-value string (zero holes / unreachable slack beyond 4-byte struct alignment).
5. `data[bytes_used..]` is all zero bytes.
6. Every `prop_trie_node` has either `prop != 0` or `children != 0` (no empty trie leaves), and sibling subtrees strictly satisfy Bionic's `cmp_prop_name` BST ordering (`namelen` ascending, then `memcmp` ascending).
7. Every `ro.*` `prop_info` has:
   - Short (`value.len() < 92`): `serial == ((value.len() as u32) << 24)` (counter == 0, dirty == 0, long == 0) and `value[value.len()..92]` all zero.
   - Long (`value.len() >= 92`): `serial == ((kLongLegacyError.len() as u32) << 24) | (1 << 16)` (counter == 0, dirty == 0, long == 1), `error_message` zero-padded to 56 bytes, `offset` pointing to a NUL-terminated string inside the arena, remaining union padding bytes `[60..92]` zeroed.
8. Every property name in the context area routes back to that exact context file via `/dev/__properties__/property_info`.
9. If `/dev/__properties__/appcompat_override/<context>` exists, it is rebuilt with the identical mutation set.

---

## 6. Verification Plan

1. **Host unit tests (`cargo test`)**:
   - `df-profile`: All `build_coherence v2` rules verified (coherent profiles pass; SDK mismatch, vendor-newer-than-system, partition identity mismatch, split build ID mismatch all fail validation).
   - `df-prop`: Round-trip binary tests on synthetic Bionic `prop_area` & `property_info` buffers (short props, long props >= 92B, delete + compact, BST order, zero holes, zero tail, counter == 0, `audit` catches intentionally corrupted areas).
2. **Cross-compilation**:
   - `aarch64-linux-android` and `x86_64-linux-android` release builds.
   - ELF verification: `PT_LOAD` `p_align >= 0x4000` (16 KB) on every produced binary and `.so`.
3. **Live AVD adversarial test against `droidtells`**:
   - Throwaway API 36.0 `google_apis_playstore` x86_64 AVD (via `avd-kernelsu-x86_64` `kernelsu-next-susfs` preview, `--out` ramdisk, never touching stock SDK ramdisk or maintainer AVDs).
   - Install `droidfacker` module zip, cold restart, run `droidfackerd audit`, then run both `droidtells` `universal` and `armOnly` flavors and score with `droidtells-score`!
