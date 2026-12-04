// Zero-dependency KernelSU / KernelSU-Next / APatch / MMRL WebUI bridge for droidfackerd.
// Falls back to realistic offline demo data when opened in a desktop browser without window.ksu.

let callbackSeq = 0;

export function hasKsuBridge() {
  return typeof window !== "undefined" && typeof window.ksu?.exec === "function";
}

function shellQuote(arg) {
  return `'${String(arg).replace(/'/g, "'\\''")}'`;
}

export function execRoot(command) {
  return new Promise((resolve, reject) => {
    if (!hasKsuBridge()) {
      reject(new Error("KernelSU JS bridge unavailable"));
      return;
    }
    const cbName = `__df_cb_${Date.now()}_${++callbackSeq}`;
    window[cbName] = (errno, stdout, stderr) => {
      delete window[cbName];
      resolve({
        errno: Number(errno),
        stdout: String(stdout ?? ""),
        stderr: String(stderr ?? ""),
      });
    };
    try {
      window.ksu.exec(command, "{}", cbName);
    } catch (err) {
      delete window[cbName];
      reject(err);
    }
  });
}

export async function runDroidfackerd(args) {
  if (!hasKsuBridge()) {
    return mockDroidfackerd(args);
  }
  const quoted = args.map(shellQuote).join(" ");
  const cmd =
    `BIN=/data/adb/modules/droidfacker/bin/arm64-v8a/droidfackerd; ` +
    `[ "$(uname -m)" = "x86_64" ] && BIN=/data/adb/modules/droidfacker/bin/x86_64/droidfackerd; ` +
    `"$BIN" --json ${quoted}`;
  const res = await execRoot(cmd);
  if (res.errno !== 0) {
    const detail = (res.stderr || res.stdout || `exit ${res.errno}`).trim();
    throw new Error(detail);
  }
  return JSON.parse(res.stdout);
}

// --- Offline Browser Preview Mock State ---
const mockState = {
  config: {
    profile: "auto",
    profiles_dir: "/data/adb/droidfacker/profiles",
    runtime_dir: "/data/adb/droidfacker/runtime",
    abi_mode: "auto",
    sync_system_build_prop: true,
    enable_susfs: true,
    hide_translator_maps: true,
    spoof_proc_hw: true,
    spoof_battery: true,
    zygisk: {
      enabled: true,
      spoof_uname: true,
      spoof_supported_abis_jni: true,
      spoof_gpu: true,
      spoof_sensors: true,
      target_packages: [
        "io.leemikepop.droidtells",
        "io.leemikepop.droidtells.armonly",
      ],
    },
  },
  profiles: [
    {
      id: "pixel7-api36",
      name: "Google Pixel 7 (Android 16 / BP2A.250605.031.A2)",
      path: "/data/adb/droidfacker/profiles/pixel7-api36.toml",
      target_sdk: 36,
      arch: "arm64-v8a",
      brand: "google",
      model: "Pixel 7",
      device: "panther",
      fingerprint: "google/panther/panther:16/BP2A.250605.031.A2/13578606:user/release-keys",
      soc: "Google Tensor G2",
      gpu_name: "Mali-G710",
      ram_kb: 8192000,
      cpu_cores: 8,
      battery_level: 78,
      valid_for_live_sdk: true,
      issues: [],
      active: true,
    },
    {
      id: "pixel7-api37",
      name: "Google Pixel 7 (Android 17 / CP3A.261005.002.A1)",
      path: "/data/adb/droidfacker/profiles/pixel7-api37.toml",
      target_sdk: 37,
      arch: "arm64-v8a",
      brand: "google",
      model: "Pixel 7",
      device: "panther",
      fingerprint: "google/panther/panther:17/CP3A.261005.002.A1/16269273:user/release-keys",
      soc: "Google Tensor G2",
      gpu_name: "Mali-G710",
      ram_kb: 8192000,
      cpu_cores: 8,
      battery_level: 78,
      valid_for_live_sdk: false,
      issues: [{ code: "release_sdk_mismatch", message: "profile targets SDK 37, live AVD is SDK 36" }],
      active: false,
    },
    {
      id: "xiaomi12-api35",
      name: "Xiaomi 12 (Android 15 / GRF Android 12 vendor)",
      path: "/data/adb/droidfacker/profiles/xiaomi12-api35.toml",
      target_sdk: 35,
      arch: "arm64-v8a",
      brand: "Xiaomi",
      model: "2201123G",
      device: "cupid",
      fingerprint: "Xiaomi/cupid_global/cupid:15/AQ3A.250226.002/OS3.0.3.0.VLCTWXM:user/release-keys",
      soc: "Qualcomm SM8450",
      gpu_name: "Adreno (TM) 730",
      ram_kb: 8192000,
      cpu_cores: 8,
      battery_level: 76,
      valid_for_live_sdk: false,
      issues: [{ code: "release_sdk_mismatch", message: "profile targets SDK 35, live AVD is SDK 36" }],
      active: false,
    },
  ],
};

function mockDroidfackerd(args) {
  const [cmd, sub] = args;
  if (cmd === "status") {
    const resolved =
      mockState.config.profile === "auto"
        ? "pixel7-api36"
        : mockState.config.profile;
    return {
      version: "0.1.0",
      arch: "x86_64",
      live_sdk: 36,
      config_path: "/data/adb/droidfacker/config.toml",
      configured_profile: mockState.config.profile,
      resolved_profile_id: resolved,
      effective_abi_mode:
        mockState.config.abi_mode === "auto" ? "hybrid" : mockState.config.abi_mode,
      susfs: {
        loaded: true,
        version: "v2.3.0",
        variant: "GKI-LKM",
        features: [
          "CONFIG_KSU_SUSFS_SUS_MOUNT",
          "CONFIG_KSU_SUSFS_SPOOF_UNAME",
          "CONFIG_KSU_SUSFS_OPEN_REDIRECT",
          "CONFIG_KSU_SUSFS_SUS_MAP",
        ],
        proc_path_exists: true,
      },
      last_state_exists: true,
      live_model: "Pixel 7",
      live_fingerprint: "google/panther/panther:16/BP2A.250605.031.A2/13578606:user/release-keys",
      zygisk_enabled: mockState.config.zygisk.enabled,
    };
  }
  if (cmd === "profiles" && sub === "list") {
    const activeId =
      mockState.config.profile === "auto"
        ? "pixel7-api36"
        : mockState.config.profile;
    return mockState.profiles.map((p) => ({ ...p, active: p.id === activeId }));
  }
  if (cmd === "config" && sub === "get") {
    return structuredClone(mockState.config);
  }
  if (cmd === "config" && sub === "set") {
    for (let i = 2; i < args.length; i += 2) {
      const k = args[i];
      const v = args[i + 1];
      if (k === "--profile") mockState.config.profile = v;
      if (k === "--abi-mode") mockState.config.abi_mode = v;
      if (k === "--sync-system-build-prop") mockState.config.sync_system_build_prop = v === "true";
      if (k === "--enable-susfs") mockState.config.enable_susfs = v === "true";
      if (k === "--hide-translator-maps") mockState.config.hide_translator_maps = v === "true";
      if (k === "--spoof-proc-hw") mockState.config.spoof_proc_hw = v === "true";
      if (k === "--spoof-battery") mockState.config.spoof_battery = v === "true";
      if (k === "--zygisk-enabled") mockState.config.zygisk.enabled = v === "true";
      if (k === "--spoof-uname") mockState.config.zygisk.spoof_uname = v === "true";
      if (k === "--spoof-supported-abis-jni") mockState.config.zygisk.spoof_supported_abis_jni = v === "true";
      if (k === "--spoof-gpu") mockState.config.zygisk.spoof_gpu = v === "true";
      if (k === "--spoof-sensors") mockState.config.zygisk.spoof_sensors = v === "true";
      if (k === "--target-packages") {
        mockState.config.zygisk.target_packages = v
          .split(",")
          .map((s) => s.trim())
          .filter(Boolean);
      }
    }
    return {
      config: structuredClone(mockState.config),
      zygisk_policy_refreshed: true,
      reboot_required: true,
    };
  }
  if (cmd === "audit") {
    return {
      total_areas: 353,
      clean_areas: 353,
      failed_areas: 0,
      ok: true,
      failed_reports: [],
    };
  }
  if (cmd === "apply-late") {
    return { stage: "service", profile_id: "pixel7-api36", warnings: [] };
  }
  if (cmd === "logs") {
    return {
      runtime_dir: "/data/adb/droidfacker/runtime",
      post_fs_data_log: JSON.stringify({ stage: "post-fs-data", profile_id: "pixel7-api36", warnings: [] }, null, 2),
      service_log: JSON.stringify({ stage: "service", profile_id: "pixel7-api36", warnings: [] }, null, 2),
      state_json: JSON.stringify({ preview: true }, null, 2),
      zygisk_json: JSON.stringify(mockState.config.zygisk, null, 2),
    };
  }
  throw new Error(`Unsupported mock command: ${args.join(" ")}`);
}
