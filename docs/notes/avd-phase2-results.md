# Live AVD Phase 2 Verification Results (API 36.0 x86_64)

Measured on 2026-12-04 on a clean throwaway `system-images;android-36;google_apis_playstore;x86_64` AVD
(deleted immediately after the test) with:

- Kernel / Root: `kernelsu-next-susfs-v3.4.2-110-g2eed7e95` (`6.6.66-android15-8-gb66429556fb8-ab13070261`)
  + `susfs_guard_lkm_avd` (`SUSFS v2.3.0`, `GKI-LKM`)
- Zygisk: `Zygisk-Next` `1.5.3` (`x86_64` + `arm64-v8a`, `exp_hook`)
- Module: `droidfacker` `v0.1.0` (branch `feat/phase2-hw-gpu-sensors`), auto-selected profile `pixel7-api36`

---

## 1. Phase 2 Surface Measurements

| Surface | Root / System View | Unprivileged App View (`untrusted_app`) | Status |
| :--- | :--- | :--- | :--- |
| `/proc/cpuinfo` | Host x86_64 CPU | 8-core ARM64 (`processor 0..7`, `0xd05`/`0xd41`/`0xd44`, `Hardware: GS201`, no `hypervisor`/x86 strings) | Pass (`SUSFS open_redirect`, `uid_scheme=3`) |
| `/proc/meminfo` | ~2.53 GB (`2531836 kB`) | `MemTotal: 8192000 kB`, `MemFree: 1104413 kB`, `MemAvailable: 5619377 kB` (proportionally scaled) | Pass (`SUSFS open_redirect`, `uid_scheme=3`) |
| `/sys/.../cpu0/cpufreq/cpuinfo_max_freq` | Host cpufreq | `2850000` kHz staged at `/dev/.df_proc/cpuinfo_max_freq` | Pass (`SUSFS open_redirect`, `uid_scheme=3`) |
| `/proc/susfs_open_redirect` | `hooks: forward=1 dpath=1 statfs=1 maps=1 fdinfo=1` | `ENOENT` (`No such file or directory`) | Pass (all 5 kernel hooks armed, hidden from apps) |
| Battery (`dumpsys battery`) | `AC=false`, `USB=false`, `status=3` (discharging), `level=78`, `temp=312` (31.2 °C) | Unplugged discharging battery (`78%`, `31.2 °C`) | Pass (neutralizes ADT `always_full_charging_battery`) |
| Property Areas (`droidfackerd audit`) | `353 / 353` clean, `0` failed | All 4 read paths agree, `0` spoof_traces | Pass |
| GPU (Vulkan + GLES) & Sensors (`df-zygisk`) | Unloaded (`dlclose`) in non-targeted processes | Pure GOT/PLT hooks active in `libandroid_runtime.so`, `libsensor.so`, `libnativeloader.so`, translator proxies & late app `.so`s — zero inline `.text` hooks, zero `libc.so` hooks | Pass (zero crashes across both `universal` & `armOnly`) |

### `droidtells` & ADT Offline Verification (with full Phase 2 active)

| APK Flavor | Verdict | Score | Corroborated | `spoof_traces` | `abi_translation` | ADT Offline |
| :--- | :--- | ---: | :--- | ---: | ---: | :--- |
| `universal` (`io.leemikepop.droidtells`) | **`likely_real`** | **1.5** | `False` | `0.0` | `0.0` | **`0 low_risk`** |
| `armOnly` (`io.leemikepop.droidtells.armonly`) | **`likely_real`** | **1.5** | `False` | `0.0` | `0.0` | **`0 low_risk`** |

Key signals confirmed on `armOnly`:
- `native.uname.machine = "aarch64"`
- `native.uname.release = "6.1.162-android14-11-g9dd05ae3a1de-ab16261587"`
- `native.maps.translators = []`
- `build.supported_abis = ["arm64-v8a"]`

---

## 2. Technical Lessons Discovered Live (Recorded for Future Agents)

1. **`SUSFS open_redirect` staging directory & `uid_scheme`**:
   - Staging spoofed procfs/sysfs files under `/data/adb/...` fails for unprivileged apps because `/data/adb`
     is `0700 u:object_r:adb_data_file:s0`.
   - Staging under `/dev/.df_proc/` (`tmpfs`, non-FUSE, dir `0755`, files `0444`, SELinux `u:object_r:system_file:s0`)
     is universally traversable by every Android app domain (`untrusted_app`, `isolated_app`, `priv_app`),
     leaves zero persistent residue on `/data`, and cleanly passes SUSFS's non-FUSE check.
   - `UID_UMOUNTED_APP_PROC = 3` is the optimal `uid_scheme`: it matches SUSFS's reverse-disguise gate
     (`or_reverse_visible()`) and redirects only unmounted apps (`uid >= 10000`) while sparing root/system daemons
     and avoiding `UID_NON_SU_PROC`'s `or_su_ctx` SELinux SID dependency.
2. **Zygisk-Next `exp_hook` GOT coordination (`SEGV_ACCERR`)**:
   - Directly calling `mprotect(..., PROT_READ)` via a custom GOT patcher on `libandroid_runtime.so` inside
     `postAppSpecialize` triggers `SIGSEGV (SEGV_ACCERR)` inside `libzygisk.so` immediately after
     `postAppSpecialize` returns, when Zygisk-Next restores its own `libandroid_runtime.so` hooks.
   - Fix: Register all system-library PLT hooks visible in `/proc/self/maps` (`libandroid_runtime.so`,
     `libsensor.so`, `libnativeloader.so`) through Zygisk's own `plt_hook_register` + `plt_hook_commit`
     (keeping `old_fn` out-slots and `CString` symbol names pinned until `plt_hook_commit()` completes), and
     reserve `elf_got::patch_loaded_libs` (with `PT_GNU_RELRO` page protection checks) exclusively for
     SUSFS-hidden translator libraries (`libndk_translation*.so`) and late-loaded app `.so`s.
3. **Never hook `libhwui.so` or `libgui.so`**:
   - Spoofing `glGetString` inside `libhwui.so` misleads Skia's `RenderThread` GPU quirk detection (causing
     Mali/Adreno shader workarounds to run on SwiftShader/Goldfish). Java `GLES20.glGetString` lives in
     `libandroid_runtime.so`, and Android's sensor `BitTube` lives solely in `libsensor.so`.
4. **Bionic linker `caller_addr` namespace enforcement**:
   - Bionic's `libdl.so` inspects `__builtin_return_address(0)` on `dlopen`, `android_dlopen_ext`, and `dlsym`.
   - When hooking these from a hidden Zygisk library, forward via Bionic's `__loader_dlopen`,
     `__loader_android_dlopen_ext`, and `__loader_dlsym` passing an executable `PT_LOAD` address inside the
     original calling `.so` so Bionic linker namespace resolution remains exact.
