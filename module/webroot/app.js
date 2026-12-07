import { hasKsuBridge, runDroidfackerd } from "./ksu.js";
import { applyI18n, toggleLang } from "./i18n.js";
import { initSusfsUi } from "./susfs_ui.js";

const navItems = Array.from(document.querySelectorAll(".bottom-nav .nav-item"));
const pages = Array.from(document.querySelectorAll("main > .page"));
const envSub = document.getElementById("env-sub");
const liveStatus = document.getElementById("live-status");
const logDialog = document.getElementById("log-dialog");
const logDialogTitle = document.getElementById("log-dialog-title");
const logDialogContent = document.getElementById("log-dialog-content");

let cachedLogs = null;
let toastTimer = null;
let targetPackages = [];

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
}

for (const bar of document.querySelectorAll("[data-seg-group]")) {
  const group = bar.getAttribute("data-seg-group");
  for (const btn of bar.querySelectorAll(".seg-btn")) {
    btn.addEventListener("click", () => activateSegment(group, btn.getAttribute("data-seg")));
  }
}

// --- Target Package Chip Manager ---
function renderPackageChips() {
  const box = document.getElementById("pkg-chips");
  box.replaceChildren();
  if (!targetPackages.length) {
    box.append(el("span", "hint", "No target packages configured."));
    return;
  }
  for (const pkg of targetPackages) {
    const chip = el("span", "pkg-chip");
    chip.append(document.createTextNode(pkg));
    const del = el("button", "chip-del", "×");
    del.type = "button";
    del.setAttribute("aria-label", `Remove ${pkg}`);
    del.addEventListener("click", () => {
      targetPackages = targetPackages.filter((p) => p !== pkg);
      renderPackageChips();
    });
    chip.append(del);
    box.append(chip);
  }
}

function addPackagesFromInput() {
  const inp = document.getElementById("pkg-input");
  const raw = inp.value.trim();
  if (!raw) return;
  const parts = raw.split(/[\s,]+/).map((s) => s.trim()).filter(Boolean);
  for (const p of parts) {
    if (!targetPackages.includes(p)) targetPackages.push(p);
  }
  inp.value = "";
  renderPackageChips();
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
  heroPill.textContent = isLive ? "Active" : "Preview";
  heroPill.className = `pill ${isLive ? "pill-ok" : "pill-warn"}`;

  const heroChips = document.getElementById("hero-chips");
  heroChips.replaceChildren(
    el("span", "pill pill-muted", `ABI: ${status.effective_abi_mode}`),
    el("span", "pill pill-muted", `SDK ${status.live_sdk ?? "?"}`),
    el("span", `pill ${status.susfs?.loaded ? "pill-ok" : "pill-warn"}`, status.susfs?.loaded ? `SUSFS ${status.susfs.version ?? ""}`.trim() : "No SUSFS"),
  );

  // Bento tiles
  document.getElementById("bento-profile-val").textContent = status.resolved_profile_id ?? status.configured_profile;
  document.getElementById("bento-profile-sub").textContent = `mode: ${status.configured_profile}`;

  document.getElementById("bento-susfs-val").textContent = status.susfs?.loaded
    ? status.susfs.version ?? "Loaded"
    : "Inactive";
  document.getElementById("bento-susfs-sub").textContent = status.susfs?.variant ?? "Tap to manage";

  const pkgCount = cfg?.zygisk?.target_packages?.length ?? 0;
  document.getElementById("bento-zygisk-val").textContent = status.zygisk_enabled ? `${pkgCount} apps` : "Off";
  document.getElementById("bento-zygisk-sub").textContent = status.zygisk_enabled ? "GPU / ABI / Sensors" : "Disabled";

  // SUSFS feature chips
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
  const container = document.getElementById("profiles-list");
  container.replaceChildren();
  if (!profiles.length) {
    container.append(el("p", "hint", "No .toml profiles found."));
    return;
  }
  for (const p of profiles) {
    const card = el("article", `profile-card${p.active ? " is-active" : ""}`);
    const head = el("div", "card-head");
    head.style.marginBottom = "0";
    head.append(el("h3", null, p.id));
    head.append(
      el("span", `pill ${p.valid_for_live_sdk ? "pill-ok" : "pill-warn"}`, p.valid_for_live_sdk ? `SDK ${p.target_sdk} ✓` : `SDK ${p.target_sdk}`)
    );
    card.append(head);
    card.append(el("div", "profile-meta", p.name));
    const ramGb = p.ram_kb ? `${(p.ram_kb / 1024 / 1024).toFixed(1)} GB` : "—";
    card.append(el("div", "profile-meta", `${p.soc ?? "SoC"} · ${p.gpu_name ?? "GPU"} · ${p.cpu_cores ?? "?"}c · ${ramGb}`));
    card.append(el("code", "profile-meta", p.fingerprint));
    if (p.issues?.length) {
      card.append(el("div", "pill pill-err", p.issues.map((i) => `[${i.code}] ${i.message}`).join("; ")));
    }
    const btn = el("button", `btn btn-sm ${p.active ? "btn-secondary" : "btn-primary"}`, p.active ? "Active" : "Select Profile");
    btn.type = "button";
    btn.disabled = p.active;
    btn.addEventListener("click", async () => {
      try {
        btn.disabled = true;
        const res = await runDroidfackerd(["config", "set", "--profile", p.id]);
        announce(`Selected '${p.id}'.${res.reboot_required ? " Cold restart required." : ""}`);
        await refreshAll();
      } catch (err) {
        announce(`Failed: ${err.message}`);
        btn.disabled = false;
      }
    });
    card.append(btn);
    container.append(card);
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
  targetPackages = [...(z.target_packages ?? [])];
  renderPackageChips();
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

  document.getElementById("bento-audit-val").textContent = summary.ok ? `${summary.clean_areas}/${summary.total_areas}` : `${summary.failed_areas} fail`;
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
    "--target-packages", targetPackages.join(","),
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
  susfsUi.rerenderForLang();
});

document.getElementById("btn-refresh").addEventListener("click", async () => {
  cachedLogs = null;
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
