// Lightweight EN / 繁體中文 i18n dictionary (zero external dependencies).

const STORAGE_KEY = "df_webui_lang";

const DICT = {
  en: {
    lang_toggle: "繁中",
    btn_refresh: "Refresh",
    btn_close: "Close",
    btn_add_short: "Add",
    nav_home: "Home",
    nav_spoof: "Spoof",
    nav_susfs: "SUSFS",
    nav_diag: "Diagnostics",
    home_active_identity: "Active Identity",
    bento_profile: "Profile",
    bento_susfs: "SUSFS",
    bento_zygisk: "Zygisk",
    bento_audit: "Property Audit",
    sec_quick_actions: "Quick Actions",
    sec_susfs_features: "SUSFS Kernel Features",
    btn_quick_audit: "Run Forensic Audit",
    btn_apply_late: "Re-run Service Stage",
    home_timing_hint:
      "Property mutations run pre-zygote in post-fs-data via pristine arena compaction. Zygisk target changes take effect on next app launch; profile or boot changes require a cold restart.",
    seg_profiles: "Profiles",
    seg_system: "System & VFS",
    seg_zygisk: "Zygisk & Apps",
    sec_profiles: "Device Profiles",
    btn_profile_auto: "Auto Match SDK",
    profiles_hint:
      "Coherent real-device TOML profiles verified against build_coherence v2 for the running Android SDK.",
    lbl_abi_mode: "ABI & Native-Bridge Strategy",
    lbl_abi_mode_select: "ABI Mode",
    lbl_boot_vfs_toggles: "Boot, VFS & Hardware Spoofing",
    cfg_build_prop_t: "Sync & bind-mount /system/build.prop",
    cfg_build_prop_d: "Staged in /dev/.df_proc (RO + system_file SELinux label)",
    cfg_susfs_t: "Built-in SUSFS v2.3.0 supercalls",
    cfg_susfs_d: "Applies profile uname, mount hiding, HAL maps, and /proc redirects",
    cfg_translator_t: "Hide translator, HAL & self maps",
    cfg_translator_d: "Hides libndk_translation, ranchu/emulation HALs, and droidfacker/zygisk/*.so",
    cfg_proc_hw_t: "Spoof /proc/cpuinfo, /proc/meminfo & cpufreq",
    cfg_proc_hw_d: "Redirects hardware procfs files for unmounted apps (uid >= 10000)",
    cfg_battery_t: "Realistic discharging battery state",
    cfg_battery_d: "Neutralizes emulator always-100%-AC battery signal in service stage",
    lbl_zygisk_hooks: "Zygisk v4 Runtime Hooks (Zero Inline / Zero libc Hooks)",
    cfg_zyg_en_t: "Enable df-zygisk module",
    cfg_zyg_en_d: "Non-targeted processes unload cleanly via OPTION_DLCLOSE",
    cfg_zyg_uname_t: "ARM guest uname().machine spoofing",
    cfg_zyg_uname_d: "Reports aarch64 for translated ARM processes on x86_64 AVDs",
    cfg_zyg_abi_t: "Align Java Build ABI fields via JNI",
    cfg_zyg_abi_d: "Syncs SUPPORTED_ABIS*, CPU_ABI, and CPU_ABI2",
    cfg_zyg_gpu_t: "Spoof Vulkan & GLES renderer",
    cfg_zyg_gpu_d: "GOT/PLT Vulkan + Java/Native GLES glGetString spoofing",
    cfg_zyg_sens_t: "MEMS sensor noise & timestamp jitter",
    cfg_zyg_sens_d: "Injects realistic sensor variance in libsensor.so",
    lbl_target_pkgs: "Target Applications (Zygisk Scope)",
    scope_info_title: "What applies to selected apps vs. system-wide?",
    scope_info_perapp:
      "Selected apps only (df-zygisk): GPU / Vulkan / GLES renderer spoofing, MEMS sensor noise, and ARM guest uname().machine. Unchecked apps immediately unload df-zygisk.",
    scope_info_global:
      "Already system-wide (no selection needed): device properties & fingerprint, /system/build.prop, SUSFS uname / /proc / maps, battery state, and one-shot Build.ABI JNI sync.",
    app_target_all_t: "Target all user apps (*)",
    app_target_all_d: "Keep df-zygisk active in every app process (uses '*' wildcard)",
    app_show_sys_t: "Show system apps",
    app_search_ph: "Search app name or package...",
    app_manual_summary: "Add package manually (before install)",
    app_loading: "Loading installed apps...",
    app_empty: "No matching apps found.",
    app_badge_sys: "System",
    app_badge_uninstalled: "Not installed",
    profile_active: "Active",
    profile_select: "Select Profile",
    profile_sdk_match: "Compatible",
    profile_sdk_mismatch: "SDK Mismatch",
    pkg_hint: "Tap Save to refresh zygisk.json immediately (takes effect on next app launch).",
    btn_save_settings: "Save Configuration",
    btn_reload_settings: "Discard Unsaved",
    // SUSFS
    susfs_seg_paths: "Paths",
    susfs_seg_maps: "Maps",
    susfs_seg_kstat: "Kstat & Redirect",
    susfs_seg_kernel: "Kernel & LKM",
    susfs_paths_head: "Hidden Paths (add_sus_path / loop)",
    susfs_maps_head: "Hidden Mapped Libraries (add_sus_map)",
    susfs_kstat_head: "Kstat Spoofing",
    susfs_redir_head: "Open Redirects",
    susfs_saved_settings_head: "Saved Setting Rules",
    susfs_btn_scan_zygisk: "Scan Zygisk .so",
    susfs_modal_scan_title: "Discovered Zygisk Libraries",
    susfs_scan_hint: "Hiding Zygisk runtime and module .so files via add_sus_map removes Maps-only module detections.",
    susfs_scan_add_all: "Add & Apply All New",
    susfs_expand_sdcard_t: "Expand /sdcard 3 storage views",
    susfs_expand_sdcard_d: "Auto-adds /sdcard, /storage/emulated/0, and /data/media/0",
    susfs_not_loaded_banner:
      "SUSFS was not detected in the running kernel. Rule editing and live controls are disabled until SUSFS is loaded.",
    susfs_upstream_banner:
      "Standard SUSFS supercall mode (ARM64 / upstream kernel): editing, saving, boot auto-apply, and live rule application are active. Live /proc inspection and instant single-rule delete require susfs_guard_lkm; removed rules take effect after reboot.",
    susfs_kstat_inactive_banner:
      "Android 13/14 (API <= 34) detected: kstat rules are accepted but have no effect on this kernel level.",
    susfs_bootconfig_warn:
      "Bootconfig spoofing cannot be turned off live — replace with another file or reboot to clear.",
    susfs_btn_add: "+ Add Rule",
    susfs_btn_presets: "Presets",
    susfs_btn_raw: "Raw Rules",
    susfs_btn_apply_all: "Apply All",
    susfs_btn_apply_log: "Apply Log",
    susfs_show_builtin: "Show droidfacker built-in maps & redirects",
    susfs_show_ours: "Show SUSFS self-protection rules ([ours])",
    susfs_state_saved_active: "Saved · Active",
    susfs_state_saved_inactive: "Saved · Inactive",
    susfs_state_saved_disabled: "Disabled (#off)",
    susfs_state_saved_unverified: "Saved · Unverified",
    susfs_state_active_unsaved: "Active · Unsaved",
    susfs_state_builtin: "Built-in",
    susfs_state_system_ours: "System [ours]",
    susfs_act_apply: "Apply Now",
    susfs_act_disable: "Disable",
    susfs_act_enable: "Enable",
    susfs_act_delete: "Delete",
    susfs_act_adopt: "Adopt",
    susfs_act_delete_live: "Remove Live",
    susfs_empty_rules: "No rules in this section yet.",
    susfs_cap_supercall: "Supercall",
    susfs_cap_proc: "/proc Live",
    susfs_cap_bootd: "boot.d",
    susfs_set_hide_mnts: "Hide KernelSU mounts for non-su apps",
    susfs_set_log: "SUSFS kernel log",
    susfs_set_avc: "AVC log spoofing (su → priv_app)",
    susfs_set_uname_apply: "Apply & Save",
    susfs_set_uname_reset: "Reset default",
    susfs_set_bootconfig_apply: "Apply & Save",
    susfs_modal_add_title: "Add SUSFS Rule",
    susfs_rule_type: "Rule Type",
    susfs_modal_presets_title: "SUSFS Presets",
    susfs_modal_raw_title: "Edit susfs.rules (Raw Text)",
    susfs_btn_save_raw: "Validate & Save",
    susfs_btn_submit_add: "Save Rule",
    susfs_apply_now_chk: "Apply immediately after saving",
    susfs_advanced_title: "LKM Advanced Controls",
    susfs_adv_hide_mounts: "Hidden Mount Prefixes",
    susfs_adv_hide_modules: "Hidden Kernel Modules",
    susfs_btn_reset_default: "Reset Default",
    susfs_reboot_note: "Reboot required for kernel removal.",
    susfs_ext_delete_warn: "Removed from kernel. Note: another module/script may re-add it on next boot.",
    // Diagnostics
    sec_audit: "Forensic Property Audit",
    btn_run_audit: "Run Audit",
    audit_idle: "Tap \"Run Audit\" to verify all /dev/__properties__/ areas.",
    sec_logs: "Runtime Logs & State Snapshots",
    log_pboot_d: "Pre-zygote property compaction, build.prop & early SUSFS",
    log_svc_d: "Late ABI/QEMU cleanup, battery & SUSFS status",
    log_susfs_apply_d: "Per-line apply results for susfs.rules",
    log_susfs_load_d: "LKM load stage and boot.d hook execution log",
    log_zygisk_d: "Active runtime policy read by df-zygisk",
    log_state_d: "Last boot state snapshot",
  },
  "zh-TW": {
    lang_toggle: "EN",
    btn_refresh: "重新整理",
    btn_close: "關閉",
    btn_add_short: "加入",
    nav_home: "首頁",
    nav_spoof: "偽裝",
    nav_susfs: "SUSFS",
    nav_diag: "診斷",
    home_active_identity: "目前偽裝身分",
    bento_profile: "裝置設定檔",
    bento_susfs: "SUSFS 狀態",
    bento_zygisk: "Zygisk 目標",
    bento_audit: "屬性區稽核",
    sec_quick_actions: "快速操作",
    sec_susfs_features: "SUSFS 核心功能",
    btn_quick_audit: "執行取證稽核",
    btn_apply_late: "重跑 Service 階段",
    home_timing_hint:
      "系統屬性於 post-fs-data 透過無痕重建寫入。Zygisk 目標 App 修改立即生效（重開該 App 即可）；切換設定檔或開機選項需冷重開機。",
    seg_profiles: "裝置檔",
    seg_system: "系統與 VFS",
    seg_zygisk: "Zygisk 目標",
    sec_profiles: "裝置設定檔 (Profiles)",
    btn_profile_auto: "自動配對 SDK",
    profiles_hint:
      "內建真實機型 TOML 設定檔，並自動依據目前 Android SDK 驗證 build_coherence v2 一致性。",
    lbl_abi_mode: "ABI 與轉譯層策略",
    lbl_abi_mode_select: "ABI 模式",
    lbl_boot_vfs_toggles: "開機、VFS 與硬體偽裝",
    cfg_build_prop_t: "同步並唯讀掛載 /system/build.prop",
    cfg_build_prop_d: "暫存於 /dev/.df_proc（唯讀＋system_file SELinux 標籤，零 /data/adb 痕跡）",
    cfg_susfs_t: "內建 SUSFS v2.3.0 Supercall",
    cfg_susfs_d: "自動套用設定檔 uname、隱藏掛載、HAL 映射隱藏與 /proc 重導向",
    cfg_translator_t: "隱藏轉譯層、模擬器 HAL 與自身映射",
    cfg_translator_d: "自動隱藏 libndk_translation、ranchu/emulation HAL 與 droidfacker/zygisk/*.so",
    cfg_proc_hw_t: "偽裝 /proc/cpuinfo、/proc/meminfo 與時脈",
    cfg_proc_hw_d: "對已 unmount 的一般 App（uid ≥ 10000）重導向硬體 procfs",
    cfg_battery_t: "模擬未充電自然耗電電池狀態",
    cfg_battery_d: "在 service 階段消除模擬器永遠 100% 充電中特徵",
    lbl_zygisk_hooks: "Zygisk v4 執行期 Hook（零 Inline / 零 libc Hook）",
    cfg_zyg_en_t: "啟用 df-zygisk 模組",
    cfg_zyg_en_d: "非目標 App 於特殊化後立即 dlclose 卸載，不常駐記憶體",
    cfg_zyg_uname_t: "ARM 轉譯行程 uname().machine 偽裝",
    cfg_zyg_uname_d: "讓 x86_64 模擬器上的 ARM64 App 看到 aarch64",
    cfg_zyg_abi_t: "透過 JNI 對齊 Java Build ABI 欄位",
    cfg_zyg_abi_d: "同步 SUPPORTED_ABIS*、CPU_ABI 與 CPU_ABI2",
    cfg_zyg_gpu_t: "偽裝 Vulkan 與 GLES 繪圖卡",
    cfg_zyg_gpu_d: "純 GOT/PLT Vulkan 與 Java/Native GLES glGetString 偽裝",
    cfg_zyg_sens_t: "MEMS 感測器雜訊與時間戳抖動",
    cfg_zyg_sens_d: "於 libsensor.so 注入真實感測器微幅雜訊",
    lbl_target_pkgs: "目標應用程式（Zygisk 生效範圍）",
    scope_info_title: "哪些偽裝只對勾選 App 生效？哪些原本就全系統生效？",
    scope_info_perapp:
      "僅對勾選 App 生效（df-zygisk 常駐 Hook）：Vulkan / GLES 繪圖卡偽裝、MEMS 感測器雜訊、ARM 轉譯行程 uname().machine。未勾選的 App 會立即 dlclose 卸載以保穩定。",
    scope_info_global:
      "不需勾選即全系統生效：機型與 Fingerprint 系統屬性、/system/build.prop、SUSFS uname / /proc / map 隱藏、電池狀態、以及一次性 Build.ABI 對齊。",
    app_target_all_t: "套用至所有使用者 App (*)",
    app_target_all_d: "以 '*' 萬用字元讓 df-zygisk 對所有 App 常駐生效",
    app_show_sys_t: "顯示系統應用程式",
    app_search_ph: "搜尋 App 名稱或套件名稱...",
    app_manual_summary: "手動輸入套件名稱（尚未安裝時預先加入）",
    app_loading: "正在載入已安裝的應用程式...",
    app_empty: "找不到符合條件的應用程式。",
    app_badge_sys: "系統",
    app_badge_uninstalled: "未安裝",
    profile_active: "使用中",
    profile_select: "套用此設定檔",
    profile_sdk_match: "相容",
    profile_sdk_mismatch: "SDK 不符",
    pkg_hint: "點選「儲存設定」會立即更新 zygisk.json，下次開啟目標 App 即生效。",
    btn_save_settings: "儲存設定",
    btn_reload_settings: "放棄未儲存變更",
    // SUSFS
    susfs_seg_paths: "路徑隱藏",
    susfs_seg_maps: "Map 隱藏",
    susfs_seg_kstat: "Kstat / 重導",
    susfs_seg_kernel: "核心與 LKM",
    susfs_paths_head: "隱藏路徑 (add_sus_path / loop)",
    susfs_maps_head: "隱藏記憶體映射函式庫 (add_sus_map)",
    susfs_kstat_head: "Kstat 靜態偽裝",
    susfs_redir_head: "Open Redirect 檔案重導向",
    susfs_saved_settings_head: "已儲存的設定類規則",
    susfs_btn_scan_zygisk: "掃描 Zygisk .so",
    susfs_modal_scan_title: "偵測到的 Zygisk 函式庫",
    susfs_scan_hint: "透過 add_sus_map 隱藏 Zygisk 執行期與各模組 .so，可消除偵測 App 的 Maps-only 警告。",
    susfs_scan_add_all: "全部加入並立即套用",
    susfs_expand_sdcard_t: "自動展開 /sdcard 三種掛載視角",
    susfs_expand_sdcard_d: "同時加入 /sdcard、/storage/emulated/0 與 /data/media/0（防 ZWC 洩漏）",
    susfs_not_loaded_banner:
      "目前核心未偵測到 SUSFS。在 SUSFS 載入前，規則編輯與即時控制已停用。",
    susfs_upstream_banner:
      "標準 SUSFS Supercall 模式（ARM64 / 上游核心版）：規則編輯、存檔、開機自動套用與即時套用皆可正常運作。即時 /proc 查詢與免重開機單條刪除需搭配 susfs_guard_lkm；刪除規則將於下次重開機生效。",
    susfs_kstat_inactive_banner:
      "偵測到 Android 13/14（API ≤ 34）：kstat 規則雖可寫入，但在此核心版本不具實際效果。",
    susfs_bootconfig_warn:
      "bootconfig 偽裝無法即時關閉，只能替換為另一份檔案，或重開機後清除。",
    susfs_btn_add: "＋ 新增規則",
    susfs_btn_presets: "預設情境",
    susfs_btn_raw: "規則檔全文",
    susfs_btn_apply_all: "全部套用",
    susfs_btn_apply_log: "套用紀錄",
    susfs_show_builtin: "顯示 droidfacker 內建 Map 與重導向規則",
    susfs_show_ours: "顯示 SUSFS 系統保護規則 ([ours])",
    susfs_state_saved_active: "已存・生效",
    susfs_state_saved_inactive: "已存・未生效",
    susfs_state_saved_disabled: "已停用 (#off)",
    susfs_state_saved_unverified: "已存・待確認",
    susfs_state_active_unsaved: "生效中・未存",
    susfs_state_builtin: "內建規則",
    susfs_state_system_ours: "系統保護 [ours]",
    susfs_act_apply: "立即套用",
    susfs_act_disable: "停用",
    susfs_act_enable: "啟用",
    susfs_act_delete: "刪除",
    susfs_act_adopt: "收進我的規則",
    susfs_act_delete_live: "從核心移除",
    susfs_empty_rules: "此分類目前沒有規則。",
    susfs_cap_supercall: "Supercall",
    susfs_cap_proc: "/proc 即時",
    susfs_cap_bootd: "boot.d",
    susfs_set_hide_mnts: "對非 su 程序隱藏 KernelSU 掛載",
    susfs_set_log: "SUSFS 核心日誌",
    susfs_set_avc: "AVC 日誌偽裝 (su → priv_app)",
    susfs_set_uname_apply: "套用並儲存",
    susfs_set_uname_reset: "還原 default",
    susfs_set_bootconfig_apply: "套用並儲存",
    susfs_modal_add_title: "新增 SUSFS 規則",
    susfs_rule_type: "規則類型",
    susfs_modal_presets_title: "SUSFS 預設情境",
    susfs_modal_raw_title: "編輯 susfs.rules（純文字）",
    susfs_btn_save_raw: "檢查並儲存",
    susfs_btn_submit_add: "儲存規則",
    susfs_apply_now_chk: "儲存後立即套用",
    susfs_advanced_title: "LKM 進階控制",
    susfs_adv_hide_mounts: "隱藏掛載前綴 (/proc/susfs_hide_mounts)",
    susfs_adv_hide_modules: "隱藏核心模組名稱 (/proc/susfs_hide_modules)",
    susfs_btn_reset_default: "還原預設",
    susfs_reboot_note: "需重開機才會從核心移除。",
    susfs_ext_delete_warn: "已從核心移除（提醒：原本加入它的模組或腳本下次開機可能再次加入）。",
    // Diagnostics
    sec_audit: "屬性區取證稽核",
    btn_run_audit: "執行稽核",
    audit_idle: "點選「執行稽核」掃描所有 /dev/__properties__/ 屬性區。",
    sec_logs: "執行紀錄與狀態快照",
    log_pboot_d: "Pre-zygote 屬性無痕重建、build.prop 與早期 SUSFS 紀錄",
    log_svc_d: "開機後 ABI/QEMU 清理、電池偽裝與 SUSFS 狀態",
    log_susfs_apply_d: "susfs.rules 逐條套用結果與錯誤碼",
    log_susfs_load_d: "SUSFS LKM 載入階段與 boot.d 掛勾執行紀錄",
    log_zygisk_d: "目前 df-zygisk 讀取的執行期策略",
    log_state_d: "最近一次開機狀態快照",
  },
};

let currentLang = detectInitialLang();

function detectInitialLang() {
  try {
    const saved = localStorage.getItem(STORAGE_KEY);
    if (saved && DICT[saved]) return saved;
  } catch {
    // ignore storage errors
  }
  const nav = (typeof navigator !== "undefined" && navigator.language) || "en";
  return nav.toLowerCase().startsWith("zh") ? "zh-TW" : "en";
}

export function getLang() {
  return currentLang;
}

export function setLang(lang) {
  if (!DICT[lang]) return;
  currentLang = lang;
  document.documentElement.lang = lang;
  try {
    localStorage.setItem(STORAGE_KEY, lang);
  } catch {
    // ignore
  }
  applyI18n(document);
}

export function toggleLang() {
  setLang(currentLang === "zh-TW" ? "en" : "zh-TW");
  return currentLang;
}

export function t(key) {
  return DICT[currentLang]?.[key] ?? DICT.en[key] ?? key;
}

export function applyI18n(root = document) {
  document.documentElement.lang = currentLang;
  for (const node of root.querySelectorAll("[data-i18n]")) {
    const key = node.getAttribute("data-i18n");
    if (key) node.textContent = t(key);
  }
}
