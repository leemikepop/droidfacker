import { hasKsuBridge, runDroidfackerd } from "./ksu.js";
import { applyI18n, toggleLang } from "./i18n.js";
import { initSusfsUi } from "./susfs_ui.js";

const tabs = Array.from(document.querySelectorAll('[role="tab"]'));
const panels = Array.from(document.querySelectorAll('[role="tabpanel"]'));
const envBadge = document.getElementById("env-badge");
const liveStatus = document.getElementById("live-status");
const logDialog = document.getElementById("log-dialog");
const logDialogTitle = document.getElementById("log-dialog-title");
const logDialogContent = document.getElementById("log-dialog-content");

let cachedLogs = null;
let toastTimer = null;

function announce(message) {
  liveStatus.textContent = message;
  liveStatus.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => {
    liveStatus.hidden = true;
  }, 4500);
}

function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined && text !== null) node.textContent = String(text);
  return node;
}

function setKvList(container, entries) {
  container.replaceChildren();
  for (const [k, v] of entries) {
    container.append(el("dt", null, k), el("dd", null, v ?? "—"));
  }
}

function activateTab(targetTab, moveFocus = false) {
  for (const tab of tabs) {
    const selected = tab === targetTab;
    tab.setAttribute("aria-selected", String(selected));
    tab.tabIndex = selected ? 0 : -1;
  }
  const activePanelId = targetTab.getAttribute("aria-controls");
  for (const panel of panels) {
    panel.hidden = panel.id !== activePanelId;
  }
  document.title = `${targetTab.textContent} | droidfacker`;
  if (moveFocus) targetTab.focus();
}

for (const tab of tabs) {
  tab.addEventListener("click", () => activateTab(tab));
  tab.addEventListener("keydown", (e) => {
    const idx = tabs.indexOf(tab);
    let next = -1;
    if (e.key === "ArrowRight") next = (idx + 1) % tabs.length;
    else if (e.key === "ArrowLeft") next = (idx - 1 + tabs.length) % tabs.length;
    else if (e.key === "Home") next = 0;
    else if (e.key === "End") next = tabs.length - 1;
    if (next >= 0) {
      e.preventDefault();
      activateTab(tabs[next], true);
    }
  });
}

function renderStatus(status) {
  const isLive = hasKsuBridge();
  envBadge.textContent = isLive
    ? `v${status.version} · ${status.arch}`
    : `Preview Mode · ${status.arch}`;
  envBadge.className = `pill ${isLive ? "pill-ok" : "pill-warn"}`;

  setKvList(document.getElementById("identity-kv"), [
    ["Live Model", status.live_model ?? "Unknown"],
    ["Fingerprint", status.live_fingerprint ?? "Unknown"],
    ["Live SDK", status.live_sdk ?? "Unknown"],
    ["Configured Profile", status.configured_profile],
    ["Resolved Profile", status.resolved_profile_id ?? "None"],
  ]);

  const susfsText = status.susfs?.loaded
    ? `${status.susfs.version ?? "loaded"} (${status.susfs.variant ?? "LKM"})`
    : "Not detected";

  setKvList(document.getElementById("runtime-kv"), [
    ["Architecture", status.arch],
    ["Effective ABI Mode", status.effective_abi_mode],
    ["SUSFS", susfsText],
    ["Zygisk Hooks", status.zygisk_enabled ? "Enabled" : "Disabled"],
    ["Boot State File", status.last_state_exists ? "Present" : "Missing"],
  ]);

  const featRow = document.getElementById("susfs-features");
  featRow.replaceChildren();
  const feats = status.susfs?.features ?? [];
  for (const f of feats) {
    const shortName = f.replace(/^CONFIG_KSU_SUSFS_/, "");
    featRow.append(el("span", "pill pill-muted", shortName));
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
    head.append(el("h3", null, p.id));

    const badge = el(
      "span",
      `pill ${p.valid_for_live_sdk ? "pill-ok" : "pill-warn"}`,
      p.valid_for_live_sdk ? `SDK ${p.target_sdk} Match` : `SDK ${p.target_sdk} Mismatch`
    );
    head.append(badge);
    card.append(head);

    card.append(el("div", "profile-meta", p.name));
    const ramGb = p.ram_kb ? `${(p.ram_kb / 1024 / 1024).toFixed(1)} GB` : "—";
    card.append(
      el(
        "div",
        "profile-meta",
        `${p.soc ?? "Unknown SoC"} · GPU: ${p.gpu_name ?? "—"} · ${p.cpu_cores ?? "?"} cores · ${ramGb}`
      )
    );
    card.append(el("code", "profile-meta", p.fingerprint));

    if (p.issues?.length) {
      const issueText = p.issues.map((i) => `[${i.code}] ${i.message}`).join("; ");
      card.append(el("div", "pill pill-err", issueText));
    }

    const btn = el("button", `btn ${p.active ? "btn-secondary" : "btn-primary"}`, p.active ? "Active Profile" : "Select Profile");
    btn.type = "button";
    btn.disabled = p.active;
    btn.setAttribute("aria-label", `Select profile ${p.id}`);
    btn.addEventListener("click", async () => {
      try {
        btn.disabled = true;
        const res = await runDroidfackerd(["config", "set", "--profile", p.id]);
        announce(`Selected profile '${p.id}'.${res.reboot_required ? " Cold reboot to apply boot properties." : ""}`);
        await refreshAll();
      } catch (err) {
        announce(`Failed to select profile: ${err.message}`);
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
  document.getElementById("cfg-target-packages").value = (z.target_packages ?? []).join("\n");
}

function renderAudit(summary) {
  const banner = document.getElementById("audit-summary-banner");
  banner.textContent = summary.ok
    ? `PASS: All ${summary.clean_areas} / ${summary.total_areas} property areas are forensically pristine.`
    : `FAIL: ${summary.failed_areas} of ${summary.total_areas} property areas reported findings.`;
  banner.className = `audit-banner ${summary.ok ? "is-ok" : "is-err"}`;

  const tbody = document.getElementById("audit-table-body");
  tbody.replaceChildren();
  const rows = [
    ["Total Property Areas", summary.total_areas],
    ["Clean Areas", summary.clean_areas],
    ["Failed Areas", summary.failed_areas],
  ];
  for (const [label, val] of rows) {
    const tr = document.createElement("tr");
    const th = el("th", null, label);
    th.scope = "row";
    tr.append(th, el("td", null, val));
    tbody.append(tr);
  }

  const failBox = document.getElementById("audit-failures");
  failBox.replaceChildren();
  if (summary.failed_reports?.length) {
    failBox.hidden = false;
    for (const r of summary.failed_reports) {
      const card = el("div", "profile-card");
      card.append(el("h3", null, r.area_name));
      for (const f of r.findings ?? []) {
        card.append(el("div", "profile-meta", `[${f.code}] ${f.detail}`));
      }
      failBox.append(card);
    }
  } else {
    failBox.hidden = true;
  }
}

async function runAudit() {
  try {
    const summary = await runDroidfackerd(["audit", "--summary"]);
    renderAudit(summary);
    announce(`Audit complete: ${summary.clean_areas}/${summary.total_areas} clean.`);
  } catch (err) {
    announce(`Audit error: ${err.message}`);
  }
}

async function loadLogs(showToast = false) {
  try {
    cachedLogs = await runDroidfackerd(["logs"]);
    if (showToast) announce("Logs refreshed.");
  } catch (err) {
    announce(`Failed to read logs: ${err.message}`);
  }
}

function openLogModal(title, content) {
  logDialogTitle.textContent = title;
  logDialogContent.textContent = content ?? "(File not present yet)";
  if (typeof logDialog.showModal === "function") {
    logDialog.showModal();
  } else {
    logDialog.setAttribute("open", "");
  }
}

const susfsUi = initSusfsUi({ announce, openLogModal });

async function refreshAll() {
  try {
    const [status, profiles, cfg] = await Promise.all([
      runDroidfackerd(["status"]),
      runDroidfackerd(["profiles", "list"]),
      runDroidfackerd(["config", "get"]),
    ]);
    renderStatus(status);
    renderProfiles(profiles);
    renderConfig(cfg);
    await susfsUi.refreshSusfs();
  } catch (err) {
    announce(`Refresh failed: ${err.message}`);
  }
}

document.getElementById("btn-lang").addEventListener("click", () => {
  toggleLang();
  susfsUi.rerenderForLang();
});

document.getElementById("btn-refresh").addEventListener("click", async () => {
  await refreshAll();
  announce("Status refreshed.");
});

document.getElementById("btn-quick-audit").addEventListener("click", async () => {
  activateTab(document.getElementById("tab-audit"));
  await runAudit();
});

document.getElementById("btn-run-audit").addEventListener("click", runAudit);

document.getElementById("btn-apply-late").addEventListener("click", async () => {
  try {
    const res = await runDroidfackerd(["apply-late"]);
    const warnCount = res.warnings?.length ?? 0;
    announce(`apply-late finished (${warnCount} warning(s)).`);
    await refreshAll();
  } catch (err) {
    announce(`apply-late failed: ${err.message}`);
  }
});

document.getElementById("btn-profile-auto").addEventListener("click", async () => {
  try {
    const res = await runDroidfackerd(["config", "set", "--profile", "auto"]);
    announce(`Profile set to auto.${res.reboot_required ? " Cold reboot to apply." : ""}`);
    await refreshAll();
  } catch (err) {
    announce(`Failed to set auto profile: ${err.message}`);
  }
});

document.getElementById("settings-form").addEventListener("submit", async (e) => {
  e.preventDefault();
  const pkgsRaw = document.getElementById("cfg-target-packages").value;
  const pkgsCsv = pkgsRaw
    .split(/[\n,]+/)
    .map((s) => s.trim())
    .filter(Boolean)
    .join(",");

  const args = [
    "config",
    "set",
    "--abi-mode",
    document.getElementById("cfg-abi-mode").value,
    "--sync-system-build-prop",
    String(document.getElementById("cfg-sync-build-prop").checked),
    "--enable-susfs",
    String(document.getElementById("cfg-enable-susfs").checked),
    "--hide-translator-maps",
    String(document.getElementById("cfg-hide-translator").checked),
    "--spoof-proc-hw",
    String(document.getElementById("cfg-spoof-proc-hw").checked),
    "--spoof-battery",
    String(document.getElementById("cfg-spoof-battery").checked),
    "--zygisk-enabled",
    String(document.getElementById("cfg-zygisk-enabled").checked),
    "--spoof-uname",
    String(document.getElementById("cfg-spoof-uname").checked),
    "--spoof-supported-abis-jni",
    String(document.getElementById("cfg-spoof-abis-jni").checked),
    "--spoof-gpu",
    String(document.getElementById("cfg-spoof-gpu").checked),
    "--spoof-sensors",
    String(document.getElementById("cfg-spoof-sensors").checked),
    "--target-packages",
    pkgsCsv,
  ];

  try {
    const res = await runDroidfackerd(args);
    const notes = [];
    if (res.zygisk_policy_refreshed) notes.push("Zygisk policy updated immediately.");
    if (res.reboot_required) notes.push("Cold reboot required for boot/SUSFS changes.");
    announce(`Configuration saved. ${notes.join(" ")}`.trim());
    await refreshAll();
  } catch (err) {
    announce(`Save failed: ${err.message}`);
  }
});

document.getElementById("btn-reload-settings").addEventListener("click", async () => {
  await refreshAll();
  announce("Unsaved edits discarded.");
});

document.getElementById("btn-load-logs").addEventListener("click", () => loadLogs(true));

for (const btn of document.querySelectorAll("[data-log-key]")) {
  btn.addEventListener("click", async () => {
    if (!cachedLogs) await loadLogs(false);
    const key = btn.getAttribute("data-log-key");
    openLogModal(btn.textContent, cachedLogs?.[key]);
  });
}

document.getElementById("btn-close-dialog").addEventListener("click", () => {
  if (typeof logDialog.close === "function") {
    logDialog.close();
  } else {
    logDialog.removeAttribute("open");
  }
});

applyI18n(document);
refreshAll();
