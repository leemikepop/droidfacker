# droidfacker

Pure on-device KernelSU / Magisk module (Rust Cargo workspace, dual-ABI `arm64-v8a` + `x86_64`, 16 KB page-size aligned) designed to make Android Virtual Devices (AVDs) present a coherent, real-device identity and environment — built specifically as the adversarial counterpart to `droidtells`.

> **Research & testing scope**: `droidfacker` is developed to red-team and harden `droidtells` on local AVDs (both `arm64-v8a` and `x86_64`, including `avd-kernelsu-x86_64`). It does not handle leaked keyboxes or hardware key attestation forgery.

## Documentation & Records

- [docs/design.md](docs/design.md) — Complete threat model, architecture, and Phase 1/2/3 plan.
- [docs/notes/environment.md](docs/notes/environment.md) — Host toolchain, AVD/SUSFS notes, and redacted real-device baselines.
- [docs/notes/avd-phase1-results.md](docs/notes/avd-phase1-results.md) — Live API 36.0 AVD Phase 1 / 1.5 verification results.
- [docs/notes/avd-phase2-results.md](docs/notes/avd-phase2-results.md) — Live API 36.0 AVD Phase 2 verification results (procfs `open_redirect`, battery, GPU, sensors).
- [docs/notes/reference-projects.md](docs/notes/reference-projects.md) — Analysis of `device_faker`, `resetprop-rs`, `sensitive-props`, and `Duck-ToolBox`.
- [CHANGELOG.md](CHANGELOG.md) — Chronological record of every change and verification run.
- [AGENTS.md](AGENTS.md) — Maintainer rules and multi-agent workflow conventions.

## Architecture Overview

| Crate / Component | Role |
| :--- | :--- |
| `crates/df-profile` | TOML device profile schema, full-partition property expansion, and pre-flight `build_coherence` v2 validator |
| `crates/df-prop` | Pure Rust Bionic `/dev/__properties__/` parser, pristine arena rebuilder/compactor (`counter=0`, zero-padded tail, zero holes, `appcompat_override` sync), and self-audit CLI |
| `crates/df-vfs` | Consistent `/system/build.prop` bind-mount, `/proc/{cpuinfo,meminfo}` & cpufreq staging, realistic battery state, and native SUSFS v2.3.0 supercalls (including `open_redirect`) |
| `crates/df-cli` (`droidfackerd`) | Single dual-arch static CLI binary with TOML config & structured JSON output (status, profiles, config get/set, audit, logs) |
| `crates/df-zygisk` | Dual-arch Zygisk v4 module (pure GOT/PLT, zero inline/`libc.so` hooks): `abi_translation`, Vulkan/GLES GPU identity, and MEMS sensor micro-noise/jitter |
| `module/` | KernelSU / Magisk module scripts (`customize.sh`, `post-fs-data.sh`, `service.sh`, `module.prop`) + zero-dependency WebUI (`module/webroot/`) |
| `profiles/` | Reference real-device TOML profiles matched to AVD Android API levels |

## Build & Test

Requires Rust (`aarch64-linux-android` and `x86_64-linux-android` targets), Android NDK (r27+/r28+/r30+), and Python 3.10+.

```sh
# Host unit tests & lint
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings

# Cross-compile arm64-v8a + x86_64 release binaries, verify 16 KB ELF alignment, and pack module zip
python scripts/build.py
```

The installable KernelSU / Magisk module zip lands at `dist/droidfacker-v0.1.0.zip`.

### On-device CLI (`droidfackerd`)

```sh
# Validate a profile against build_coherence v2 rules
droidfackerd validate /data/adb/droidfacker/profiles/pixel7-api36.toml --sdk 36

# Forensic spoof_traces self-audit on /dev/__properties__
droidfackerd audit --json

# Check live SDK, arch, active profile, effective ABI mode, and SUSFS status
droidfackerd status --json

# List profiles validated against live SDK, or update config.toml atomically
droidfackerd profiles list --json
droidfackerd config get --json
droidfackerd config set --profile pixel7-api36 --spoof-gpu true --json

# Inspect compact audit summary or boot/service logs (used by KernelSU WebUI)
droidfackerd audit --summary --json
droidfackerd logs --json
```

### KernelSU / APatch / MMRL WebUI

Opening the module's WebUI button in KernelSU / KernelSU-Next / APatch / MMRL loads `webroot/index.html`, a zero-dependency interface backed exclusively by `droidfackerd --json` (Dashboard, Profiles, Settings, Forensic Audit & Logs). Opening `module/webroot/index.html` in a desktop browser automatically runs in offline Preview Mode.

## Roadmap

- **Phase 1 & 1.5 (Done)**: Counter `build_coherence` (v1 + v2), `spoof_traces` (all 7 checks), and `abi_translation` (both `arm64-v8a` and `x86_64` AVDs, `universal` + `armOnly` flavors).
- **Phase 2 (Done)**: Counter `gpu` (Vulkan/GLES), `sensors` (MEMS accelerometer/gyro/magnetometer micro-noise & monotonic timestamp jitter), `hardware_specs` (`/proc/meminfo`, `/proc/cpuinfo`, `cpuinfo_max_freq` via SUSFS `open_redirect`), and emulator battery signatures (`always_full_charging_battery`) — all on-device with zero inline hooks.
- **Phase 3 (Done)**: Zero-dependency KernelSU / Magisk WebUI (`module/webroot/`) built strictly over `droidfackerd --json` contracts with live profile switching, settings management, forensic audit summary, and log viewer.
