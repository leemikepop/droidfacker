# Changelog

Every committed change has an entry here (see [AGENTS.md](AGENTS.md#record-every-change-and-measured-fact)). Newest first.

## 2026-12-04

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
