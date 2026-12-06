# droidfacker

Pure on-device **KernelSU / Magisk** module (Rust Cargo workspace, dual-ABI `arm64-v8a` + `x86_64`, 16 KB page-size aligned, zero LSPosed required) that makes Android Virtual Devices (AVDs) present a coherent, forensically clean real-device identity and environment — built as the adversarial counterpart to `droidtells`.

> **Research & testing scope**: `droidfacker` is developed to red-team and harden `droidtells` on local AVDs (both `arm64-v8a` and `x86_64`, including `avd-kernelsu-x86_64`). It does **not** handle leaked keyboxes or hardware key attestation forgery.

---

## What It Spoofs (Modular Stack)

| Layer | Requirement | What It Covers |
| :--- | :--- | :--- |
| **Core (always on)** | KernelSU / KernelSU-Next / Magisk / APatch | Pristine `/dev/__properties__/` arena compaction in `post-fs-data` (all partitions, `build_coherence v2`, `counter=0`, zero-padded tails, `appcompat_override` sync, 0 `spoof_traces`), `/system/build.prop` RO bind-mount, realistic unplugged discharging battery state, and WebUI (`webroot/`). |
| **Kernel hiding (recommended)** | SUSFS v2.3.0 (`susfs_guard_lkm_avd`) | Native `reboot(2)` supercalls: `uname.release`, mount hiding, `sus_map` hiding of `libndk_translation.so`, and `open_redirect` for `/proc/cpuinfo`, `/proc/meminfo`, and `cpuinfo_max_freq` (unmounted apps only, with kernel reverse-disguise). |
| **Runtime hooks (optional)** | Zygisk / Zygisk-Next (v4) | Pure GOT/PLT hooks (zero COW prop areas, zero `libc.so` hooks, zero inline `.text` hooks): `Build.SUPPORTED_ABIS*` JNI sync, `uname().machine` for `armOnly` apps on x86_64 AVDs, Vulkan/GLES GPU identity, and MEMS sensor micro-noise & monotonic timestamp jitter. |

---

## Supported Environments & Bundled Profiles

- **Architectures**: `arm64-v8a` and `x86_64` (single dual-ABI zip, 16 KB ELF aligned).
- **Bundled real-device profiles** (auto-selected by live `ro.build.version.sdk` when `profile = "auto"`):
  - **Android 15 (API 35)**: `xiaomi12-api35` — Xiaomi 12 HyperOS (GRF Android 12 vendor)
  - **Android 16 (API 36)**: `pixel7-api36` — Google Pixel 7 (`BP2A.250605.031.A2`)
  - **Android 17 (API 37)**: `pixel7-api37` — Google Pixel 7 (`CP3A.261005.002.A1`)
  - Running another Android API level? Copy any profile in `/data/adb/droidfacker/profiles/*.toml`, adjust its `target_sdk` / build fields, validate it with `droidfackerd validate`, and select it in the WebUI.

---

## Quick Start (5 Minutes)

### 1. Get the Module Zip
- **Option A — Download prebuilt zip**: Grab `droidfacker-module-zip` from the latest green run in **GitHub Actions → CI** (or from **Releases** once published).
- **Option B — Build locally**: See [Build from Source](#build-from-source) to generate `dist/droidfacker-v0.1.0.zip`.

### 2. Prepare Your AVD
- Rooted AVD with **KernelSU / KernelSU-Next** (e.g., via `avd-kernelsu-x86_64` with `kernelsu-next-susfs`) or **Magisk**.
- *(Recommended for x86_64 AVDs)* Install **Zygisk-Next** (or another Zygisk v4 provider) and **SUSFS** (`susfs_guard_lkm_avd`) for full `armOnly` + GPU + sensor + `/proc` coverage.

### 3. Flash & Cold Restart
1. Push or copy `droidfacker-v0.1.0.zip` to the AVD and install it via **KernelSU / KernelSU-Next / Magisk Manager** (or CLI: `adb shell su -c '/data/adb/ksud module install /data/local/tmp/droidfacker-v0.1.0.zip'`).
2. **Cold restart** the AVD:
   - On Android Emulator, run `adb shell sync`, close the emulator cleanly, and start it again with `-no-snapshot-load` (in-guest `adb reboot` can hang on newer Android Emulator builds).

### 4. Configure via WebUI (No Command Line Needed)
1. Open **KernelSU / KernelSU-Next / APatch / MMRL → Modules → droidfacker → WebUI**.
2. **Dashboard**: Verify `Active Identity` (e.g. `Pixel 7`), `SUSFS v2.3.0`, and tap **Run Forensic Audit** (should report `353 / 353` clean).
3. **Profiles**: Keep `Auto (Match Live SDK)` or select a specific device profile.
4. **Settings → Target Packages**:
   - By default, Zygisk hooks target `io.leemikepop.droidtells` and `io.leemikepop.droidtells.armonly` (every other app unloads `libdroidfacker.so` immediately).
   - **Testing your own app?** Add its package name (one per line) or enter `*` to target all apps, then tap **Save Configuration**. Zygisk changes take effect on the **next launch** of that app (no reboot needed); profile or boot/SUSFS changes take effect after a cold restart.

> Tip: Opening [module/webroot/index.html](module/webroot/index.html) directly in a desktop browser runs in offline **Preview Mode** so you can explore the UI before flashing.

---

## Quick Verification & Troubleshooting

### Verify from `adb shell`
```sh
# 1. Check live spoofed identity
adb shell "getprop ro.product.model; getprop ro.build.fingerprint"

# 2. Run droidfackerd status & forensic audit as root
adb shell "su -c 'BIN=/data/adb/modules/droidfacker/bin/arm64-v8a/droidfackerd; [ \"\$(uname -m)\" = x86_64 ] && BIN=/data/adb/modules/droidfacker/bin/x86_64/droidfackerd; \"\$BIN\" status; \"\$BIN\" audit'"
```

### Common Questions
- **GPU / Sensor / `armOnly` `uname` hooks didn't apply to my app?**
  Make sure your app's package name is listed in **WebUI → Settings → Target Packages** (or `/data/adb/droidfacker/config.toml`), and force-stop + relaunch the app.
- **`no profile matching live SDK_INT=...` in `post-fs-data.log`?**
  Bundled profiles target API 35, 36, and 37. Add a matching `.toml` profile under `/data/adb/droidfacker/profiles/` or switch to an API 35/36/37 AVD.
- **How do I inspect boot logs?**
  Open **WebUI → Audit & Logs** to view `post-fs-data.log`, `service.log`, `state.json`, and `zygisk.json`, or run `droidfackerd logs --json`.
- **How do I uninstall cleanly?**
  Remove or disable `droidfacker` in your root manager and cold restart. No permanent changes are made to `/system` or the SDK `ramdisk.img`; optional user config lives at `/data/adb/droidfacker/`.

---

## On-Device CLI (`droidfackerd`)

Binary location on device:
- `arm64-v8a`: `/data/adb/modules/droidfacker/bin/arm64-v8a/droidfackerd`
- `x86_64`: `/data/adb/modules/droidfacker/bin/x86_64/droidfackerd`

```sh
# Set helper variable in a root shell (`adb shell` -> `su`)
DF=/data/adb/modules/droidfacker/bin/arm64-v8a/droidfackerd
[ "$(uname -m)" = "x86_64" ] && DF=/data/adb/modules/droidfacker/bin/x86_64/droidfackerd

# Status, profile discovery, and coherence validation
"$DF" status --json
"$DF" profiles list --json
"$DF" validate /data/adb/droidfacker/profiles/pixel7-api36.toml --sdk 36

# Read / update config.toml atomically (refreshes runtime/zygisk.json immediately)
"$DF" config get --json
"$DF" config set --profile pixel7-api36 --spoof-gpu true --target-packages com.example.app --json

# Forensic spoof_traces self-audit & boot/service logs
"$DF" audit --summary --json
"$DF" logs --json
```

---

## Build from Source

Requires Rust (`aarch64-linux-android` and `x86_64-linux-android` targets), Android NDK (r27+/r28+/r30+), and Python 3.10+.

```sh
# Host unit tests & lint
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings

# Cross-compile arm64-v8a + x86_64 release binaries, verify 16 KB ELF alignment, and pack module zip
python scripts/build.py
```

The installable KernelSU / Magisk module zip lands at `dist/droidfacker-v0.1.0.zip`.

---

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

## Documentation & Records

- [docs/design.md](docs/design.md) — Complete threat model, architecture, and Phase 1/2/3 specification.
- [docs/notes/environment.md](docs/notes/environment.md) — Host toolchain, AVD/SUSFS notes, and redacted real-device baselines.
- [docs/notes/avd-phase1-results.md](docs/notes/avd-phase1-results.md) — Live API 36.0 AVD Phase 1 / 1.5 verification results.
- [docs/notes/avd-phase2-results.md](docs/notes/avd-phase2-results.md) — Live API 36.0 AVD Phase 2 verification results (procfs `open_redirect`, battery, GPU, sensors).
- [docs/notes/reference-projects.md](docs/notes/reference-projects.md) — Analysis of `device_faker`, `resetprop-rs`, `sensitive-props`, `Duck-ToolBox`, and `Hide My Emulator`.
- [CHANGELOG.md](CHANGELOG.md) — Chronological record of every change and verification run.
- [AGENTS.md](AGENTS.md) — Maintainer rules and multi-agent workflow conventions.

## Roadmap

- **Phase 1 & 1.5 (Done)**: Counter `build_coherence` (v1 + v2), `spoof_traces` (all 7 checks), and `abi_translation` (both `arm64-v8a` and `x86_64` AVDs, `universal` + `armOnly` flavors).
- **Phase 2 (Done)**: Counter `gpu` (Vulkan/GLES), `sensors` (MEMS accelerometer/gyro/magnetometer micro-noise & monotonic timestamp jitter), `hardware_specs` (`/proc/meminfo`, `/proc/cpuinfo`, `cpuinfo_max_freq` via SUSFS `open_redirect`), and emulator battery signatures (`always_full_charging_battery`) — all on-device with zero inline hooks.
- **Phase 3 (Done)**: Zero-dependency KernelSU / Magisk WebUI (`module/webroot/`) built strictly over `droidfackerd --json` contracts with live profile switching, settings management, forensic audit summary, and log viewer.
