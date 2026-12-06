// Lightweight EN / 繁體中文 i18n helper (zero external dependencies).

const STORAGE_KEY = "df_webui_lang";

const DICT = {
  en: {
    lang_toggle: "繁中",
    btn_refresh: "Refresh",
    tab_dashboard: "Dashboard",
    tab_profiles: "Profiles",
    tab_settings: "Settings",
    tab_susfs: "SUSFS",
    tab_audit: "Audit & Logs",
    sec_active_identity: "Active Identity",
    sec_runtime_susfs: "Runtime & SUSFS",
    sec_quick_actions: "Quick Actions",
    btn_quick_audit: "Run Forensic Audit",
    btn_apply_late: "Re-run Service Stage (apply-late)",
    sec_profiles: "Device Profiles",
    btn_profile_auto: "Use Auto (Match Live SDK)",
    btn_save_settings: "Save Configuration",
    btn_reload_settings: "Discard Unsaved",
    sec_audit: "Forensic Property Audit",
    btn_run_audit: "Run Audit",
    sec_logs: "Runtime Logs & State Snapshots",
    btn_load_logs: "Refresh Logs",
    btn_close: "Close",
    // SUSFS tab
    susfs_status_title: "SUSFS Status & Capabilities",
    susfs_settings_title: "Live SUSFS Settings",
    susfs_rules_title: "SUSFS Rules",
    susfs_advanced_title: "LKM Advanced Controls",
    susfs_not_loaded_banner:
      "SUSFS was not detected in the running kernel. Rule editing and live controls are disabled until SUSFS is loaded.",
    susfs_upstream_banner:
      "Standard SUSFS supercall mode (ARM64 / upstream kernel): editing, saving, boot auto-apply, and live rule application are active. Live /proc rule listing and instant single-rule delete require susfs_guard_lkm; deleted path/map/kstat/redirect rules take effect after reboot.",
    susfs_kstat_inactive_banner:
      "Android 13/14 (API <= 34) detected: kstat spoofing rules are accepted by the kernel but have no effect on this kernel level.",
    susfs_external_hint:
      "Rules added by other modules or CLI scripts may appear after service/boot completes. Use Refresh to check again.",
    susfs_bootconfig_warn:
      "Bootconfig spoofing cannot be disabled live — you can only replace it with another file, or reboot to clear.",
    susfs_btn_add: "+ Add Rule",
    susfs_btn_presets: "Presets",
    susfs_btn_raw: "Raw Rules",
    susfs_btn_apply_all: "Apply All",
    susfs_btn_apply_log: "Apply Log",
    susfs_show_builtin: "Show droidfacker built-in rules",
    susfs_show_ours: "Show SUSFS self-protection rules ([ours])",
    susfs_filter_all: "All",
    susfs_filter_path: "Path",
    susfs_filter_map: "Map",
    susfs_filter_kstat: "Kstat",
    susfs_filter_redirect: "Open Redirect",
    susfs_filter_setting: "Settings",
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
    susfs_empty_rules: "No SUSFS rules match the current filter.",
    susfs_cap_supercall: "Supercall API",
    susfs_cap_proc: "Live /proc Inspect",
    susfs_cap_bootd: "boot.d Hook",
    susfs_set_hide_mnts: "Hide KernelSU mounts for non-su apps",
    susfs_set_log: "Enable SUSFS kernel log",
    susfs_set_avc: "Enable AVC log spoofing (su → priv_app)",
    susfs_set_uname_apply: "Apply & Save uname",
    susfs_set_uname_reset: "Reset to default",
    susfs_set_bootconfig_apply: "Apply & Save bootconfig",
    susfs_modal_add_title: "Add SUSFS Rule",
    susfs_modal_presets_title: "SUSFS Presets",
    susfs_modal_raw_title: "Edit susfs.rules (Raw Text)",
    susfs_btn_save_raw: "Validate & Save",
    susfs_btn_submit_add: "Save Rule",
    susfs_apply_now_chk: "Apply immediately after saving",
    susfs_adv_hide_mounts: "Hidden Mount Prefixes (/proc/susfs_hide_mounts)",
    susfs_adv_hide_modules: "Hidden Kernel Modules (/proc/susfs_hide_modules)",
    susfs_btn_add_short: "Add",
    susfs_btn_reset_default: "Reset Default",
    susfs_last_apply: "Last Apply",
    susfs_none: "None yet",
    susfs_reboot_note: "Reboot required for kernel removal.",
    susfs_ext_delete_warn: "Removed from kernel. Note: another module/script may re-add it on next boot.",
  },
  "zh-TW": {
    lang_toggle: "EN",
    btn_refresh: "重新整理",
    tab_dashboard: "總覽",
    tab_profiles: "裝置設定檔",
    tab_settings: "設定",
    tab_susfs: "SUSFS",
    tab_audit: "稽核與日誌",
    sec_active_identity: "目前偽裝身分",
    sec_runtime_susfs: "執行環境與 SUSFS",
    sec_quick_actions: "快速操作",
    btn_quick_audit: "執行取證稽核",
    btn_apply_late: "重新執行 Service 階段 (apply-late)",
    sec_profiles: "裝置設定檔 (Profiles)",
    btn_profile_auto: "自動配對目前 SDK",
    btn_save_settings: "儲存設定",
    btn_reload_settings: "放棄未儲存變更",
    sec_audit: "屬性區取證稽核",
    btn_run_audit: "執行稽核",
    sec_logs: "執行紀錄與狀態快照",
    btn_load_logs: "重新載入紀錄",
    btn_close: "關閉",
    // SUSFS tab
    susfs_status_title: "SUSFS 狀態與支援能力",
    susfs_settings_title: "即時 SUSFS 設定",
    susfs_rules_title: "SUSFS 規則列表",
    susfs_advanced_title: "LKM 進階控制",
    susfs_not_loaded_banner:
      "目前核心未偵測到 SUSFS。在 SUSFS 載入前，規則編輯與即時控制已停用。",
    susfs_upstream_banner:
      "標準 SUSFS Supercall 模式（ARM64 / 上游核心版）：規則編輯、存檔、開機自動套用與即時套用皆可正常運作。即時列舉 /proc 規則與免重開機單條刪除需搭配 susfs_guard_lkm；刪除 path/map/kstat/redirect 規則將於下次重開機後生效。",
    susfs_kstat_inactive_banner:
      "偵測到 Android 13/14（API ≤ 34）：kstat 規則雖可寫入核心，但在此核心版本不具實際效果。",
    susfs_external_hint:
      "其他模組或 CLI 腳本可能在 service 或開機完成後才加入規則，可點右上角「重新整理」重新讀取。",
    susfs_bootconfig_warn:
      "bootconfig 偽裝無法即時關閉，只能替換為另一份檔案，或重開機後清除。",
    susfs_btn_add: "＋ 新增規則",
    susfs_btn_presets: "預設情境",
    susfs_btn_raw: "編輯規則檔",
    susfs_btn_apply_all: "全部套用",
    susfs_btn_apply_log: "套用紀錄",
    susfs_show_builtin: "顯示 droidfacker 內建規則",
    susfs_show_ours: "顯示 SUSFS 系統保護規則 ([ours])",
    susfs_filter_all: "全部",
    susfs_filter_path: "隱藏路徑",
    susfs_filter_map: "隱藏 Map",
    susfs_filter_kstat: "Kstat",
    susfs_filter_redirect: "Open Redirect",
    susfs_filter_setting: "設定",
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
    susfs_act_delete_live: "從核心刪除",
    susfs_empty_rules: "目前篩選條件下沒有符合的 SUSFS 規則。",
    susfs_cap_supercall: "Supercall API",
    susfs_cap_proc: "即時 /proc 查詢",
    susfs_cap_bootd: "boot.d 掛勾",
    susfs_set_hide_mnts: "對非 su 程序隱藏 KernelSU 掛載",
    susfs_set_log: "啟用 SUSFS 核心日誌",
    susfs_set_avc: "啟用 AVC 日誌偽裝 (su → priv_app)",
    susfs_set_uname_apply: "套用並儲存 uname",
    susfs_set_uname_reset: "還原 default",
    susfs_set_bootconfig_apply: "套用並儲存 bootconfig",
    susfs_modal_add_title: "新增 SUSFS 規則",
    susfs_modal_presets_title: "SUSFS 預設情境",
    susfs_modal_raw_title: "編輯規則檔（純文字）",
    susfs_btn_save_raw: "檢查並儲存",
    susfs_btn_submit_add: "儲存規則",
    susfs_apply_now_chk: "儲存後立即套用",
    susfs_adv_hide_mounts: "隱藏掛載前綴 (/proc/susfs_hide_mounts)",
    susfs_adv_hide_modules: "隱藏核心模組名稱 (/proc/susfs_hide_modules)",
    susfs_btn_add_short: "加入",
    susfs_btn_reset_default: "還原預設",
    susfs_last_apply: "最近一次套用",
    susfs_none: "尚無紀錄",
    susfs_reboot_note: "需重開機才會從核心移除。",
    susfs_ext_delete_warn: "已從核心移除（提醒：原本加入它的模組或腳本下次開機可能再次加入）。",
  },
};

let currentLang = detectInitialLang();

function detectInitialLang() {
  try {
    const saved = localStorage.getItem(STORAGE_KEY);
    if (saved && DICT[saved]) return saved;
  } catch {
    // ignore storage errors in restricted WebViews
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
