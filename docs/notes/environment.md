# Development Environment & Device Baseline Notes

Measured and verified facts about the local dev host, sibling workspaces, AVD test platform, and real-device
baselines. Update this file whenever toolchains, AVD images, or device observations change so future agents
never have to re-probe from scratch.

> **Privacy rule**: Never put local absolute user paths (use `%LOCALAPPDATA%` / `$HOME`), ADB serials, IMEI,
> MAC addresses, Android IDs, or personal account info in this file.

---

## 1. Host Machine & Toolchains (Verified 2026-12-04)

- **OS**: Windows (PowerShell 5.1 default shell; Git Bash also available, set `MSYS_NO_PATHCONV=1` there).
- **Android SDK / NDK** (`%LOCALAPPDATA%\Android\Sdk\ndk\`):
  - `27.0.12077973`
  - `28.2.13676358`
  - `30.0.14904198`
  - `30.0.16138531` (also used by `droidtells` Gradle build)
  - Note: NDK r28+ / r30 linkers natively support 16 KB page alignment via `-Wl,-z,max-page-size=16384`.
- **Rust (`rustup` / `cargo`)**:
  - Installed natively on Windows (`%USERPROFILE%\.cargo\bin`, verified 2026-12-04):
    - `rustc 1.100.1 (20ddd0171 2026-11-25)`
    - `cargo 1.100.1 (3acc79c0c 2026-11-05)`
    - Active toolchain: `stable-x86_64-pc-windows-msvc`
    - Targets: `x86_64-pc-windows-msvc` (host tests), `aarch64-linux-android`, `x86_64-linux-android`.
  - Note: In non-login shells where `%USERPROFILE%\.cargo\bin` is not yet in `PATH`, prepend
    `%USERPROFILE%\.cargo\bin` or invoke `cargo.exe` / `rustup.exe` directly.
  - **MSVC linker in sandboxed shells**: Visual Studio 2022 Build Tools (`MSVC 14.44.35207`) and Windows SDK
    `10.0.26100.0` are installed under `C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools` and
    `C:\Program Files (x86)\Windows Kits\10`. When running `cargo` inside a sandboxed shell that cannot
    query Visual Studio COM registration, set `PATH` to include `VC\Tools\MSVC\14.44.35207\bin\Hostx64\x64`
    and `LIB` to `VC\Tools\MSVC\14.44.35207\lib\x64;...\Lib\10.0.26100.0\um\x64;...\ucrt\x64` (needed for
    host builds and proc-macro build scripts).
- **GitHub CLI (`gh`)**:
  - Logged in as `leemikepop` (HTTPS, scopes: `gist`, `read:org`, `repo`, `workflow`).
  - Remote repository: `https://github.com/leemikepop/droidfacker` (public, created 2026-12-04).
- **Docker Desktop**:
  - Installed (`docker.exe` on PATH) and available on the host.
  - Maintainer policy (2026-12-04): If Docker Desktop is not currently running when needed, agents are
    permitted to start it.
- **Other host tools**: `git`, `gh`, `python` (`%USERPROFILE%\.pyenv\pyenv-win\versions\3.13.2\python.exe`;
  the `pyenv` shim may require invoking the versioned `python.exe` directly in non-login shells).
- **Git identity**: `leemikepop <42738180+leemikepop@users.noreply.github.com>`.

---

## 2. Sibling Workspaces

- **`../avd-kernelsu-x86_64`** (HEAD `a2e78cd` as of 2026-12-04):
  - Provides stock-kernel LKM rooting for x86_64 AVDs (API 33–37.2, 4 KB and 16 KB images) without replacing
    `kernel-ranchu`.
  - Variants: `kernelsu` (v3.3.1), `kernelsu-next` (v3.4.2), and preview `kernelsu-next-susfs` (ships
    `susfs_guard_lkm_avd` KernelSU module zip).
  - Canonical test image aligned with `droidtells`: **API 36.0 `google_apis_playstore` x86_64** (4 KB pages,
    kernel `6.6.66-android15-8`, Build ID `13070261`, full SUSFS hooks working).
  - SUSFS interfaces when `susfs_guard_lkm_avd` is loaded:
    - Detection: `[ -d /sys/module/susfs_guard_lkm ] || [ -e /proc/susfs_path ]`.
    - Status CLI: `/data/adb/ksud susfs version` and `/data/adb/ksud susfs support`.
    - Rule interfaces: SUSFS v2.3.0 kernel supercall via `syscall(SYS_reboot, 0xDEADBEEF, 0xFAFAFAFA, cmd_id, &payload)`
      (`CMD_SUSFS_SET_UNAME = 0x55590`, `CMD_SUSFS_HIDE_SUS_MNTS_FOR_NON_SU_PROCS = 0x55561`,
      `CMD_SUSFS_ADD_SUS_MAP = 0x60020`, `CMD_SUSFS_ADD_SUS_PATH = 0x55550`, `CMD_SUSFS_OPEN_REDIRECT = 0x555c0`,
      `CMD_SUSFS_SHOW_VERSION = 0x555e1`, `CMD_SUSFS_SHOW_ENABLED_FEATURES = 0x555e2`, `CMD_SUSFS_SHOW_VARIANT = 0x555e3`),
      implemented natively in `crates/df-vfs/src/susfs.rs` for both `arm64-v8a` and `x86_64`.
      Note: `/data/adb/ksud susfs` only exposes `version`/`variant`/`support`/`unload`, not rule-setting subcommands.
  - 16 KB page-size images (`google_apis_playstore_ps16k` on API 35, 36.0, 37.1, 37.2):
    - KernelSU-Next manager's `libksud.so` is 4 KB aligned; `avd-ksu.py ksud` installs a 16 KB aligned
      `/data/adb/ksud`, and module installation uses `/data/adb/ksud module install <zip>` from shell.
    - All `droidfacker` binaries and `.so` files MUST link with `-Wl,-z,max-page-size=16384`.
  - **SUSFS + BusyBox `mkdir -p` quirk (observed 2026-12-04 on API 36.0)**:
    - Once `susfs_guard_lkm.ko` is loaded, KernelSU's BusyBox `mkdir -p /path/...` fails with
      `mkdir: can't create directory '/': Invalid argument`.
    - Always invoke `/system/bin/mkdir -p` and `/system/bin/cp` (Android Toybox) in module shell scripts
      (`customize.sh`, `post-fs-data.sh`, `service.sh`), and when installing modules via `ksud module install`
      on a fresh AVD, install `droidfacker` before loading `susfs_guard_lkm` live.
  - **AOSP `/dev/__properties__/property_info` binary layout (verified 2026-12-04 on API 36.0)**:
    - In `TrieNodeInternal`, both `prefix_entries` and `exact_match_entries` point to `uint32_t[]` arrays of
      file-relative offsets to `PropertyEntry` structs (NOT inline `PropertyEntry[]`), and `CheckPrefixMatch`
      must run at every node along the trie walk.
  - A13 (API 33) and A14 (API 34) x86_64 AVD kernels lack IBT, so SUSFS only hides paths partially there
    (`stat`/`open`/`access`/`statx` → `ENOENT`, while `O_PATH`/`mkdir`/readdir remain visible).
  - **SUSFS `CMD_SUSFS_ADD_OPEN_REDIRECT` (`0x555c0`)**:
    - Uses `UID_UMOUNTED_APP_PROC = 3` (matches SUSFS reverse-disguise gate `susfs_is_current_proc_umounted_app()`,
      redirects unmounted apps `uid >= 10000`, spares root/system daemons, does not depend on `or_su_ctx`).
    - Staged files must be on non-FUSE storage traversable by `untrusted_app` (we use `/dev/.df_proc/` on `tmpfs`,
      `0755` dir, `0444` files, `u:object_r:system_file:s0`). Never stage under `/data/adb/` (`0700 adb_data_file`).
  - **Zygisk-Next (`1.5.3`, `exp_hook`) & Bionic linker GOT rules**:
    - Never call `mprotect(..., PROT_READ)` manually on `libandroid_runtime.so` inside `postAppSpecialize`;
      use Zygisk's `plt_hook_register` + `plt_hook_commit` (with pinned `old_fn` slots & `CString`s) for system
      libraries visible in `/proc/self/maps`, and reserve `elf_got` (`dl_iterate_phdr` + `PT_GNU_RELRO` check)
      for SUSFS-hidden `libndk_translation*.so` and late-loaded app `.so`s.
    - Never hook `libhwui.so` (`RenderThread`/Skia GPU quirks) or `libgui.so` (`SurfaceFlinger` VSYNC).
    - When hooking `dlopen` / `android_dlopen_ext` / `dlsym` from a Zygisk `.so`, forward through Bionic's
      `__loader_dlopen` / `__loader_android_dlopen_ext` / `__loader_dlsym` with the original library's executable
      `PT_LOAD` address as `caller_addr` to preserve Android linker namespace checks.
    - **Crucial Bionic symbol lookup quirk (verified 2026-12-06)**: `__loader_android_dlopen_ext` is exported from
      `libdl_android.so` / `ld-android.so`, **not** `libdl.so` (`RTLD_DEFAULT`). Calling
      `dlsym(RTLD_DEFAULT, "__loader_android_dlopen_ext")` returns `NULL` and silently skips `libnativeloader.so`
      late-load hooks; probe `libdl_android.so` and `ld-android.so` via `dlopen(..., RTLD_NOW | RTLD_NOLOAD)`.
    - For Java GLES probes (`GLES20.glGetString`, `GLES10.glGetString`, `com/google/android/gles_jni/GLImpl.glGetString`),
      use Zygisk v4 `api.hook_jni_native_methods` (zero inline hooks, zero `libc.so` hooks) in addition to native
      GOT patching, because AOSP `GLES20`/`GLImpl` register native JNI bindings in `libandroid_runtime.so` /
      `libandroid_graphics.so`.
    - SUSFS `CMD_SUSFS_ADD_SUS_MAP` cleanly accepts `/data/adb/modules/droidfacker/zygisk/{x86_64,arm64-v8a}.so`
      (`err=0` on API 36.0 `susfs_guard_lkm` v2.3.0), hiding `droidfacker`'s own Zygisk library from unmounted
      apps' `/proc/self/maps` and `/proc/self/smaps`.
    - **`susfs_guard_lkm` `/proc/susfs_*` live inspection (verified 2026-12-06 on API 36.0)**:
      - `/proc/susfs_map` emits `ino=<u64> dev=<u64>` where `dev` is kernel `MKDEV` `(major << 20) | minor`
        (computed cleanly via `libc::major(st_dev)` / `libc::minor(st_dev)` in `df-vfs::susfs_rules`).
      - `/proc/susfs_path`, `/proc/susfs_map`, `/proc/susfs_kstat`, and `/proc/susfs_open_redirect` support
        instant live removal via `del <path>\n`, while `[ours: ...]` self-protection entries are read-only.
      - On ARM64 real devices / upstream kernel SUSFS without `/proc/susfs_*`, native `reboot(2)` supercalls
        (`0x55550`, `0x55553`, `0x55561`, `0x55572`, `0x55590`, `0x555a0`, `0x555b0`, `0x555c0`, `0x60010`,
        `0x60020`) work directly for rule management and boot auto-apply.

- **`../droidtells`** (`main` at `a835d5c`, `docs/m2a-plan` worktree at `4e188cc` as of 2026-12-04):
  - Two APK flavors:
    - `io.leemikepop.droidtells` (`universal`: ships `arm64-v8a` + `x86_64` native libs)
    - `io.leemikepop.droidtells.armonly` (`armOnly`: ships `arm64-v8a` only, forcing `libndk_translation.so`
      on x86_64 AVDs)
  - Headless scan trigger: `am start` with `--ez headless true` writes JSON report to app-specific directory.
  - Scorer: `droidtells-score <report.json> [--adt] [--json]` (Python 3.11+).
  - M1 verdict on stock API 36.0 AVD: `universal` = `review (4.0)`, `armOnly` = `likely_virtual (4.0)`.

---

## 3. Stock AVD Baseline Observations (API 36.0 x86_64)

Sourced from `../droidtells/docs/notes/ndk-translation-observations.md` and `avd-gpu-sensors-hardware.md`:

- **Identity**: `google/sdk_gphone64_x86_64/emu64xa:16/BE2A.250530.026.D1/13818094:user/release-keys`,
  SDK 36, board `goldfish_x86_64`, model/product `sdk_gphone64_x86_64`.
- **Kernel**: `6.6.66-android15-8-gb66429556fb8-ab13070261`, `uname.machine = x86_64`.
- **ABI / Translation**:
  - `SUPPORTED_ABIS`: `["x86_64", "arm64-v8a"]`.
  - Native bridge props: `ro.dalvik.vm.native.bridge=libndk_translation.so`,
    `ro.enable.native.bridge.exec=1`, `ro.dalvik.vm.isa.arm=x86`, `ro.dalvik.vm.isa.arm64=x86_64`.
  - `/system/lib64/libndk_translation.so` is preloaded into **every** app process (both `universal` and
    `armOnly` show it in `/proc/self/maps`).
  - `libndk_translation` translates `getauxval(AT_HWCAP)` (`0x19b` arm64 flags on `armOnly` vs `0xf8bfbff`
    x86 flags on `universal`), but does **not** translate `uname().machine` (stays `x86_64`).
- **GPU (default headless lab mode)**:
  - Vulkan: `llvmpipe`, `deviceType = 4 (CPU)`, `vendorID = 0x10005 (Mesa)`.
  - `-gpu host`: `deviceType = 2 (DISCRETE_GPU)`, `vendorID = 0x10DE (NVIDIA)`.
  - `-gpu swiftshader_indirect`: `deviceType = 4 (CPU)`, `vendorID = 0x1AE0 (Google)`.
  - GLES: 3.0 SwiftShader translator (`ro.opengles.version = 196608`).
- **Sensors**: 20 sensors (Goldfish accelerometer/gyro/magnetometer/etc. + AOSP fusion). All declared
  `android.hardware.sensor.*` features have matching sensors (no feature-without-sensor desync).
- **Hardware**: `MemTotal` ~2.5 GB (2,531,840 kB), 4 CPUs, `/proc/cpuinfo` exposes host Intel CPU +
  `hypervisor` flag, `cpuinfo_max_freq` = 2700000, display 320×640 @ 160 dpi (default headless profile),
  1 back camera while features declare `camera.front` and `camera.flash`.

---

## 4. Real-Device Reference Baselines (Redacted)

Sourced from `../droidtells/docs/notes/real-device-observations.md` and `partition-rule-firmware-study.md`.
These are the maintainer's real phones used as ground truth in `droidtells` (all personal identifiers omitted):

### A. Xiaomi 12 (`2201123G`) — Stock, Unrooted, Bootloader Locked (`baseline-real`)
- **Android / Build**: HyperOS `OS3.0.3.0.VLCTWXM`, Android 15 (`SDK_INT = 35`),
  `Xiaomi/cupid_global/cupid:15/AQ3A.250226.002/OS3.0.3.0.VLCTWXM:user/release-keys`.
- **Kernel**: Stock GKI `5.10.236-android12-9-00003-gfb24cf99ad97-ab14313284`, `uname.machine = aarch64`.
- **ABIs**: `["arm64-v8a", "armeabi-v7a", "armeabi"]`, `AT_HWCAP = 0xefbfffff`, zero translator maps,
  native bridge props absent or `0`.
- **API levels**: `ro.product.first_api_level = 31`, `ro.vendor.api_level = 31` (GRF: vendor frozen at Android 12).
- **Partition pattern (genuine OEM behavior)**:
  - `ro.system.build.fingerprint`: `qti/missi/missi:15/AQ3A.250226.002/...` (shared system image)
  - `ro.system_ext.build.fingerprint`: `qti/missi/missi:15/...`
  - `ro.product.build.fingerprint`: `Xiaomi/cupid/missi:15/AQ3A.250226.002/...`
  - `ro.vendor.build.fingerprint`: `Xiaomi/cupid_global/cupid:12/SKQ1.230401.001/...` (carries device identity, older GRF release)
  - `ro.odm.build.fingerprint`: `Xiaomi/cupid_global/cupid:12/SKQ1.230401.001/...`
  - `ro.boot.verifiedbootstate = green`, `ro.boot.vbmeta.device_state = locked` (matches `/proc/bootconfig`).

### B. Google Pixel 7 (`panther`) — Rooted (`real-rooted`, NOT stock)
- **Android / Build**: Android 17 (`SDK_INT = 37`),
  `google/panther/panther:17/CP3A.261005.002.A1/16269273:user/release-keys`.
- **Kernel**: Custom kernel (`blu_spark r283`) with KernelSU, SUSFS, Zygisk, and hiding/spoofing modules.
  SUSFS spoofs `uname().release` to `6.1.162-android14-11-g9dd05ae3a1de-ab16261587` (apps cannot read
  `/proc/version` due to SELinux).
- **Partition pattern (from actual `/system/build.prop` & partitions)**:
  - `ro.system.build.fingerprint`: `google/generic_system_google/generic:17/...` (genuine factory value!)
  - `ro.system_ext/product/vendor/odm/bootimage.build.fingerprint`: `google/panther/panther:17/...`
- **Important spoofing pitfall observed on this phone**:
  - A module lowered `ro.product.first_api_level` from `33` to `32`, leaving init-derived
    `ro.vendor.api_level` at `33` (`vendor_api_level > first_api_level` — impossible on stock firmware!).
  - **`droidfacker` lesson**: Whenever spoofing `ro.product.first_api_level`, always keep
    `ro.vendor.api_level` and `ro.board.api_level` consistent with it.

### C. Key Rules from `droidtells`'s 96-Firmware Study
- System-side partitions (`system`, `system_ext`, `product`) carry the **OS build** (release must match,
  AOSP build ID must match); their device name is often a shared generic image (`generic_system_google`,
  `missi`, `qssi`, etc.).
- Vendor-side partitions (`vendor`, `odm`, `vendor_dlkm`) carry the **device identity** (device matches
  claimed device, or `ro.product.{vendor,odm}.device` matches with same brand); vendor release may be older
  (GRF) but **never newer** than claimed system release.
- Since SDK 35, `ro.board.api_level` can use `YYYYMM` format (`202404` = 35, `202504` = 36, `202604` = 37).
- App-readable vs unreadable partitions (SELinux `appdomain`):
  - Readable: `ro.build.*`, `ro.product.*`, `ro.system.build.*`, `ro.system_ext.build.*`,
    `ro.product.vendor.*`, `ro.vendor.build.fingerprint`, `ro.vendor.build.id`,
    `ro.vendor.build.version.release`, `ro.odm.build.fingerprint`, `ro.{vendor,odm,system}_dlkm.build.fingerprint`,
    `ro.board.{api_level,first_api_level}`, `ro.vendor.api_level`, `ro.soc.*`, `ro.dalvik.*`, `/system/build.prop`.
  - Not app-readable: `ro.bootimage.*`, `ro.odm.build.id`, `/vendor/build.prop`, `/proc/version`.
