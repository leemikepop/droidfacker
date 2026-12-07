import {
  getAppIconUrl,
  hasKsuBridge,
  listInstalledApps,
  runDroidfackerd,
} from "./ksu.js";
import { applyI18n, t, toggleLang } from "./i18n.js";
import { initSusfsUi } from "./susfs_ui.js";

const navItems = Array.from(document.querySelectorAll(".bottom-nav .nav-item"));
const pages = Array.from(document.querySelectorAll("main > .page"));
const envSub = document.getElementById("env-sub");
const liveStatus = document.getElementById("live-status");
const logDialog = document.getElementById("log-dialog");
const logDialogTitle = document.getElementById("log-dialog-title");
const logDialogContent = document.getElementById("log-dialog-content");

let cachedLogs = null;
let cachedProfiles = [];
let toastTimer = null;

// Profiles accordion state (active profile expanded by default)
const expandedProfiles = new Set();
let initializedProfileExpansion = false;

// Target app picker state
let targetPackages = [];
let wildcardAll = false;
let installedApps = [];
let appsLoadedIncludeSystem = null;
let showSystemApps = false;
let appSearchQuery = "";

const AVATAR_PALETTE = [
  "#2563eb", "#0891b2", "#059669", "#7c3aed",
  "#db2777", "#d97706", "#4f46e5", "#0d9488",
];

function hashColor(str) {
  let h = 0;
  for (let i = 0; i < str.length; i += 1) {
    h = (h * 31 + str.charCodeAt(i)) >>> 0;
  }
  return AVATAR_PALETTE[h % AVATAR_PALETTE.length];
}

function announce(message) {
  liveStatus.textContent = message;
  liveStatus.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => {
    liveStatus.hidden = true;
  }, 4200);
}

function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined && text !== null) node.textContent = String(text);
  return node;
}

function makeChevronSvg() {
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg");
  svg.setAttribute("class", "chevron");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("fill", "none");
  svg.setAttribute("stroke", "currentColor");
  svg.setAttribute("stroke-width", "2.2");
  svg.setAttribute("stroke-linecap", "round");
  svg.setAttribute("stroke-linejoin", "round");
  svg.setAttribute("aria-hidden", "true");
  const poly = document.createElementNS(ns, "polyline");
  poly.setAttribute("points", "6 9 12 15 18 9");
  svg.append(poly);
  return svg;
}

function openLogModal(title, content) {
  logDialogTitle.textContent = title;
  logDialogContent.textContent = content ?? "(File not present yet)";
  if (typeof logDialog.showModal === "function") logDialog.showModal();
  else logDialog.setAttribute("open", "");
}

// --- Primary Bottom Navigation ---
function activatePage(pageName, segName = null) {
  for (const item of navItems) {
    const active = item.getAttribute("data-page") === pageName;
    item.setAttribute("aria-selected", String(active));
  }
  for (const p of pages) {
    p.hidden = p.id !== `page-${pageName}`;
  }
  if (segName) activateSegment(pageName, segName);
  if (pageName === "spoof") {
    ensureAppsLoaded();
  }
  window.scrollTo({ top: 0, behavior: "instant" });
}

for (const item of navItems) {
  item.addEventListener("click", () => activatePage(item.getAttribute("data-page")));
}

for (const tile of document.querySelectorAll("[data-jump-page]")) {
  tile.addEventListener("click", () => {
    activatePage(tile.getAttribute("data-jump-page"), tile.getAttribute("data-jump-seg"));
  });
}

// --- Segmented Controls ---
function activateSegment(group, seg) {
  const bar = document.querySelector(`[data-seg-group="${group}"]`);
  if (!bar) return;
  for (const btn of bar.querySelectorAll(".seg-btn")) {
    btn.setAttribute("aria-selected", String(btn.getAttribute("data-seg") === seg));
  }
  for (const view of document.querySelectorAll(`[data-subview^="${group}:"]`)) {
    view.hidden = view.getAttribute("data-subview") !== `${group}:${seg}`;
  }
  if (group === "spoof" && seg === "zygisk") {
    ensureAppsLoaded();
  }
}

for (const bar of document.querySelectorAll("[data-seg-group]")) {
  const group = bar.getAttribute("data-seg-group");
  for (const btn of bar.querySelectorAll(".seg-btn")) {
    btn.addEventListener("click", () => activateSegment(group, btn.getAttribute("data-seg")));
  }
}

// --- Magisk-style App Picker ---
async function ensureAppsLoaded(force = false) {
  if (!force && appsLoadedIncludeSystem === showSystemApps && installedApps.length > 0) {
    renderAppPicker();
    return;
  }
  const listEl = document.getElementById("app-picker-list");
  listEl.replaceChildren(el("div", "hint", t("app_loading")));
  listEl.firstChild.style.padding = "0.85rem";
  try {
    installedApps = await listInstalledApps({ includeSystem: showSystemApps });
    appsLoadedIncludeSystem = showSystemApps;
  } catch (err) {
    announce(`App list error: ${err.message}`);
  }
  renderAppPicker();
}

function buildAppIcon(pkg, label) {
  const wrap = el("div", "app-icon-wrap");
  wrap.style.background = hashColor(pkg);
  const initial = ((label || pkg).trim()[0] || "?").toUpperCase();
  const fallbackText = document.createTextNode(initial);

  const iconUrl = getAppIconUrl(pkg);
  if (iconUrl) {
    const img = document.createElement("img");
    img.className = "app-icon-img";
    img.src = iconUrl;
    img.alt = "";
    img.loading = "lazy";
    img.decoding = "async";
    img.addEventListener("error", () => {
      img.remove();
      if (!wrap.textContent) wrap.append(fallbackText);
    });
    wrap.append(img);
  } else {
    wrap.append(fallbackText);
  }
  return wrap;
}

function renderAppPicker() {
  const searchEl = document.getElementById("app-search");
  searchEl.placeholder = t("app_search_ph");

  const chkWildcard = document.getElementById("app-wildcard-all");
  chkWildcard.checked = wildcardAll;

  const selectedSet = new Set(targetPackages);
  const countPill = document.getElementById("app-selected-pill");
  countPill.textContent = wildcardAll ? "*" : String(selectedSet.size);
  countPill.className = `pill ${wildcardAll || selectedSet.size > 0 ? "pill-ok" : "pill-muted"}`;

  // Merge installed apps with any pre-configured / uninstalled target packages
  const byPkg = new Map();
  for (const app of installedApps) {
    byPkg.set(app.packageName, { ...app, installed: true });
  }
  for (const pkg of targetPackages) {
    if (pkg === "*") continue;
    if (!byPkg.has(pkg)) {
      byPkg.set(pkg, {
        packageName: pkg,
        appLabel: pkg,
        versionName: "",
        isSystem: false,
        installed: false,
      });
    }
  }

  const q = appSearchQuery.trim().toLowerCase();
  let rows = Array.from(byPkg.values()).filter((a) => {
    if (!showSystemApps && a.isSystem && !selectedSet.has(a.packageName)) return false;
    if (!q) return true;
    return (
      a.appLabel.toLowerCase().includes(q) ||
      a.packageName.toLowerCase().includes(q)
    );
  });

  // Sort: checked apps first, then alphabetical by label
  rows.sort((a, b) => {
    const aSel = selectedSet.has(a.packageName) ? 0 : 1;
    const bSel = selectedSet.has(b.packageName) ? 0 : 1;
    if (aSel !== bSel) return aSel - bSel;
    return a.appLabel.localeCompare(b.appLabel);
  });

  const listEl = document.getElementById("app-picker-list");
  listEl.replaceChildren();
  if (!rows.length) {
    const empty = el("div", "hint", t("app_empty"));
    empty.style.padding = "0.85rem";
    listEl.append(empty);
    return;
  }

  for (const app of rows) {
    const checked = wildcardAll || selectedSet.has(app.packageName);
    const row = el("label", `app-row${wildcardAll ? " is-disabled" : ""}`);
    const icon = buildAppIcon(app.packageName, app.appLabel);

    const meta = el("div", "app-meta");
    const nameRow = el("div", "app-name-row");
    nameRow.append(el("span", "app-name", app.appLabel));
    if (app.isSystem) nameRow.append(el("span", "pill pill-muted", t("app_badge_sys")));
    if (!app.installed) nameRow.append(el("span", "pill pill-warn", t("app_badge_uninstalled")));
    meta.append(nameRow, el("span", "app-pkg", app.packageName));

    const sw = document.createElement("input");
    sw.type = "checkbox";
    sw.setAttribute("role", "switch");
    sw.className = "m3-switch";
    sw.checked = checked;
    sw.disabled = wildcardAll;
    sw.addEventListener("change", () => {
      if (sw.checked) {
        if (!targetPackages.includes(app.packageName)) targetPackages.push(app.packageName);
      } else {
        targetPackages = targetPackages.filter((p) => p !== app.packageName);
      }
      renderAppPicker();
    });

    row.append(icon, meta, sw);
    listEl.append(row);
  }
}

document.getElementById("app-wildcard-all").addEventListener("change", (e) => {
  wildcardAll = e.target.checked;
  renderAppPicker();
});

document.getElementById("app-show-system").addEventListener("change", async (e) => {
  showSystemApps = e.target.checked;
  await ensureAppsLoaded(true);
});

document.getElementById("app-search").addEventListener("input", (e) => {
  appSearchQuery = e.target.value;
  renderAppPicker();
});

function addPackagesFromInput() {
  const inp = document.getElementById("pkg-input");
  const raw = inp.value.trim();
  if (!raw) return;
  const parts = raw.split(/[\s,]+/).map((s) => s.trim()).filter(Boolean);
  for (const p of parts) {
    if (p === "*") {
      wildcardAll = true;
    } else if (!targetPackages.includes(p)) {
      targetPackages.push(p);
    }
  }
  inp.value = "";
  renderAppPicker();
}

document.getElementById("btn-pkg-add").addEventListener("click", addPackagesFromInput);
document.getElementById("pkg-input").addEventListener("keydown", (e) => {
  if (e.key === "Enter") {
    e.preventDefault();
    addPackagesFromInput();
  }
});

// --- Renderers ---
function renderStatus(status, cfg) {
  const isLive = hasKsuBridge();
  envSub.textContent = isLive
    ? `v${status.version} · ${status.arch} · SDK ${status.live_sdk ?? "?"}`
    : `Preview · ${status.arch} · SDK ${status.live_sdk ?? "?"}`;

  document.getElementById("hero-model").textContent = status.live_model ?? "Unknown Device";
  document.getElementById("hero-fingerprint").textContent = status.live_fingerprint ?? "—";
  const heroPill = document.getElementById("hero-env-pill");
  heroPill.textContent = isLive ? t("profile_active") : "Preview";
  heroPill.className = `pill ${isLive ? "pill-ok" : "pill-warn"}`;

  const heroChips = document.getElementById("hero-chips");
  heroChips.replaceChildren(
    el("span", "pill pill-muted", `ABI: ${status.effective_abi_mode}`),
    el("span", "pill pill-muted", `SDK ${status.live_sdk ?? "?"}`),
    el("span", `pill ${status.susfs?.loaded ? "pill-ok" : "pill-warn"}`, status.susfs?.loaded ? `SUSFS ${status.susfs.version ?? ""}`.trim() : "No SUSFS"),
  );

  document.getElementById("bento-profile-val").textContent = status.resolved_profile_id ?? status.configured_profile;
  document.getElementById("bento-profile-sub").textContent = `mode: ${status.configured_profile}`;

  document.getElementById("bento-susfs-val").textContent = status.susfs?.loaded
    ? status.susfs.version ?? "Loaded"
    : "Inactive";
  document.getElementById("bento-susfs-sub").textContent = status.susfs?.variant ?? "Tap to manage";

  const pkgs = cfg?.zygisk?.target_packages ?? [];
  const hasWildcard = pkgs.includes("*");
  document.getElementById("bento-zygisk-val").textContent = !status.zygisk_enabled
    ? "Off"
    : hasWildcard
      ? "All (*)"
      : `${pkgs.length} apps`;
  document.getElementById("bento-zygisk-sub").textContent = status.zygisk_enabled ? "GPU / ABI / Sensors" : "Disabled";

  const featRow = document.getElementById("susfs-features");
  featRow.replaceChildren();
  const feats = status.susfs?.features ?? [];
  if (!feats.length) {
    featRow.append(el("span", "hint", "No SUSFS features reported."));
  } else {
    for (const f of feats) {
      featRow.append(el("span", "pill pill-muted", f.replace(/^CONFIG_KSU_SUSFS_/, "")));
    }
  }
}

function renderProfiles(profiles) {
  cachedProfiles = profiles;
  if (!initializedProfileExpansion && profiles.length > 0) {
    const active = profiles.find((p) => p.active);
    if (active) expandedProfiles.add(active.id);
    initializedProfileExpansion = true;
  }

  const container = document.getElementById("profiles-list");
  container.replaceChildren();
  if (!profiles.length) {
    container.append(el("p", "hint", "No .toml profiles found."));
    return;
  }

  for (const p of profiles) {
    const isOpen = expandedProfiles.has(p.id);
    const item = el("article", `profile-item${p.active ? " is-active" : ""}`);

    const headBtn = el("button", "profile-header");
    headBtn.type = "button";
    headBtn.setAttribute("aria-expanded", String(isOpen));

    const main = el("div", "profile-head-main");
    const titleRow = el("div", "profile-title-row");
    titleRow.append(el("h3", null, `${p.model || p.id}`));
    titleRow.append(el("code", "pill pill-muted", p.id));
    if (p.active) {
      titleRow.append(el("span", "pill pill-ok", t("profile_active")));
    }
    const sub = el("div", "profile-sub", `${p.soc ?? "SoC"} · ${p.gpu_name ?? "GPU"} · ${p.name}`);
    main.append(titleRow, sub);

    const right = el("div", "profile-head-right");
    right.append(
      el(
        "span",
        `pill ${p.valid_for_live_sdk ? "pill-ok" : "pill-warn"}`,
        p.valid_for_live_sdk ? `SDK ${p.target_sdk} ✓` : `SDK ${p.target_sdk}`
      ),
      makeChevronSvg()
    );
    headBtn.append(main, right);

    const body = el("div", "profile-body");
    body.hidden = !isOpen;

    const specs = el("div", "profile-specs");
    const ramGb = p.ram_kb ? `${(p.ram_kb / 1024 / 1024).toFixed(1)} GB` : "—";
    for (const [k, v] of [
      ["Device / Brand", `${p.brand} / ${p.device}`],
      ["SoC", p.soc ?? "—"],
      ["GPU", p.gpu_name ?? "—"],
      ["CPU / RAM", `${p.cpu_cores ?? "?"} cores · ${ramGb}`],
      ["Arch / SDK", `${p.arch} · API ${p.target_sdk}`],
      ["Battery Target", p.battery_level ? `${p.battery_level}%` : "—"],
    ]) {
      const cell = el("div", "spec-cell");
      cell.append(el("span", "spec-k", k), el("span", "spec-v", v));
      specs.append(cell);
    }
    body.append(specs);
    body.append(el("div", "profile-fp", p.fingerprint));

    if (p.issues?.length) {
      body.append(
        el("div", "banner is-err", p.issues.map((i) => `[${i.code}] ${i.message}`).join(" | "))
      );
    }

    const actions = el("div", "action-row");
    const btn = el(
      "button",
      `btn btn-sm ${p.active ? "btn-secondary" : "btn-primary"}`,
      p.active ? t("profile_active") : t("profile_select")
    );
    btn.type = "button";
    btn.disabled = p.active;
    btn.addEventListener("click", async () => {
      try {
        btn.disabled = true;
        const res = await runDroidfackerd(["config", "set", "--profile", p.id]);
        expandedProfiles.clear();
        expandedProfiles.add(p.id);
        announce(`Selected '${p.id}'.${res.reboot_required ? " Cold restart required." : ""}`);
        await refreshAll();
      } catch (err) {
        announce(`Failed: ${err.message}`);
        btn.disabled = false;
      }
    });
    actions.append(btn);
    body.append(actions);

    headBtn.addEventListener("click", () => {
      const next = !expandedProfiles.has(p.id);
      if (next) expandedProfiles.add(p.id);
      else expandedProfiles.delete(p.id);
      headBtn.setAttribute("aria-expanded", String(next));
      body.hidden = !next;
    });

    item.append(headBtn, body);
    container.append(item);
  }
}

function renderConfig(cfg) {
  document.getElementById("cfg-abi-mode").value = cfg.abi_mode ?? "auto";
  document.getElementById("cfg-sync-build-prop").checked = Boolean(cfg.sync_system_build_prop);
  document.getElementById("cfg-enable-susfs").checked = Boolean(cfg.enable_susfs);
  document.getElementById("cfg-hide-translator").checked = Boolean(cfg.hide_translator_maps);
  document.getElementById("cfg-spoof-proc-hw").checked = Boolean(cfg.spoof_proc_hw);
  document.getElementById("cfg-spoof-battery").checked = Boolean(cfg.spoof_battery);

  const z = cfg.zygisk ?? {};
  document.getElementById("cfg-zygisk-enabled").checked = Boolean(z.enabled);
  document.getElementById("cfg-spoof-uname").checked = Boolean(z.spoof_uname);
  document.getElementById("cfg-spoof-abis-jni").checked = Boolean(z.spoof_supported_abis_jni);
  document.getElementById("cfg-spoof-gpu").checked = Boolean(z.spoof_gpu);
  document.getElementById("cfg-spoof-sensors").checked = Boolean(z.spoof_sensors);

  const rawPkgs = z.target_packages ?? [];
  wildcardAll = rawPkgs.includes("*");
  targetPackages = rawPkgs.filter((p) => p !== "*");
  renderAppPicker();
}

function renderAudit(summary) {
  const banner = document.getElementById("audit-summary-banner");
  banner.textContent = summary.ok
    ? `PASS: All ${summary.clean_areas} / ${summary.total_areas} property areas are forensically pristine.`
    : `FAIL: ${summary.failed_areas} of ${summary.total_areas} property areas reported findings.`;
  banner.className = `banner ${summary.ok ? "is-ok" : "is-err"}`;

  const kv = document.getElementById("audit-kv");
  kv.replaceChildren();
  for (const [k, v] of [
    ["Total Areas", summary.total_areas],
    ["Clean Areas", summary.clean_areas],
    ["Failed Areas", summary.failed_areas],
  ]) {
    kv.append(el("dt", null, k), el("dd", null, v));
  }

  document.getElementById("bento-audit-val").textContent = summary.ok
    ? `${summary.clean_areas}/${summary.total_areas}`
    : `${summary.failed_areas} fail`;
  document.getElementById("bento-audit-sub").textContent = summary.ok ? "Pristine" : "Review findings";

  const failBox = document.getElementById("audit-failures");
  failBox.replaceChildren();
  if (summary.failed_reports?.length) {
    failBox.hidden = false;
    for (const r of summary.failed_reports) {
      const card = el("div", "rule-item");
      card.append(el("strong", null, r.area_name));
      for (const f of r.findings ?? []) {
        card.append(el("div", "rule-err", `[${f.code}] ${f.detail}`));
      }
      failBox.append(card);
    }
  } else {
    failBox.hidden = true;
  }
}

async function runAudit(showToast = true) {
  try {
    const summary = await runDroidfackerd(["audit", "--summary"]);
    renderAudit(summary);
    if (showToast) announce(`Audit complete: ${summary.clean_areas}/${summary.total_areas} clean.`);
  } catch (err) {
    if (showToast) announce(`Audit error: ${err.message}`);
  }
}

async function saveConfig() {
  addPackagesFromInput();
  const finalPkgs = wildcardAll ? ["*"] : targetPackages;
  const args = [
    "config", "set",
    "--abi-mode", document.getElementById("cfg-abi-mode").value,
    "--sync-system-build-prop", String(document.getElementById("cfg-sync-build-prop").checked),
    "--enable-susfs", String(document.getElementById("cfg-enable-susfs").checked),
    "--hide-translator-maps", String(document.getElementById("cfg-hide-translator").checked),
    "--spoof-proc-hw", String(document.getElementById("cfg-spoof-proc-hw").checked),
    "--spoof-battery", String(document.getElementById("cfg-spoof-battery").checked),
    "--zygisk-enabled", String(document.getElementById("cfg-zygisk-enabled").checked),
    "--spoof-uname", String(document.getElementById("cfg-spoof-uname").checked),
    "--spoof-supported-abis-jni", String(document.getElementById("cfg-spoof-abis-jni").checked),
    "--spoof-gpu", String(document.getElementById("cfg-spoof-gpu").checked),
    "--spoof-sensors", String(document.getElementById("cfg-spoof-sensors").checked),
    "--target-packages", finalPkgs.join(","),
  ];
  try {
    const res = await runDroidfackerd(args);
    const notes = [];
    if (res.zygisk_policy_refreshed) notes.push("Zygisk policy updated immediately.");
    if (res.reboot_required) notes.push("Cold restart needed for boot/SUSFS changes.");
    announce(`Saved. ${notes.join(" ")}`.trim());
    await refreshAll();
  } catch (err) {
    announce(`Save failed: ${err.message}`);
  }
}

const susfsUi = initSusfsUi({
  announce,
  openLogModal,
  onInspectUpdated: (insp) => {
    const userCount = (insp.rules ?? []).filter((r) => r.source === "user").length;
    const extCount = (insp.rules ?? []).filter((r) => r.source === "external").length;
    if (insp.status?.loaded) {
      document.getElementById("bento-susfs-sub").textContent =
        extCount > 0 ? `${userCount} saved · ${extCount} external` : `${userCount} user rule(s)`;
    }
  },
});

async function refreshAll() {
  try {
    const [status, profiles, cfg] = await Promise.all([
      runDroidfackerd(["status"]),
      runDroidfackerd(["profiles", "list"]),
      runDroidfackerd(["config", "get"]),
    ]);
    renderStatus(status, cfg);
    renderProfiles(profiles);
    renderConfig(cfg);
    await Promise.all([susfsUi.refreshSusfs(), runAudit(false)]);
  } catch (err) {
    announce(`Refresh failed: ${err.message}`);
  }
}

// --- Event Listeners ---
document.getElementById("btn-lang").addEventListener("click", () => {
  toggleLang();
  renderProfiles(cachedProfiles);
  renderAppPicker();
  susfsUi.rerenderForLang();
});

document.getElementById("btn-refresh").addEventListener("click", async () => {
  cachedLogs = null;
  appsLoadedIncludeSystem = null;
  await refreshAll();
  announce("Refreshed.");
});

document.getElementById("btn-quick-audit").addEventListener("click", async () => {
  activatePage("diag");
  await runAudit(true);
});

document.getElementById("btn-run-audit").addEventListener("click", () => runAudit(true));

document.getElementById("btn-apply-late").addEventListener("click", async () => {
  try {
    const res = await runDroidfackerd(["apply-late"]);
    announce(`apply-late finished (${res.warnings?.length ?? 0} warning(s)).`);
    await refreshAll();
  } catch (err) {
    announce(`apply-late failed: ${err.message}`);
  }
});

document.getElementById("btn-profile-auto").addEventListener("click", async () => {
  try {
    const res = await runDroidfackerd(["config", "set", "--profile", "auto"]);
    announce(`Profile set to auto.${res.reboot_required ? " Cold restart to apply." : ""}`);
    await refreshAll();
  } catch (err) {
    announce(`Failed: ${err.message}`);
  }
});

for (const btn of document.querySelectorAll(".js-save-config")) {
  btn.addEventListener("click", saveConfig);
}
for (const btn of document.querySelectorAll(".js-discard-config")) {
  btn.addEventListener("click", async () => {
    await refreshAll();
    announce("Unsaved edits discarded.");
  });
}

for (const btn of document.querySelectorAll("[data-log-key]")) {
  btn.addEventListener("click", async () => {
    try {
      if (!cachedLogs) cachedLogs = await runDroidfackerd(["logs"]);
      const key = btn.getAttribute("data-log-key");
      const title = btn.querySelector(".list-title")?.textContent ?? key;
      openLogModal(title, cachedLogs?.[key]);
    } catch (err) {
      announce(`Failed to load logs: ${err.message}`);
    }
  });
}

document.getElementById("btn-close-dialog").addEventListener("click", () => {
  if (typeof logDialog.close === "function") logDialog.close();
  else logDialog.removeAttribute("open");
});

applyI18n(document);
refreshAll();
