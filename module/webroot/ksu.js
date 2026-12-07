// Zero-dependency KernelSU / KernelSU-Next / APatch / MMRL WebUI bridge for droidfackerd.
// Falls back to realistic offline demo data when opened in a desktop browser without window.ksu.

let callbackSeq = 0;

export function hasKsuBridge() {
  return typeof window !== "undefined" && typeof window.ksu?.exec === "function";
}

export function getAppIconUrl(pkg) {
  if (!hasKsuBridge()) return null;
  return `ksu://icon/${encodeURIComponent(pkg)}`;
}

function parseKsuJson(raw, fallback = []) {
  if (Array.isArray(raw)) return raw;
  if (typeof raw === "string" && raw.trim()) {
    try {
      return JSON.parse(raw);
    } catch {
      return fallback;
    }
  }
  return fallback;
}

const MOCK_INSTALLED_APPS = [
  { packageName: "com.eltavine.duckdetector", appLabel: "Duck Detector", isSystem: false, versionName: "1.4.2" },
  { packageName: "io.leemikepop.droidtells", appLabel: "DroidTells", isSystem: false, versionName: "0.1.0" },
  { packageName: "io.leemikepop.droidtells.armonly", appLabel: "DroidTells (armOnly)", isSystem: false, versionName: "0.1.0" },
  { packageName: "com.android.chrome", appLabel: "Chrome", isSystem: false, versionName: "131.0" },
  { packageName: "org.telegram.messenger", appLabel: "Telegram", isSystem: false, versionName: "11.5" },
  { packageName: "com.android.settings", appLabel: "Settings", isSystem: true, versionName: "16" },
  { packageName: "com.google.android.gms", appLabel: "Google Play services", isSystem: true, versionName: "25.40" },
  { packageName: "com.android.vending", appLabel: "Google Play Store", isSystem: true, versionName: "44.1" },
  { packageName: "com.android.systemui", appLabel: "System UI", isSystem: true, versionName: "16" },
];

/**
 * Lists installed Android packages with app labels and system flags.
 * Prefers native KernelSU WebUI APIs (`ksu.listUserPackages`, `ksu.listSystemPackages`,
 * `ksu.getPackagesInfo`), falling back gracefully to `pm list packages` over `ksu.exec`.
 */
export async function listInstalledApps({ includeSystem = false } = {}) {
  if (!hasKsuBridge()) {
    return MOCK_INSTALLED_APPS.filter((a) => includeSystem || !a.isSystem);
  }

  const ksu = window.ksu;
  const userSet = new Set();
  const sysSet = new Set();

  if (typeof ksu.listUserPackages === "function") {
    for (const p of parseKsuJson(ksu.listUserPackages())) userSet.add(p);
    if (includeSystem && typeof ksu.listSystemPackages === "function") {
      for (const p of parseKsuJson(ksu.listSystemPackages())) sysSet.add(p);
    }
  } else {
    const uRes = await execRoot("pm list packages -3 2>/dev/null");
    for (const line of uRes.stdout.split(/\r?\n/)) {
      const m = line.trim().match(/^package:(.+)$/);
      if (m) userSet.add(m[1].trim());
    }
    if (includeSystem) {
      const sRes = await execRoot("pm list packages -s 2>/dev/null");
      for (const line of sRes.stdout.split(/\r?\n/)) {
        const m = line.trim().match(/^package:(.+)$/);
        if (m) sysSet.add(m[1].trim());
      }
    }
  }

  const allPkgs = Array.from(new Set([...userSet, ...sysSet]));
  const infoMap = new Map();

  if (typeof ksu.getPackagesInfo === "function" && allPkgs.length > 0) {
    // Batch in chunks of 60 so large system app lists stay fast and within WebView bridge limits.
    for (let i = 0; i < allPkgs.length; i += 60) {
      const slice = allPkgs.slice(i, i + 60);
      try {
        const infos = parseKsuJson(ksu.getPackagesInfo(JSON.stringify(slice)));
        for (const item of infos) {
          const name = item?.packageName;
          if (!name) continue;
          infoMap.set(name, {
            packageName: name,
            appLabel: item.appLabel || item.label || name,
            versionName: item.versionName || "",
            isSystem: typeof item.isSystem === "boolean" ? item.isSystem : sysSet.has(name) && !userSet.has(name),
          });
        }
      } catch {
        // Ignore partial chunk failures; fallback entries are created below.
      }
    }
  }

  return allPkgs.map((pkg) => {
    const info = infoMap.get(pkg);
    if (info) return info;
    return {
      packageName: pkg,
      appLabel: pkg,
      versionName: "",
      isSystem: sysSet.has(pkg) && !userSet.has(pkg),
    };
  });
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
  susfs: {
    rawLines: [
      "# User SUSFS rules (Preview Mode)",
      "add_sus_path_loop /data/local/tmp/frida-server",
      "#off add_sus_path /sdcard/TWRP",
      "hide_sus_mnts_for_non_su_procs 1",
    ],
    settings: {
      hide_sus_mnts: true,
      enable_log: false,
      avc_spoof: true,
      uname_release: "6.1.162-android14-11-g9dd05ae3a1de-ab16261587",
      uname_version: "#1 SMP PREEMPT Thu Jan 1 00:00:00 UTC 2026",
      bootconfig_preview: "androidboot.verifiedbootstate = \"green\"\nandroidboot.vbmeta.device_state = \"locked\"",
    },
    externalPaths: ["/data/local/tmp/external_probe"],
    hideMountsPrefixes: ["/data/adb/"],
    hideModulesNames: ["susfs_guard_lkm"],
  },
};

function buildMockSusfsInspect() {
  const rules = [];
  mockState.susfs.rawLines.forEach((raw, idx) => {
    const trimmed = raw.trim();
    if (!trimmed || (trimmed.startsWith("#") && !trimmed.startsWith("#off "))) return;
    const enabled = !trimmed.startsWith("#off ");
    const body = enabled ? trimmed : trimmed.slice(5).trim();
    const parts = body.split(/\s+/);
    const cmd = parts[0];
    let category = "setting";
    if (cmd.includes("path")) category = "path";
    else if (cmd.includes("map")) category = "map";
    else if (cmd.includes("kstat")) category = "kstat";
    else if (cmd.includes("redirect")) category = "open_redirect";
    rules.push({
      id: `user-L${idx + 1}`,
      category,
      command: cmd,
      display: parts.slice(1).join(" "),
      state: enabled ? "saved_active" : "saved_disabled",
      source: "user",
      line_no: idx + 1,
      enabled,
      error_detail: null,
      can_delete_live: enabled && cmd !== "set_cmdline_or_bootconfig",
      reboot_to_undo: cmd === "set_cmdline_or_bootconfig",
      adopt_rule: null,
      live_delete_kind: null,
      live_delete_target: null,
    });
  });

  rules.push(
    {
      id: "builtin-map-ndk",
      category: "map",
      command: "add_sus_map",
      display: "/system/lib64/libndk_translation.so",
      state: "builtin",
      source: "droidfacker",
      line_no: null,
      enabled: true,
      error_detail: null,
      can_delete_live: false,
      reboot_to_undo: false,
      adopt_rule: null,
      live_delete_kind: null,
      live_delete_target: null,
    },
    {
      id: "builtin-redir-cpuinfo",
      category: "open_redirect",
      command: "add_open_redirect",
      display: "/proc/cpuinfo -> /dev/.df_proc/cpuinfo (uid=3)",
      state: "builtin",
      source: "droidfacker",
      line_no: null,
      enabled: true,
      error_detail: null,
      can_delete_live: false,
      reboot_to_undo: false,
      adopt_rule: null,
      live_delete_kind: null,
      live_delete_target: null,
    },
    {
      id: "ours-susfs-path",
      category: "path",
      command: "susfs_self_protect",
      display: "/proc/susfs_path",
      state: "system_ours",
      source: "susfs_ours",
      line_no: null,
      enabled: true,
      error_detail: null,
      can_delete_live: false,
      reboot_to_undo: false,
      adopt_rule: null,
      live_delete_kind: null,
      live_delete_target: null,
    }
  );

  for (const ep of mockState.susfs.externalPaths) {
    rules.push({
      id: `ext-path-${ep}`,
      category: "path",
      command: "add_sus_path",
      display: ep,
      state: "active_unsaved",
      source: "external",
      line_no: null,
      enabled: true,
      error_detail: null,
      can_delete_live: true,
      reboot_to_undo: false,
      adopt_rule: `add_sus_path ${ep}`,
      live_delete_kind: "path",
      live_delete_target: ep,
    });
  }

  return {
    status: {
      loaded: true,
      version: "v2.3.0",
      variant: "GKI-LKM",
      features: [
        "CONFIG_KSU_SUSFS_SUS_PATH",
        "CONFIG_KSU_SUSFS_SUS_MOUNT",
        "CONFIG_KSU_SUSFS_SUS_KSTAT",
        "CONFIG_KSU_SUSFS_SPOOF_UNAME",
        "CONFIG_KSU_SUSFS_OPEN_REDIRECT",
        "CONFIG_KSU_SUSFS_SUS_MAP",
      ],
      proc_path_exists: true,
      lkm_module_loaded: true,
      module_card_description: "✅ SUSFS v2.3.0 loaded (a16-api36.0-6.6, post-fs-data)",
      boot_hook_dir_exists: true,
    },
    capabilities: { supercall: true, proc_inspect: true, boot_hook_dir: true },
    rules_path: "/data/adb/droidfacker/susfs.rules",
    apply_log_path: "/data/adb/droidfacker/runtime/susfs-apply.log",
    live_sdk: 36,
    kstat_layer_inactive: false,
    settings: structuredClone(mockState.susfs.settings),
    rules,
    parse_errors: [],
    advanced: {
      available: true,
      hide_mounts_prefixes: [...mockState.susfs.hideMountsPrefixes],
      hide_modules_names: [...mockState.susfs.hideModulesNames],
    },
    last_apply: {
      stage: "post-fs-data",
      timestamp_secs: Math.floor(Date.now() / 1000),
      total_attempted: 2,
      succeeded: 2,
      failed: 0,
      parse_errors: [],
      items: [],
    },
    presets: [
      {
        id: "avd_stealth_defaults",
        title_en: "Stealth Defaults (Mounts + AVC + Quiet Log)",
        title_zh: "基礎隱藏設定（隱藏掛載＋AVC 偽裝＋關閉日誌）",
        description_en: "Hides KernelSU mounts, spoofs su AVC denials, and disables verbose SUSFS kernel logs.",
        description_zh: "對一般 App 隱藏 KernelSU 掛載、將 su 的 AVC 記錄偽裝為 priv_app，並關閉多餘日誌。",
        rules: [
          { rule: "hide_sus_mnts_for_non_su_procs 1", reason: "Hide KernelSU bind-mounts" },
          { rule: "enable_avc_log_spoofing 1", reason: "Mask su in SELinux AVC denials" },
          { rule: "enable_log 0", reason: "Silence kernel diagnostic logs" },
        ],
      },
      {
        id: "hide_common_root_paths",
        title_en: "Hide Common Root / Toolkit Paths",
        title_zh: "隱藏常見 Root / 除錯工具路徑",
        description_en: "Adds non-failing loop rules for common recovery and Frida paths.",
        description_zh: "以 add_sus_path_loop 加入常見除錯與 Recovery 目錄。",
        rules: [
          { rule: "add_sus_path_loop /sdcard/TWRP", reason: "Hide TWRP folder" },
          { rule: "add_sus_path_loop /data/local/tmp/frida-server", reason: "Hide Frida binary" },
        ],
      },
    ],
    raw_rules_text: mockState.susfs.rawLines.join("\n") + "\n",
  };
}

function getOpt(args, flag) {
  const idx = args.indexOf(flag);
  return idx >= 0 && idx + 1 < args.length ? args[idx + 1] : null;
}

function mockSusfs(args) {
  const sub = args[1];
  if (sub === "inspect") return buildMockSusfsInspect();
  if (sub === "apply") {
    return { stage: getOpt(args, "--stage") || "manual", total_attempted: 2, succeeded: 2, failed: 0, items: [] };
  }
  if (sub === "add" || sub === "adopt") {
    const rule = getOpt(args, "--rule") || "";
    const expand = args.includes("--expand-sdcard");
    const m = expand && rule.match(/^(add_sus_path(?:_loop)?)\s+(\/(?:sdcard|storage\/emulated\/0|data\/media\/0)\/(.+))$/);
    if (m) {
      const cmdName = m[1];
      const rel = m[3].replace(/\/+$/, "");
      for (const p of [`/sdcard/${rel}`, `/storage/emulated/0/${rel}`, `/data/media/0/${rel}`]) {
        const line = `${cmdName} ${p}`;
        if (!mockState.susfs.rawLines.includes(line)) mockState.susfs.rawLines.push(line);
      }
      return { ok: true, action: sub, applied: args.includes("--apply"), message: `Added 3 storage views for ${rel}.` };
    }
    if (!mockState.susfs.rawLines.includes(rule)) mockState.susfs.rawLines.push(rule);
    return { ok: true, action: sub, applied: args.includes("--apply"), message: `Saved rule: ${rule}` };
  }
  if (sub === "scan-zygisk-maps") {
    const sample = [
      "/data/adb/modules/zygisksu/lib64/libzygisk.so",
      "/data/adb/modules/zygisksu/lib64/libpayload.so",
      "/data/adb/modules/zygisksu/lib64/libzn_loader.so",
    ];
    const save = args.includes("--save");
    let added = 0;
    const candidates = sample.map((p) => {
      const rule = `add_sus_map ${p}`;
      const already_saved = mockState.susfs.rawLines.includes(rule);
      if (save && !already_saved) {
        mockState.susfs.rawLines.push(rule);
        added += 1;
      }
      return { path: p, rule, already_saved };
    });
    return {
      ok: true,
      discovered_count: sample.length,
      added_count: added,
      applied_count: args.includes("--apply") ? added : 0,
      candidates,
      message: save ? `Saved ${added} new Zygisk map rule(s).` : `Found ${sample.length} Zygisk library map candidate(s).`,
    };
  }
  if (sub === "toggle") {
    const line = Number(getOpt(args, "--line")) - 1;
    const enabled = getOpt(args, "--enabled") === "true";
    if (line >= 0 && line < mockState.susfs.rawLines.length) {
      const cur = mockState.susfs.rawLines[line].replace(/^#off\s+/, "");
      mockState.susfs.rawLines[line] = enabled ? cur : `#off ${cur}`;
    }
    return { ok: true, action: "toggle", live_undone: !enabled, reboot_required: false, message: "Updated rule state." };
  }
  if (sub === "delete") {
    const line = Number(getOpt(args, "--line")) - 1;
    if (line >= 0 && line < mockState.susfs.rawLines.length) {
      mockState.susfs.rawLines.splice(line, 1);
    }
    return { ok: true, action: "delete", live_undone: true, reboot_required: false, message: "Deleted rule." };
  }
  if (sub === "delete-live") {
    const target = getOpt(args, "--target");
    mockState.susfs.externalPaths = mockState.susfs.externalPaths.filter((p) => p !== target);
    return { ok: true, action: "delete_live", live_undone: true, reboot_required: false, message: `Deleted live ${target}` };
  }
  if (sub === "set-raw") {
    const b64 = getOpt(args, "--content-b64") || "";
    const bytes = Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
    const text = new TextDecoder().decode(bytes);
    mockState.susfs.rawLines = text.replace(/\r\n/g, "\n").split("\n").filter((l, i, arr) => !(i === arr.length - 1 && l === ""));
    return { ok: true, action: "set_raw", message: "Saved validated rules." };
  }
  if (sub === "setting") {
    const key = getOpt(args, "--key");
    const val = getOpt(args, "--value");
    const val2 = getOpt(args, "--value2");
    if (key === "hide_mounts") mockState.susfs.settings.hide_sus_mnts = val === "1" || val === "true";
    if (key === "enable_log") mockState.susfs.settings.enable_log = val === "1" || val === "true";
    if (key === "avc_spoof") mockState.susfs.settings.avc_spoof = val === "1" || val === "true";
    if (key === "uname") {
      if (val && val !== "default") mockState.susfs.settings.uname_release = val;
      if (val2 && val2 !== "default") mockState.susfs.settings.uname_version = val2;
    }
    return { ok: true, action: "setting", applied: true, reboot_required: key === "bootconfig", message: `Updated ${key}.` };
  }
  if (sub === "advanced") {
    const kind = getOpt(args, "--kind");
    const op = getOpt(args, "--op");
    const val = getOpt(args, "--value");
    const list = kind === "hide_mounts" ? mockState.susfs.hideMountsPrefixes : mockState.susfs.hideModulesNames;
    if (op === "add" && val && !list.includes(val)) list.push(val);
    if (op === "del" && val) {
      const idx = list.indexOf(val);
      if (idx >= 0) list.splice(idx, 1);
    }
    if (op === "reset" && kind === "hide_mounts") {
      mockState.susfs.hideMountsPrefixes = ["/data/adb/"];
    }
    return { ok: true, action: "advanced", message: `Executed ${op} on ${kind}.` };
  }
  if (sub === "apply-preset") {
    const id = getOpt(args, "--id");
    const preset = buildMockSusfsInspect().presets.find((p) => p.id === id);
    if (preset) {
      for (const r of preset.rules) {
        if (!mockState.susfs.rawLines.includes(r.rule)) mockState.susfs.rawLines.push(r.rule);
      }
    }
    return { ok: true, action: "apply_preset", applied: true, message: `Added preset ${id}.` };
  }
  throw new Error(`Unsupported mock susfs command: ${args.join(" ")}`);
}

function mockDroidfackerd(args) {
  const [cmd, sub] = args;
  if (cmd === "susfs") {
    return mockSusfs(args);
  }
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
      susfs_apply_log: JSON.stringify(buildMockSusfsInspect().last_apply, null, 2),
      susfs_load_log: "[post-fs-data] Loaded susfs_guard_lkm (SUSFS v2.3.0)\n[hooks] post-fs-data\nhook 50-droidfacker.sh: start\nhook 50-droidfacker.sh: exit 0\n",
    };
  }
  throw new Error(`Unsupported mock command: ${args.join(" ")}`);
}
