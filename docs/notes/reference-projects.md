# Reference Projects Investigation Notes

Research conducted 2026-12-04 on the four upstream projects selected as references for `droidfacker`.
Recorded here so future agents do not need to re-survey them.

---

## 1. `Enginex0/resetprop-rs`
- **URL**: `https://github.com/Enginex0/resetprop-rs`
- **Language / Targets**: Pure Rust standalone binary (~320 KB) and embeddable crate; supports `aarch64`,
  `x86_64`, `armv7`, `x86` with no Magisk or forked bionic dependency.
- **Key Mechanisms**:
  - Direct parsing and manipulation of `/dev/__properties__/` shared-memory `prop_area` files.
  - `--stealth`: writes property without bumping global serial / futex wake.
  - `--nuke`: count-preserving delete (substitutes a vocabulary word and compacts).
  - `--hexpatch-delete`: overwrites name bytes in-place (largely superseded by `--nuke`).
  - Android 14+ `/dev/__properties__/appcompat_override/` mirror detection and dual-writing.
- **What `droidfacker` extracts**:
  - Pure Rust direct Bionic `prop_area` + `property_info` binary manipulation, dual-arch (`aarch64` +
    `x86_64`), and `appcompat_override/` dual-writing.
- **Gaps vs `droidtells` `spoof_traces` that `droidfacker` fixes**:
  - Per `droidtells` analysis, `resetprop-rs` in-place writes can leave `ro.*` update counter `!= 0` (e.g. `2`)
    and unzeroed old value tail bytes (`value[len..92]`), `-d` leaves arena holes until compacted, and `--nuke`
    can create names that fail `property_info` libc routing.
  - `droidfacker`'s `df-prop` solves all of these via **full in-place arena rebuild/compaction** with
    `counter == 0`, strictly zero-padded tails, zero holes, zero empty leaves, `header.serial == 0`, zeroed
    dirty backup area, and strict `property_info` routing validation.

---

## 2. `Pixel-Props/sensitive-props`
- **URL**: `https://github.com/Pixel-Props/sensitive-props`
- **Type**: Systemless root module (Magisk / KernelSU / KernelSU-Next / APatch).
- **Key Mechanisms**:
  - Runs property overrides early in boot (`post-fs-data.sh` / `service.sh`) using `resetprop` / `resetprop-rs`
    instead of static `system.prop` (avoiding static file traces).
  - Targets boot-state and build integrity props: `ro.boot.verifiedbootstate`, `ro.boot.vbmeta.device_state`,
    `ro.boot.flash.locked`, `ro.build.tags`, `ro.build.type`, `ro.debuggable`, `ro.secure`, custom ROM strings.
- **What `droidfacker` extracts**:
  - `post-fs-data` execution timing (strictly pre-zygote so Java `Build.*`, native libc, raw `mmap`, and
    `getprop` all observe the same property state).
  - Comprehensive sensitive boot-state property set.
- **Gaps vs `droidtells` that `droidfacker` fixes**:
  - Must also rewrite all partition fingerprints/IDs (`system`, `system_ext`, `product`, `vendor`, `odm`,
    `*_dlkm`), `ro.board.*` / `ro.vendor.api_level`, and sync `/system/build.prop` via bind-mount.

---

## 3. `Seyud/device_faker`
- **URL**: `https://github.com/Seyud/device_faker`
- **Type**: Zygisk-based per-app device spoofing module (Rust + Zygisk + WebUI).
- **Key Mechanisms**:
  - Clean TOML template configuration (`/data/adb/device_faker/config/config.toml`) with `[templates.<name>]`,
    `packages = ["pkg", "pkg@userId"]`, and device fields (`manufacturer`, `brand`, `model`, `device`,
    `product`, `fingerprint`, `hardware`, `board`, `build_id`, `name`, `marketname`).
  - v1.5+ replaced global `resetprop` mode with a **COW (Copy-on-Write) process-private property area** engine
    plus JNI `Build` field spoofing and an optional `companion_resetprop` toggle.
  - Note: Upstream release binaries are **arm64-only** (do not run on x86_64 AVDs).
- **What `droidfacker` extracts**:
  - TOML profile/template configuration ergonomics and Rust Zygisk module structure (compiled for both
    `arm64-v8a` and `x86_64`).
- **What `droidfacker` deliberately REJECTS**:
  - **COW process-private property areas** and **JNI `Build` field writes**: `droidtells` `spoof_traces`
    catches COW immediately via `prop_read_paths_agree` (raw `mmap` of `/dev/__properties__` disagrees with
    libc/Java) and `prop_pointer_provenance` (`prop_info*` falls outside the shared RO `/dev/__properties__`
    mapping, plus an anonymous mapping starts with magic `0x504f5250`).
  - Instead, `droidfacker` handles all properties cleanly via `df-prop` in `post-fs-data`, reserving
    `df-zygisk` strictly for non-property runtime tells (`uname`, maps fallback, Phase 2 GPU/Sensors/Hardware).

---

## 4. `eltavine/Duck-ToolBox`
- **URL**: `https://github.com/eltavine/Duck-ToolBox`
- **Type**: Unified root module (KernelSU / APatch / Magisk) with Full (Zygisk) and Lite (no Zygisk) editions.
- **Key Mechanisms**:
  - **Rust Cargo workspace** of focused crates compiled into a **single JSON CLI daemon (`duckd`)**.
  - Versioned JSON contracts decoupling the backend CLI from the Vue 3 / Vite / Tailwind WebUI.
  - Embeds `device_faker`-style TOML profiles/templates and interacts cleanly with SUSFS environments.
- **What `droidfacker` extracts**:
  - The Cargo workspace + single structured JSON CLI (`droidfackerd`) architecture, enabling CLI-first
    development and automated testing now, with a clean path to attach a WebUI in Phase 3 without rewriting
    the backend.

---

## 5. `net.wowsoftware.hidemyemulator` (Hide My Emulator + Proteus)
- **URL**: `https://modules.lsposed.org/module/net.wowsoftware.hidemyemulator/` /
  `https://github.com/Xposed-Modules-Repo/net.wowsoftware.hidemyemulator`
- **Type**: Closed-source, paid subscription LSPosed module (Android 9–16, 16 KB page-size support) with an
  optional companion Zygisk module (`proteus-v1.0-release.zip`) for deeper native checks.
- **Why live A/B benchmarking is not automated**:
  - Official README explicitly states there is no free tier: all protections remain locked until signing in
    with a paid HME account.
- **Architectural comparison vs `droidfacker`**:
  - **Framework footprint**: HME requires LSPosed / Vector (Java/ART hooking), which adds an extra framework
    surface that must itself be hidden. `droidfacker` requires **no LSPosed** — it runs purely via KernelSU /
    Magisk (`post-fs-data` pristine `/dev/__properties__/` arena compaction + `/system/build.prop` bind-mount
    + native SUSFS v2.3.0 supercalls + lightweight pure-GOT/PLT Zygisk v4 module with zero COW prop areas,
    zero `libc.so` hooks, and zero inline `.text` hooks).
  - **Open-source & forensic auditability**: `droidfacker` is open-source, 100% offline, and ships a built-in
    forensic self-auditor (`droidfackerd audit`, verified 353/353 clean against `droidtells` `spoof_traces`).
- **Additional feature surfaces in HME worth considering for future `droidfacker` phases**:
  - Larger built-in device profile library (HME ships 24 models across Android 9–16; `droidfacker` currently
    ships 3 full-partition TOML profiles for API 35/36/37).
  - Sensor vendor/name sanitization (replacing `Goldfish*` sensor names alongside our MEMS noise & jitter).
  - Input device hardware names (`InputDevice` / `/dev/input/*`), camera count/facing alignment
    (`CameraManager`), baseband/radio/SIM/carrier/locale country presets, and hiding emulator-only system
    packages.
