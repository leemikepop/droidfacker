# Changelog

Every committed change has an entry here (see [AGENTS.md](AGENTS.md#record-every-change-and-measured-fact)). Newest first.

## 2026-12-07

### Expandable profile accordion & Magisk-style Target App picker with native KernelSU icons

- **What:** Improved the Profiles and Zygisk Target App UX in `module/webroot/` (branch `feat/susfs-manager-webui`):
  - **Expandable Device Profiles (`index.html`, `style.css`, `app.js`, `i18n.js`)**:
    - Replaced the cramped multi-column profile grid with a clean single-column expandable accordion list:
      collapsed rows show Model, Profile ID, Active badge, SoC/GPU summary, SDK compatibility pill, and
      chevron; expanding reveals the 6-cell hardware spec grid, full build fingerprint, coherence issues,
      and localized Select Profile action (active profile expanded by default).
  - **Magisk-style Target App Picker (`ksu.js`, `index.html`, `style.css`, `app.js`, `i18n.js`)**:
    - Added `listInstalledApps()` using KernelSU's native `ksu.listUserPackages()`, `ksu.listSystemPackages()`,
      and chunked `ksu.getPackagesInfo()` with automatic fallback to `pm list packages -3/-s` over `ksu.exec`,
      plus realistic Preview Mode apps.
    - Renders lazy-loaded native `ksu://icon/<pkg>` app icons with colorful monogram fallbacks, live search,
      "Show system apps" switch (off by default), "Target all user apps (`*`)" switch, checked-apps-first
      sorting, collapsible manual package input, and an inline scope callout explaining which spoofs apply
      per-app (`df-zygisk`) vs system-wide.
  - **Intuitive scope-based Spoof navigation (`index.html`, `i18n.js`)**:
    - Renamed the 3 Spoof sub-tabs and Home Bento tile from mechanism-centric labels to goal/scope-centric
      labels: `Profiles / System-Wide / Per-App` (`裝置檔 / 全系統偽裝 / App 偽裝`) with clear section headers
      (`Per-App Runtime Spoofing (Zygisk v4)` & `Apps to Spoof` / `生效 App 清單`).
- **Why:** Keep device profile cards scannable as profile metadata grows, make Zygisk per-app scope
  self-explanatory, and let users toggle target apps visually with app names and icons like Magisk/KernelSU.
- **Where:** `module/webroot/{index.html,style.css,ksu.js,i18n.js,app.js}`, `CHANGELOG.md`.
  Branch `feat/susfs-manager-webui`.
- **Verified:**
  - `node --check` on all 4 JS modules → `JS_SYNTAX_OK`.
  - `python scripts/build.py --offline` → 0 warnings (`arm64-v8a` + `x86_64`), all 4 ELFs 16 KB aligned,
    repacked `dist/droidfacker-v0.1.0.zip` (1,732,893 bytes).

### Material 3 Expressive structured WebUI redesign, Zygisk `.so` map scanner, and `/sdcard` 3-view expander

- **What:** Redesigned `module/webroot/` into a structured, mobile-first Material 3 Expressive WebUI and
  added real-world SUSFS convenience tools (branch `feat/susfs-manager-webui`):
  - **Backend (`crates/df-vfs/src/susfs_rules.rs`, `crates/df-cli/src/{susfs_cmd,main}.rs`)**:
    - Added `expand_sdcard_views()` and `--expand-sdcard` on `droidfackerd susfs add` to automatically expand
      `/sdcard/...`, `/storage/emulated/0/...`, and `/data/media/0/...` mount views for `add_sus_path*` rules.
    - Added `scan_zygisk_module_maps()` and `droidfackerd susfs scan-zygisk-maps [--save] [--apply]` to
      discover installed Zygisk runtime libraries (`zygisksu/lib64/lib{zygisk,payload,zn_loader}.so`) and
      third-party module `zygisk/*.so` payloads for one-click `add_sus_map` hiding.
    - Exposed `/data/adb/modules/susfs_guard_lkm_avd/load.log` as `susfs_load_log` in `droidfackerd logs`.
  - **WebUI (`module/webroot/{index.html,style.css,app.js,susfs_ui.js,i18n.js,ksu.js}`)**:
    - Rebuilt visual system around Material 3 Expressive tonal surfaces (layered gray/blue containers, no noisy
      borders), 64dp sticky app bar, 4-destination Bottom Navigation Bar (**Home**, **Spoof**, **SUSFS**,
      **Diagnostics**), 2×2 Home Bento status tiles, Segmented Control sub-views, real M3 pill Switches,
      interactive Target Package chip manager, and mobile-anchored Bottom Sheet modals.
    - Organized the **SUSFS** page into dedicated segmented sub-views (`Paths`, `Maps`, `Kstat & Redirect`,
      `Kernel & LKM`) with the one-click Zygisk `.so` scanner sheet and `/sdcard` 3-view toggle, plus full
      EN / 繁體中文 i18n and interactive offline Preview Mode.
- **Why:** Deliver a clean, structured, one-handed mobile WebUI experience (comparable to modern M3 Expressive
  root toolboxes) and streamline the most common real-device SUSFS workflows (`add_sus_map` for Zygisk `.so`
  and 3-view `/sdcard` path hiding).
- **Where:** `crates/df-vfs/src/{lib,susfs_rules}.rs`, `crates/df-cli/src/{main,susfs_cmd}.rs`,
  `module/webroot/{index.html,style.css,app.js,susfs_ui.js,i18n.js,ksu.js}`, `CHANGELOG.md`.
  Branch `feat/susfs-manager-webui`.
- **Verified:**
  - `node --check` on all 4 WebUI JS modules → `JS_SYNTAX_OK`.
  - `cargo test --workspace --offline` → 40/40 passed (including `expands_sdcard_three_mount_views_and_scans_zygisk_maps`).
  - `cargo clippy --workspace --all-targets --offline -- -D warnings` → 0 warnings.
  - `python scripts/build.py --offline` → 0 warnings (`arm64-v8a` + `x86_64`), all 4 ELFs 16 KB aligned,
    packed `dist/droidfacker-v0.1.0.zip` (1,727,687 bytes).
  - Live throwaway API 36.0 AVD (`Zygisk-Next 1.5.3` + `droidfacker-v0.1.0.zip`, deleted cleanly after run):
    - `susfs add --rule "add_sus_path_loop /sdcard/df_sd_test" --apply --expand-sdcard` → added & applied all
      3 storage views (`errno: 0`).
    - `susfs scan-zygisk-maps --save --apply` → discovered & applied all 3 Zygisk-Next libs (`libpayload.so`,
      `libzn_loader.so`, `libzygisk.so`, `3/3 applied live`).
  - Live API 35 x86_64 AVD (with `susfs_guard_lkm_avd v3.4.2-111-g4d58e755`): verified `boot.d`
    `50-droidfacker.sh` ran in `post-fs-data` (`exit 0`), `audit --summary` 327/327 clean, and Duck Detector
    latest report (`20261207_131700`) cleared `Graphics renderer` (`Clean`) and `droidfacker/zygisk/x86_64.so`
    (`0` mentions across full report).

## 2026-12-06

### Dual-architecture SUSFS rule manager (`df-vfs` + `droidfackerd susfs` + WebUI SUSFS tab & EN/繁中 i18n)

- **What:** Integrated a complete dual-architecture (`arm64-v8a` + `x86_64`) SUSFS rule manager into
  `droidfacker` aligned with `avd-kernelsu-x86_64`'s `docs/susfs-interface.md` and `susfs-gui-handoff/PLAN.md`
  (branch `feat/susfs-manager-webui`):
  - **Native SUSFS v2.3.0 supercalls (`crates/df-vfs/src/susfs.rs`)**:
    - Added `susfs_add_sus_path_loop` (`0x55553`), `susfs_add_sus_kstat_statically` (`0x55572`, with LP64 ABI
      layout tests matching `st_susfs_sus_kstat`), `susfs_enable_log` (`0x555a0`),
      `susfs_set_cmdline_or_bootconfig_file` (`0x555b0`), and `susfs_enable_avc_log_spoofing` (`0x60010`), plus
      `realpath` canonicalization in `susfs_add_sus_path`.
    - Enriched `SusfsStatus` with `lkm_module_loaded`, `module_card_description`, and `boot_hook_dir_exists`.
  - **Safe rules engine, `/proc/susfs_*` parser & reconciler (`crates/df-vfs/src/susfs_rules.rs`)**:
    - Implemented zero-`eval` quoted rule tokenizer + strict command whitelist parser supporting `#off` disabled
      rules, 255-byte path limits, `uid_scheme` `0..=4`, and atomic `0600` writes to
      `/data/adb/droidfacker/susfs.rules`.
    - Implemented `/proc/susfs_{path,map,kstat,open_redirect,enable_log,avc_spoof,hide_mounts,hide_modules}`
      and `/sys/module/susfs_guard_lkm/parameters/mount_stat` parsers, Linux `(major << 20) | minor` `stat(2)`
      matching for `/proc/susfs_map`, live `del` writers, and `susfs-apply.log` structured recording.
    - Implemented progressive-enhancement reconciliation supporting both **ARM64 / upstream kernel SUSFS**
      (supercall-only mode with full editing, live apply, boot auto-apply, and honest reboot-to-undo messaging)
      and **`susfs_guard_lkm` LKM** (live kernel listing, 4-source classification: `user` / `droidfacker`
      built-in / `external` unsaved / `susfs_ours` protected, instant live `del`, and LKM advanced controls).
  - **CLI & boot hooks (`crates/df-cli/src/{susfs_cmd,main}.rs`, `module/{customize,uninstall,susfs-boot-hook}.sh`, `scripts/build.py`)**:
    - Added `droidfackerd susfs <inspect|apply|add|toggle|delete|delete-live|adopt|set-raw|setting|advanced|apply-preset>`
      JSON subcommands and `susfs_apply_log` to `droidfackerd logs`.
    - Installed `/data/adb/susfs_guard_lkm_avd/boot.d/50-droidfacker.sh` via `customize.sh` (removed cleanly by
      `uninstall.sh`) plus per-boot idempotent fallback application in `apply-late` so ARM64 devices without
      `susfs_guard_lkm_avd` also auto-apply `susfs.rules` on every boot.
  - **WebUI SUSFS tab & EN / 繁體中文 i18n (`module/webroot/{i18n,susfs_ui,ksu,app}.js`, `index.html`, `style.css`)**:
    - Added zero-dependency 5th tab (`SUSFS`) with capability pills, progressive ARM64/x86_64 banners, category
      filters, built-in & `[ours]` toggles, quick live settings (`hide_mounts`, `enable_log`, `avc_spoof`,
      `uname`, `bootconfig` with non-reversible warning + `/proc/bootconfig` preview), Add Rule modal, Presets
      modal, validated Raw Rules editor modal, LKM advanced controls, interactive offline Preview Mode mocks,
      and topbar `EN / 繁中` language switcher.
- **Why:** Provide a single, zero-dependency, dual-architecture (`arm64-v8a` + `x86_64`) WebUI and CLI for
  managing SUSFS rules without shell-eval fragility or GPL-3/external dependencies.
- **Where:** `crates/df-vfs/Cargo.toml`, `crates/df-vfs/src/{lib,susfs,susfs_rules}.rs`,
  `crates/df-cli/src/{main,susfs_cmd}.rs`, `module/{customize,uninstall,susfs-boot-hook}.sh`,
  `module/webroot/{index.html,style.css,i18n.js,ksu.js,susfs_ui.js,app.js}`, `scripts/build.py`,
  `docs/notes/environment.md`, `CHANGELOG.md`. Branch `feat/susfs-manager-webui`.
- **Verified:**
  - `cargo test --workspace --offline` → 39/39 passed (including ABI layout, tokenizer injection rejection,
    `/proc/susfs_*` parsing, ARM64 + LKM reconciliation, base64, and CLI subcommand tests).
  - `cargo clippy --workspace --all-targets --offline -- -D warnings` → 0 warnings.
  - `node --check` on all 4 WebUI JS modules → `JS_SYNTAX_OK`.
  - `python scripts/build.py --offline` → 0 warnings (`arm64-v8a` + `x86_64`), all 4 ELFs 16 KB aligned
    (`PT_LOAD p_align=[0x4000, ...]`), packed `dist/droidfacker-v0.1.0.zip` (1,705,360 bytes).
  - Live throwaway API 36.0 AVD (`kernelsu-next-susfs` + `droidfacker-v0.1.0.zip`, deleted cleanly after run):
    - Verified `boot.d/50-droidfacker.sh`, `uninstall.sh`, and WebUI assets installed cleanly.
    - `susfs inspect` matched all 12 built-in `droidfacker` `add_sus_map` entries by `(ino, dev)` with zero
      duplicates and parsed all 7 SUSFS `[ours]` entries.
    - Verified live `add` (`add_sus_path` + `add_sus_path_loop`), `toggle` disable/enable with instant
      `/proc/susfs_path` removal, `setting` (`avc_spoof`), `set-raw` shell-injection rejection, `advanced`
      `hide_mounts` add/del, external `ksu_susfs` rule detection + `delete-live`, cold-reboot auto-apply
      persistence (`3/3 succeeded, 0 failed`), and `audit --summary` (**353/353 clean**).
- **Follow-ups:** Re-verify `boot.d` trigger timing once `avd-kernelsu-x86_64` merges Stage 0 (`load.sh`
  `boot.d` support) into a release.

### SUSFS self-map hiding & complete Java/native GLES `glGetString` hooking

- **What:** Closed the two remaining app-visible traces from Duck Detector re-testing (`after_v2` report):
  - `crates/df-vfs/src/susfs.rs`: Added `DROIDFACKER_ZYGISK_PATHS`
    (`/data/adb/modules/droidfacker/zygisk/x86_64.so` and `arm64-v8a.so`) to `hide_translator_maps` so
    SUSFS `CMD_SUSFS_ADD_SUS_MAP` hides `droidfacker`'s own Zygisk shared object from unmounted apps'
    `/proc/self/maps` and `/proc/self/smaps`.
  - `crates/df-zygisk/src/gpu.rs` & `crates/df-zygisk/src/zygisk_abi.rs`:
    - Added `resolve_bionic_loader_symbol()` to probe `RTLD_DEFAULT`, `libdl_android.so`, `ld-android.so`,
      and `libdl.so` (`RTLD_NOW | RTLD_NOLOAD`), fixing a bug where `dlsym(RTLD_DEFAULT, "__loader_android_dlopen_ext")`
      returned `NULL` because `__loader_android_dlopen_ext` is exported from `libdl_android.so`, not `libdl.so`
      (which previously skipped `libnativeloader.so` late-load GOT patching for app-loaded native `.so`s).
    - Added official Zygisk v4 `api.hook_jni_native_methods` hooks on `android/opengl/GLES20`,
      `android/opengl/GLES10`, and `com/google/android/gles_jni/GLImpl` (`glGetString(I)Ljava/lang/String;`)
      so Java off-screen EGL/GLES renderer probes are spoofed cleanly without any inline `.text` or `libc.so`
      hooks, and extended `is_android_runtime_lib` to also cover `libandroid_graphics.so`.
- **Why:** Eliminate the `Maps-only module` (`droidfacker/zygisk/*.so`) review signal in Duck Detector's
  `Memory` / `Zygisk` panels and ensure both Java (`GLES20`/`GLES10`/`GLImpl`) and late-loaded native
  (`android_dlopen_ext`) `glGetString` probes report the spoofed GPU vendor/renderer instead of
  `Android Emulator OpenGL ES Translator`.
- **Where:** `crates/df-vfs/src/susfs.rs`, `crates/df-zygisk/src/{gpu,zygisk_abi}.rs`,
  `docs/notes/environment.md`, `CHANGELOG.md`. Branch `fix/susmap-self-and-gles-hook`.
- **Verified:**
  - `cargo clippy --workspace --all-targets --offline -- -D warnings` → 0 warnings.
  - `cargo test --workspace --offline` → 32/32 passed.
  - `python scripts/build.py --offline` → 0 warnings (`arm64-v8a` + `x86_64`), all 4 ELFs 16 KB aligned
    (`PT_LOAD p_align = [0x4000, ...]`), packed `dist/droidfacker-v0.1.0.zip` (1,534,406 bytes).
  - Live throwaway API 36.0 AVD (`kernelsu-next-susfs` + `Zygisk-Next 1.5.3` + `droidfacker-v0.1.0.zip`,
    deleted cleanly after run):
    - `service.log`: `warnings: []`, `susfs.warnings: []`, both
      `add_sus_map(/data/adb/modules/droidfacker/zygisk/x86_64.so)` and
      `add_sus_map(/data/adb/modules/droidfacker/zygisk/arm64-v8a.so)` succeeded with `err=0`.
    - `droidfackerd audit --summary` → **353 / 353 clean, 0 failed**; zero `/data/adb` in app
      `/proc/self/mountinfo`; zero `droidfacker/zygisk` or `Android Emulator OpenGL ES Translator` leaks.
    - `droidtells` `universal` & `armOnly` (with both added to `target_packages`, Reference policy v3):
      zero crashes in `logcat -b crash`, **`virtual: likely_real 0.0 / 4.0`**,
      **`identity: consistent 0.0 / 4.0`**, **`ADT offline: 0 low_risk`**.
- **Follow-ups:** Re-test on API 35 AVD against Duck Detector to verify `Graphics renderer` and `Memory`
  (`droidfacker/zygisk/x86_64.so`) signals are cleared.

### Duck Detector red-team fixes: `Build.CPU_ABI*` global user-app sync, QEMU prop cleanup, HAL `sus_map`, and `/dev/.df_proc` `build.prop` staging

- **What:** Fixed four real-world detection findings surfaced by running Duck Detector (API 35 x86_64 AVD)
  before/after enabling `droidfacker` (branch `fix/duck-detector-findings`):
  - `crates/df-zygisk/src/zygisk_abi.rs`:
    - Added AOSP-exact JNI alignment for deprecated `Build.CPU_ABI` and `Build.CPU_ABI2` alongside
      `Build.SUPPORTED_ABIS*` (`abilist64[0]` / `abilist64[1]` or `""` on 64-bit VMs).
    - Enabled one-shot JNI ABI alignment for all user apps (`uid >= 10000`) in `hybrid` mode while still
      immediately calling `OPTION_DLCLOSE_MODULE_LIBRARY` for non-targeted packages (zero resident hooks,
      zero `ro.product.cpu.abilist* <> Build.*` mismatches even for apps outside `target_packages`).
  - `crates/df-profile/src/{validate,lib}.rs` & `crates/df-cli/src/main.rs`:
    - Added `ro.boot.hardware` override in `expand_boot_props`.
    - Added `expand_late_emu_cleanup_props` run during `apply-late` (after `sys.boot_completed=1`) to delete
      `ro.boot.qemu`, `ro.boot.qemu.avd_name`, and `ro.kernel.qemu` while preserving emulator GPU transport
      props (`ro.boot.qemu.gltransport*`, `ro.kernel.qemu.gles`).
  - `crates/df-vfs/src/susfs.rs`: Expanded `hide_translator_maps` to also hide mapped emulator vendor HAL
    libraries (`*ranchu*.so`, `*goldfish*.so`, `libEGL_emulation.so`, `libGLESv*_emulation.so`,
    `libOpenglSystemCommon.so`, `libvulkan_enc.so`) via `CMD_SUSFS_ADD_SUS_MAP`.
  - `crates/df-cli/src/main.rs` & `crates/df-vfs/src/build_prop.rs`: Moved staged `system.build.prop` from
    `/data/adb/droidfacker/runtime/system.build.prop` to `/dev/.df_proc/system.build.prop` (`tmpfs`, `0755`
    dir / `0644` file, `u:object_r:system_file:s0`) so mount tables and Bionic `mntent` TLS never carry a
    `/data/adb/` root token.
- **Why:** Eliminate the `Mount` `/data/adb/` bind-mount signal, the 5 `Build.*` ABI consistency mismatches
  for non-targeted apps, the remaining 8 `ro.boot.hardware`/`qemu` virtualization signals, and mapped
  `ranchu`/`goldfish` vendor HAL library detections.
- **Where:** `crates/df-zygisk/src/zygisk_abi.rs`, `crates/df-profile/src/{lib,validate}.rs`,
  `crates/df-vfs/src/{susfs,build_prop}.rs`, `crates/df-cli/src/main.rs`, `CHANGELOG.md`.
  Branch `fix/duck-detector-findings`.
- **Verified:**
  - `cargo clippy --workspace --all-targets --offline -- -D warnings` → 0 warnings.
  - `cargo test --workspace --offline` → 32/32 passed.
  - `python scripts/build.py --offline` → 0 warnings (`arm64-v8a` + `x86_64`), all 4 ELFs 16 KB aligned,
    rebuilt `dist/droidfacker-v0.1.0.zip`.
  - Live throwaway API 36.0 AVD (`kernelsu-next-susfs` + `Zygisk-Next 1.5.3` + `droidfacker-v0.1.0.zip`,
    deleted cleanly after run):
    - `ro.boot.hardware = panther`, `ro.boot.qemu = ""`, `ro.boot.qemu.avd_name = ""`, `ro.kernel.qemu = ""`.
    - `post-fs-data.log`: `build_prop_sync.staged_path = "/dev/.df_proc/system.build.prop"`, `bind_mounted = true`.
    - `service.log`: `warnings: []`, all 10 SUSFS `add_sus_map` rules (`libndk_translation.so`, `vulkan.ranchu.so`,
      `mapper.ranchu.so`, `libEGL_emulation.so`, `libGLESv*_emulation.so`, `libOpenglSystemCommon.so`, etc.)
      succeeded with `err=0`.
    - `droidfackerd audit --summary` → **353 / 353 clean, 0 failed**.
    - `droidtells` `universal` & `armOnly` (Reference policy v2): **`virtual: likely_real 0.0 / 4.0`**,
      **`identity: consistent 0.0 / 4.0`**, **`ADT offline: 0 low_risk`**.
- **Follow-ups:** Re-test against Duck Detector on API 35 AVD (with `com.eltavine.duckdetector` added to
  WebUI Target Packages for GPU/sensor coverage) to verify remaining signal reduction.

### User-first README quick-start overhaul & `Hide My Emulator` reference notes

- **What:** Recorded the architectural comparison with `net.wowsoftware.hidemyemulator` (Hide My Emulator +
  Proteus) and reworked `README.md` for first-time end users (branch `docs/readme-ux-and-hme-notes`):
  - `docs/notes/reference-projects.md`: Added Section 5 documenting `net.wowsoftware.hidemyemulator` (paid/closed
    LSPosed + Proteus model, why live A/B benchmarking isn't automated, architectural trade-offs vs `droidfacker`,
    and future feature candidates such as `Goldfish*` sensor name sanitization, `InputDevice`, `CameraManager`,
    baseband/radio presets, and expanding the profile library).
  - `README.md`: Reorganized around a 5-minute end-user Quick Start (modular Core/SUSFS/Zygisk stack table,
    bundled API 35/36/37 profiles, download/flash/cold-restart steps, WebUI setup, explicit `target_packages`
    guidance for testing custom apps, copy-pasteable `adb shell` verification with real on-device `droidfackerd`
    binary paths, troubleshooting, and clean uninstall instructions).
- **Why:** Make it effortless for non-developer users to install, configure, and verify `droidfacker` on an AVD
  without hitting missing-`$PATH` CLI errors, unconfigured `target_packages`, or Android Emulator `adb reboot`
  hangs, while preserving our competitor/reference research for future agents.
- **Where:** `docs/notes/reference-projects.md`, `README.md`, `CHANGELOG.md`. Branch
  `docs/readme-ux-and-hme-notes`.
- **Verified:**
  - Verified all documented CLI paths, subcommands, bundled profile IDs, and WebUI tabs against current code
    (`crates/df-cli/src/main.rs`, `module/config.toml`, `module/webroot/`).
  - Public-repo hygiene check (no local paths, serials, or personal identifiers).
- **Follow-ups:** Optionally publish a `v0.1.0` GitHub Release with `droidfacker-v0.1.0.zip` attached so users
  can download the prebuilt module zip directly without needing GitHub Actions artifact access.

## 2026-12-04

### Phase 3: Zero-dependency KernelSU / Magisk WebUI & `droidfackerd` JSON management contracts

- **What:** Completed Phase 3 on branch `feat/phase3-webui`, adding a self-contained KernelSU / APatch / MMRL
  WebUI over versioned `droidfackerd --json` management commands:
  - `crates/df-cli/src/{config,main}.rs`:
    - Added `profiles list --json` (discovers `.toml` profiles and pre-flight validates each against live SDK).
    - Added `config get --json` and `config set --json` (atomic `config.toml` updates with immediate
      `runtime/zygisk.json` refresh and `reboot_required` reporting).
    - Added `audit --summary --json` (compact counts + only failed area reports for lightweight WebView RPC).
    - Added `logs --json` (reads `post-fs-data.log`, `service.log`, `state.json`, and `zygisk.json`).
    - Enriched `status --json` with `configured_profile`, `resolved_profile_id`, `live_model`,
      `live_fingerprint`, and `zygisk_enabled`.
    - Added unit tests for atomic config save/reload, CLI `config set` parsing, and `list_profiles`.
  - `module/webroot/{index.html,style.css,ksu.js,app.js}`:
    - Built a ~42 KB zero-dependency ES-module WebUI (Dashboard, Profiles, Settings, Audit & Logs) calling
      `droidfackerd --json` through KernelSU's `window.ksu.exec` bridge with strict shell quoting and
      automatic offline desktop Preview Mode when `window.ksu` is absent.
    - Applied light/dark `color-scheme` + `light-dark()` with `prefers-color-scheme` fallback, `accent-color`
      with `@supports not` fallback, semantic landmarks/tables/forms, keyboard-navigable tabs, native
      `<dialog>` log viewer, centralized `aria-live="polite"` status announcer, and DOM-only rendering (zero
      dynamic `innerHTML`).
  - `scripts/build.py` & `.gitattributes`: Packed `module/webroot/*` into `webroot/` inside
    `dist/droidfacker-v0.1.0.zip` with LF line endings enforced.
- **Why:** Provide an accessible, zero-dependency on-device UI for profile switching, Zygisk/SUSFS toggles,
  forensic audits, and boot/service log inspection without duplicating backend logic or adding Node build
  toolchains to the module build.
- **Where:** `crates/df-cli/src/{config,main}.rs`, `module/webroot/{index.html,style.css,ksu.js,app.js}`,
  `scripts/build.py`, `.gitattributes`, `README.md`, `CHANGELOG.md`. Branch `feat/phase3-webui`.
- **Verified:**
  - `cargo clippy --workspace --all-targets --offline -- -D warnings` → 0 warnings.
  - `cargo test --workspace --offline` → 32/32 passed.
  - `node --check module/webroot/ksu.js` & `node --check module/webroot/app.js` → syntax clean.
  - `python scripts/build.py --offline` → 0 warnings (`arm64-v8a` + `x86_64`), all 4 ELFs 16 KB aligned,
    `webroot/{index.html,style.css,app.js,ksu.js}` verified inside `dist/droidfacker-v0.1.0.zip`.
  - Live throwaway API 36.0 AVD (`kernelsu-next-susfs-v3.4.2-110-g2eed7e95` + `droidfacker-v0.1.0.zip`, AVD
    deleted after run, 0 stray emulator/qemu processes):
    - Verified `/data/adb/modules/droidfacker/webroot/{index.html,style.css,app.js,ksu.js}` installed cleanly.
    - Verified live `droidfackerd --json` for `status`, `profiles list`, `config get`, `config set` (immediate
      `zygisk.json` refresh with `reboot_required=false`), `audit --summary` (`353/353 clean, ok=true`), and
      `logs`.
- **Follow-ups:** Re-verify against `droidtells` once its M2 GPU/sensor/hardware collectors land, and test
  interactive WebUI rendering inside KernelSU-Next Manager when desired.

### Phase 2: Hardware procfs `open_redirect`, realistic battery state, Vulkan/GLES GPU & MEMS sensor GOT hooks

- **What:** Completed Phase 2 on branch `feat/phase2-hw-gpu-sensors`, adding pure on-device countermeasures for
  `hardware_specs`, `gpu`, `sensors`, and ADT `always_full_charging_battery` while maintaining zero inline `.text`
  hooks and zero `libc.so` hooks:
  - `crates/df-profile/src/schema.rs` & `profiles/{pixel7-api36,pixel7-api37,xiaomi12-api35}.toml`: Extended
    `HardwareInfo` with `cpu_max_freq_khz`, `cpu_hardware`, `cpu_features`, `cpu_implementer`, `cpu_part`,
    `vulkan_device_id`, `gles_version`, and `battery_level`.
  - `crates/df-vfs/src/proc_spoof.rs` & `susfs.rs`:
    - Added coherent ARM64 `/proc/cpuinfo` generator (big.LITTLE core parts, zero x86/hypervisor tells),
      proportionally scaled `/proc/meminfo` generator (`MemFree <= MemAvailable <= MemTotal`), and optional
      `cpuinfo_max_freq` generator staged under `/dev/.df_proc/` (`tmpfs`, non-FUSE, `0755`/`0444`, SELinux
      `u:object_r:system_file:s0`).
    - Wired SUSFS `CMD_SUSFS_ADD_OPEN_REDIRECT` (`0x555c0`) using `UID_UMOUNTED_APP_PROC = 3` so only unmounted
      apps (`uid >= 10000`) see spoofed hardware files while root/system daemons keep real host files and
      SUSFS reverse-disguise hooks stay aligned.
  - `crates/df-vfs/src/battery.rs`: Added late-boot realistic battery state controller (`cmd battery unplug`,
    clamped discharging level `15..=95`, `status=3`, `temp=312`) neutralizing ADT's `always_full_charging_battery`.
  - `crates/df-zygisk/src/{gpu,sensors,elf_got,zygisk_abi,policy}.rs`:
    - Added ABI-verified Vulkan (`VkPhysicalDeviceProperties` / `VkPhysicalDeviceProperties2`) and GLES
      (`glGetString`) spoofing via pure GOT/PLT hooks (excluding `libhwui.so` to keep Skia `RenderThread` stable)
      plus namespace-safe late app `.so` hooking using Bionic's `__loader_dlopen`, `__loader_android_dlopen_ext`,
      and `__loader_dlsym` with original library `caller_addr`.
    - Added lock-free MEMS sensor noise + strictly-monotonic microsecond timestamp jitter engine (`sensors.rs`,
      `ASensorEvent` 104-byte ABI) attached to `libsensor.so` `recv`/`recvfrom` PLT entries.
    - Coordinated system-library PLT hooks (`libsensor.so`, `libandroid_runtime.so`, `libnativeloader.so`) through
      Zygisk's `plt_hook_register` + `plt_hook_commit` (with pinned out-slots & `CString`s) to avoid `SEGV_ACCERR`
      conflicts with Zygisk-Next `exp_hook`, and hardened `elf_got.rs` with `Mutex` serialization and `PT_GNU_RELRO`
      boundary checks.
  - `crates/df-cli/src/{config,main}.rs` & `module/config.toml`: Added `spoof_proc_hw`, `spoof_battery`,
    `zygisk.spoof_gpu`, and `zygisk.spoof_sensors` toggles and wired them into `apply-boot` / `apply-late`.
  - Recorded live Phase 2 AVD results in `docs/notes/avd-phase2-results.md` and Bionic/Zygisk-Next lessons in
    `docs/notes/environment.md`.
- **Why:** Counter hardware, GPU, sensor, and battery emulator tells evaluated by `droidtells` M2 and ADT
  `risk.py` cleanly on-device without breaking `native_text_crc_mismatch` or `spoof_traces`.
- **Where:** `crates/df-profile/src/schema.rs`, `profiles/*.toml`, `crates/df-vfs/src/{lib,susfs,proc_spoof,battery}.rs`,
  `crates/df-zygisk/src/{lib,policy,elf_got,gpu,sensors,zygisk_abi}.rs`, `crates/df-cli/src/{config,main}.rs`,
  `module/config.toml`, `docs/notes/{avd-phase2-results,environment}.md`, `README.md`, `CHANGELOG.md`.
  Branch `feat/phase2-hw-gpu-sensors`.
- **Verified:**
  - `cargo clippy --workspace --all-targets --offline -- -D warnings` → 0 warnings.
  - `cargo test --workspace --offline` → 29/29 passed (including Vulkan 64-bit struct offsets, 200-sample MEMS
    Welford variance & timestamp monotonicity, `cpuinfo`/`meminfo` invariants, and battery clamping).
  - `python scripts/build.py --offline` → 0 warnings (`arm64-v8a` + `x86_64`), all 4 ELFs `PT_LOAD p_align = 0x4000`.
  - Live throwaway API 36.0 AVD (`kernelsu-next-susfs-v3.4.2-110-g2eed7e95` + `Zygisk-Next 1.5.3` +
    `droidfacker-v0.1.0.zip`, AVD deleted after run, 0 stray emulator/qemu processes):
    - `service.log`: `warnings: []`, all 3 SUSFS `open_redirect` rules active (`forward=1 dpath=1 statfs=1 maps=1 fdinfo=1`).
    - Unprivileged app (`run-as io.leemikepop.droidtells`): `/proc/cpuinfo` shows 8-core ARM64 `GS201` (zero
      x86/hypervisor), `/proc/meminfo` shows `MemTotal: 8192000 kB`, `/proc/susfs_open_redirect` returns `ENOENT`.
    - `dumpsys battery`: unplugged discharging (`AC=false`, `USB=false`, `status=3`, `level=78`, `temp=312`).
    - `droidfackerd audit` → **353 / 353 property areas clean, 0 failed**.
    - `droidtells` `universal` & `armOnly` both completed crash-free: **`likely_real` (1.5)**, `spoof_traces=0.0`,
      `abi_translation=0.0`, **ADT offline `0 low_risk`**.
- **Follow-ups:** Phase 3 optional WebUI over `droidfackerd` JSON contracts, and re-verify against `droidtells`
  once its M2 GPU/sensor/hardware collectors land.

### Phase 1.5: Native SUSFS v2.3.0 supercalls, JNI ABI sync, and `dl_iterate_phdr` translator GOT hook

- **What:** Completed Phase 1.5 on branch `feat/phase1.5-susfs-zygisk`, bringing both `droidtells`
  `universal` and `armOnly` flavors on an x86_64 API 36.0 AVD down to `likely_real (1.5)` and
  `ADT offline: 0 low_risk` (matching real Xiaomi 12 / Pixel 7 ground-truth scores):
  - `crates/df-vfs/src/susfs.rs`: Replaced `ksud susfs` CLI calls with native Rust SUSFS v2.3.0 kernel
    supercalls (`syscall(SYS_reboot, 0xDEADBEEF, 0xFAFAFAFA, cmd_id, &mut payload)`), supporting
    `SHOW_VERSION`, `SHOW_VARIANT`, `SHOW_ENABLED_FEATURES`, `SET_UNAME`,
    `HIDE_SUS_MNTS_FOR_NON_SU_PROCS`, `ADD_SUS_MAP` (hides `/system/lib64/libndk_translation.so`), and
    `ADD_SUS_PATH`, with unit tests verifying every `#[repr(C)]` struct size & `err` offset against
    `susfs_supercall.c`'s `BUILD_BUG_ON` assertions.
  - `crates/df-zygisk/src/zygisk_abi.rs` & `elf_got.rs`:
    - Added JNI alignment of `Build.SUPPORTED_ABIS` / `SUPPORTED_64_BIT_ABIS` / `SUPPORTED_32_BIT_ABIS`
      (verified against NDK `jni.h` vtable indices) to match `ro.product.cpu.abilist = arm64-v8a`.
    - Added in-process `dl_iterate_phdr` ELF64 GOT patcher (`elf_got.rs`) targeting `uname` and `syscall`
      inside `libndk_translation*.so` / `libhoudini*.so` during `postAppSpecialize` for ARM guest processes
      (`instruction_set == "arm64"` / `"arm"`), working even after SUSFS `add_sus_map` hides the translator
      from `/proc/self/maps`, while never touching `libc.so` or storing `ApiTable` past specialization.
  - `crates/df-cli/src/{config,main}.rs` & `module/config.toml`: Enabled `spoof_supported_abis_jni = true`
    by default and serialized `abilist64` / `abilist32` into `zygisk.json`.
  - Recorded SUSFS supercall ABI notes in `docs/notes/environment.md` and full Phase 1.5 live AVD results
    in `docs/notes/avd-phase1-results.md`.
- **Why:** Eliminate the last three `abi_translation` tells (`mixed_arm_x86_abis`, `translator_mapped`,
  `isa_kernel_mismatch`) plus kernel `uname.release` and mount hiding on x86_64 AVDs without COW property
  areas or `libc.so` hooks.
- **Where:** `crates/df-vfs/src/susfs.rs`, `crates/df-zygisk/src/{lib,policy,zygisk_abi,elf_got}.rs`,
  `crates/df-cli/src/{config,main}.rs`, `module/config.toml`, `docs/notes/environment.md`,
  `docs/notes/avd-phase1-results.md`, `CHANGELOG.md`. Branch `feat/phase1.5-susfs-zygisk`.
- **Verified:**
  - `cargo clippy --workspace --all-targets --offline -- -D warnings` → 0 warnings.
  - `cargo test --workspace --offline` → 21/21 passed (including SUSFS kernel ABI layout checks).
  - `python scripts/build.py --offline` → 0 warnings (`arm64-v8a` + `x86_64`), all 4 ELFs 16 KB aligned.
  - Live throwaway API 36.0 AVD (`kernelsu-next-susfs-v3.4.2-110-g2eed7e95` + `Zygisk-Next 1.5.3` +
    `droidfacker-v0.1.0.zip`, AVD deleted after run, 0 stray emulator/qemu processes):
    - SUSFS `set_uname`, `hide_sus_mnts_for_non_su_procs(true)`, `add_sus_map(/system/lib64/libndk_translation.so)`
      all succeeded (`warnings: []`).
    - `droidfackerd audit` → **353 / 353 property areas clean, 0 failed**.
    - `droidtells` `universal`: **`likely_real` (1.5)**, `abi_translation = 0.0`, **ADT offline `0 low_risk`**.
    - `droidtells` `armOnly`: **`likely_real` (1.5)**, `abi_translation = 0.0` (`native.uname.machine = aarch64`,
      `native.maps.translators = []`), **ADT offline `0 low_risk`**.
- **Follow-ups:** Begin Phase 2 (`gpu` Vulkan/GLES, `sensors` MEMS noise & timestamp jitter, and
  `hardware_specs` `/proc/meminfo` + `/proc/cpuinfo` via SUSFS `CMD_SUSFS_OPEN_REDIRECT` & `df-zygisk`).

### Live API 36.0 AVD verification & AOSP `property_info` / SUSFS script fixes

- **What:** Fixed two real-world issues discovered on the first live throwaway API 36.0 `kernelsu-next-susfs`
  AVD run and recorded the empirical Phase 1 results (branch `fix/phase1-avd-findings`):
  - `crates/df-prop/src/property_info.rs`: Fixed `PropertyInfoDb` to match AOSP `property_info_parser.{h,cpp}`
    verbatim (`prefix_entries` and `exact_match_entries` are `uint32_t[]` arrays of offsets to `PropertyEntry`,
    not inline structs, and `check_prefix_match` runs at every node along the trie walk).
  - `module/{customize,post-fs-data,service}.sh`: Switched from BusyBox `mkdir`/`cp` to Android Toybox
    `/system/bin/mkdir -p` and `/system/bin/cp` (BusyBox `mkdir -p` fails with `EINVAL` on `/` when
    `susfs_guard_lkm` is loaded), added self-healing config/profile init, and logged directly to
    `$MODDIR/{post-fs-data,service}.log`.
  - Recorded host/AVD quirks in `docs/notes/environment.md` and full before/after `droidtells` + ADT
    measurements in `docs/notes/avd-phase1-results.md`.
- **Why:** Ensure `df-prop` routing and module boot scripts work reliably on real Android 16 AVDs with
  KernelSU-Next + SUSFS v2.3.0.
- **Where:** `crates/df-prop/src/property_info.rs`, `module/customize.sh`, `module/post-fs-data.sh`,
  `module/service.sh`, `docs/notes/environment.md`, `docs/notes/avd-phase1-results.md`, `CHANGELOG.md`.
  Branch `fix/phase1-avd-findings`.
- **Verified:**
  - `cargo clippy --workspace --all-targets --offline -- -D warnings` → 0 warnings.
  - `cargo test --workspace --offline` → 19/19 passed.
  - `python scripts/build.py --offline` → 0 warnings (`arm64-v8a` + `x86_64`), all 4 ELFs 16 KB aligned.
  - Throwaway API 36.0 `kernelsu-next-susfs` AVD live boot test (AVD deleted after run, 0 leftover
    emulator/qemu processes):
    - `apply-boot` set 70 props across 8 areas + synced & RO bind-mounted `/system/build.prop` (12 keys).
    - `apply-late` (`hybrid`) set 11 props + deleted 3 native-bridge props; `armOnly` still ran cleanly.
    - `droidfackerd audit` → **353 / 353 property areas clean, 0 failed**.
    - `droidtells` M1: `native_bridge_props` eliminated; ADT offline dropped from `review (4.0)` to
      `low_risk (2.0)`.
- **Follow-ups:** Implement native Rust SUSFS v2.3.0 supercalls in `df-vfs/src/susfs.rs` (`set_uname`,
  `add_sus_mount`, `add_sus_map`), resolve `Build.SUPPORTED_ABIS` caching for `mixed_arm_x86_abis`, and
  verify `df-zygisk` with a Zygisk loader on API 36.0 AVD.

### Phase 1: Rust Cargo workspace, pristine prop engine, VFS/SUSFS, Zygisk v4, and module packager

- **What:** Implemented the complete Phase 1 on-device KernelSU/Magisk module workspace on branch
  `feat/phase1-core`:
  - `crates/df-profile`: TOML profile schema, 8-field fingerprint parser, AOSP build-ID and release↔SDK
    helpers, strict `build_coherence v2` pre-flight validator (all M2a rules + `vendor_api_after_first_api`
    + live `SDK_INT` match), full-partition property expansion (`expand_boot_props`, `expand_late_abi_props`,
    `expand_system_build_prop_overrides`).
  - `crates/df-prop`: Pure Rust Bionic `/dev/__properties__/` engine — `PropertyInfoDb` binary trie parser
    (`/dev/__properties__/property_info`), `PropAreaView` (short & long properties), `PropAreaBuilder`
    (pristine full-arena compaction: `header.serial = 0`, zeroed 92-byte `dirty_backup_area`, `ro.*`
    counter = 0 and strictly zero-padded value tails, balanced BST ordered by `cmp_prop_name`, zero holes,
    zero empty trie leaves), `PropStore` (in-place inode-preserving rebuild + Android 14+
    `appcompat_override/` dual-write), and `audit_area` forensic self-auditor mirroring `droidtells`
    `spoof_traces`.
  - `crates/df-vfs`: Deterministic `/system/build.prop` patcher + SELinux `u:object_r:system_file:s0`
    bind-mount helper and `susfs_guard_lkm` adapter (`set_uname`, `add_sus_mount`, `add_sus_map` for
    `libndk_translation.so`/`libhoudini.so`, `add_sus_path` with graceful fallback).
  - `crates/df-cli` (`droidfackerd`): Single CLI binary with `--json` output (`validate`, `expand`,
    `apply-boot`, `apply-late`, `audit`, `prop get|set|del`, `status`) and `/data/adb/droidfacker/config.toml`
    runtime configuration (`abi_mode = auto|off|boot|hybrid`).
  - `crates/df-zygisk`: Dual-ABI (`arm64-v8a` + `x86_64`) Zygisk v4 cdylib (`libdroidfacker.so`) with zero
    COW prop areas and zero `libc` property hooks; unloads cleanly (`DLCLOSE_MODULE_LIBRARY`) in
    non-targeted processes and PLT-hooks `uname` in targeted app libraries to resolve `isa_kernel_mismatch`.
  - `module/`: KernelSU/Magisk module scripts (`module.prop`, `config.toml`, `customize.sh`,
    `post-fs-data.sh`, `service.sh`) with LF enforcement.
  - `scripts/build.py` & `.github/workflows/ci.yml`: Dual-ABI cross-compiler (`aarch64-linux-android` +
    `x86_64-linux-android`), pure-Python ELF64 `PT_LOAD p_align >= 0x4000` (16 KB) verifier, and zip
    packager (`dist/droidfacker-v0.1.0.zip`).
  - Updated `docs/notes/environment.md` with MSVC BuildTools (`14.44.35207`) + Windows SDK (`10.0.26100.0`)
    sandbox linker note and pyenv Python 3.13.2 path; updated `README.md` with build and CLI usage.
- **Why:** Deliver the Phase 1 foundation targeting `droidtells`'s `build_coherence` (v1 + v2),
  `spoof_traces`, and `abi_translation` families across both `arm64-v8a` and `x86_64` AVDs (4 KB and 16 KB
  page sizes).
- **Where:** `Cargo.toml`, `Cargo.lock`, `.cargo/config.toml`, `crates/df-profile/`, `crates/df-prop/`,
  `crates/df-vfs/`, `crates/df-cli/`, `crates/df-zygisk/`, `module/`, `scripts/build.py`,
  `.github/workflows/ci.yml`, `README.md`, `docs/notes/environment.md`, `CHANGELOG.md`. Branch
  `feat/phase1-core`.
- **Verified:**
  - `cargo clippy --workspace --all-targets --offline -- -D warnings` → 0 warnings.
  - `cargo test --workspace --offline` → 19/19 tests pass (`df-profile`: 9, `df-prop`: 7, `df-vfs`: 1,
    `df-zygisk`: 2).
  - `droidfackerd validate` CLI passed on `pixel7-api36.toml` (SDK 36), `pixel7-api37.toml` (SDK 37), and
    `xiaomi12-api35.toml` (SDK 35).
  - `python scripts/build.py --offline` (NDK `30.0.16138531`) → 0 warnings for both `aarch64-linux-android`
    and `x86_64-linux-android`; all 4 ELFs verified `PT_LOAD p_align=[0x4000, 0x4000, 0x4000, 0x4000]`;
    packed `dist/droidfacker-v0.1.0.zip` (1,379,415 bytes).
- **Follow-ups:** End-to-end live AVD test on a throwaway API 36.0 `kernelsu-next-susfs` x86_64 AVD (run
  `droidfackerd audit`, measure `droidtells` `universal` and `armOnly` before/after scores, record
  empirical `post-fs-data` vs `service` ABI timing observations in `docs/notes/`), then begin Phase 2
  (`gpu`, `sensors`, `hardware_specs`).

### Bootstrap repository docs, design spec, environment notes, and reference profiles

- **What:** Created the initial documentation and planning foundation for `droidfacker`:
  - `AGENTS.md` and `CLAUDE.md` defining documentation paths, mandatory change/fact recording, multi-agent
    worktree rules, scope guardrails, and AVD/git rules.
  - `docs/design.md` specifying the pure on-device KernelSU/Magisk Rust Cargo workspace architecture
    (`df-profile`, `df-prop`, `df-vfs`, `df-cli`, `df-zygisk`), Phase 1/2/3 roadmap, attack-defense mapping
    against `droidtells` M1 + M2a + planned M2b/M2c, and the 9 pristine `prop_area` invariants.
  - `docs/notes/environment.md` capturing host toolchain facts (Windows + Android NDK versions + Docker
    Desktop policy), `avd-kernelsu-x86_64` platform/SUSFS details, and redacted real-device & AVD baseline
    reference data from `droidtells`.
  - `docs/notes/reference-projects.md` summarizing extracted mechanisms and rejected anti-patterns from
    `Seyud/device_faker`, `Enginex0/resetprop-rs`, `Pixel-Props/sensitive-props`, and `eltavine/Duck-ToolBox`.
  - Reference profiles `profiles/pixel7-api36.toml` (official Pixel 7 Android 16 `BP2A.250605.031.A2`),
    `profiles/pixel7-api37.toml` (observed Pixel 7 Android 17 `CP3A.261005.002.A1` with factory
    `first_api_level = 33`), and `profiles/xiaomi12-api35.toml` (stock Xiaomi 12 Android 15), plus
    `README.md`, `.gitignore`, and `.gitattributes` (LF enforcement).
- **Why:** Establish a shared source of truth before writing Rust crates so future sessions and parallel
  agents do not re-investigate the host environment, real-device baselines, or upstream reference repos.
- **Maintainer decisions (2026-12-04):**
  - Pure on-device KernelSU/Magisk module (no host-side spoofing wrapper).
  - Rust Cargo workspace (dual-ABI `arm64-v8a` + `x86_64`), CLI + TOML first, WebUI deferred.
  - Phased delivery: Phase 1 targets `build_coherence v2`, `spoof_traces`, and `abi_translation`; Phase 2
    targets `gpu`, `sensors`, and `hardware_specs`.
  - Created public remote `leemikepop/droidfacker`; installed Rust 1.100.1 natively on Windows with
    `aarch64-linux-android` and `x86_64-linux-android` targets; Docker Desktop is available and agents
    may start it if not running.
  - Profiles must be backed by real observed or official factory firmware builds (removed initial synthetic
    Pixel 8 placeholder).
- **Where:** `AGENTS.md`, `CLAUDE.md`, `CHANGELOG.md`, `README.md`, `.gitignore`, `.gitattributes`,
  `docs/design.md`, `docs/notes/environment.md`, `docs/notes/reference-projects.md`, `profiles/`.
- **Verified:** Verified `rustc 1.100.1`, `cargo 1.100.1`, `aarch64-linux-android` and `x86_64-linux-android`
  targets, `gh auth status`, and remote repo creation `https://github.com/leemikepop/droidfacker`.
- **Follow-ups:** Implement Phase 1 crates (`df-profile`, `df-prop`, `df-vfs`, `df-cli`, `df-zygisk`) on
  branch `feat/phase1-core` with `cargo test`, `clippy`, and dual-ABI 16 KB aligned Android builds.
