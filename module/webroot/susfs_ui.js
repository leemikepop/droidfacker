// SUSFS Rule Manager WebUI controller (dual-arch: ARM64 supercall + x86_64 susfs_guard_lkm /proc).
import { runDroidfackerd } from "./ksu.js";
import { getLang, t } from "./i18n.js";

function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined && text !== null) node.textContent = String(text);
  return node;
}

function encodeUtf8Base64(text) {
  const bytes = new TextEncoder().encode(text);
  let bin = "";
  for (let i = 0; i < bytes.length; i += 1) {
    bin += String.fromCharCode(bytes[i]);
  }
  return btoa(bin);
}

function quoteRuleArg(val) {
  const s = String(val);
  if (!s || /[\s'"#\\;|&$`<>]/.test(s)) {
    if (!s.includes("'")) return `'${s}'`;
    return `"${s.replace(/\\/g, "\\\\").replace(/"/g, '\\"')}"`;
  }
  return s;
}

function openDialog(dlg) {
  if (typeof dlg.showModal === "function") dlg.showModal();
  else dlg.setAttribute("open", "");
}

function closeDialog(dlg) {
  if (typeof dlg.close === "function") dlg.close();
  else dlg.removeAttribute("open");
}

function stateBadgeInfo(state) {
  switch (state) {
    case "saved_active":
      return { cls: "pill-ok", label: t("susfs_state_saved_active") };
    case "saved_inactive":
      return { cls: "pill-warn", label: t("susfs_state_saved_inactive") };
    case "saved_disabled":
      return { cls: "pill-muted", label: t("susfs_state_saved_disabled") };
    case "saved_unverified":
      return { cls: "pill-warn", label: t("susfs_state_saved_unverified") };
    case "active_unsaved":
      return { cls: "pill-info", label: t("susfs_state_active_unsaved") };
    case "builtin":
      return { cls: "pill-muted", label: t("susfs_state_builtin") };
    case "system_ours":
      return { cls: "pill-muted", label: t("susfs_state_system_ours") };
    default:
      return { cls: "pill-muted", label: state };
  }
}

export function initSusfsUi({ announce, openLogModal }) {
  let latestInspect = null;
  let activeFilter = "all";
  let showBuiltin = false;
  let showOurs = false;

  const bannerEl = document.getElementById("susfs-mode-banner");
  const kstatWarnEl = document.getElementById("susfs-kstat-banner");
  const statusKv = document.getElementById("susfs-status-kv");
  const capRow = document.getElementById("susfs-cap-row");
  const rulesListEl = document.getElementById("susfs-rules-list");
  const parseErrBox = document.getElementById("susfs-parse-errors");
  const advCard = document.getElementById("susfs-advanced-card");

  const chkHideMnts = document.getElementById("susfs-set-hide-mnts");
  const chkLog = document.getElementById("susfs-set-log");
  const chkAvc = document.getElementById("susfs-set-avc");
  const inpUnameRel = document.getElementById("susfs-uname-rel");
  const inpUnameVer = document.getElementById("susfs-uname-ver");
  const inpBootcfg = document.getElementById("susfs-bootcfg-file");
  const bootcfgPre = document.getElementById("susfs-bootcfg-preview");

  const dlgAdd = document.getElementById("susfs-add-dialog");
  const dlgPresets = document.getElementById("susfs-presets-dialog");
  const dlgRaw = document.getElementById("susfs-raw-dialog");
  const rawArea = document.getElementById("susfs-raw-textarea");
  const rawErrEl = document.getElementById("susfs-raw-error");

  const addTypeSel = document.getElementById("susfs-add-type");
  const addPathField = document.getElementById("susfs-add-path-wrap");
  const addRedirectFields = document.getElementById("susfs-add-redirect-wrap");
  const addKstatFields = document.getElementById("susfs-add-kstat-wrap");
  const addForm = document.getElementById("susfs-add-form");
  const addErrEl = document.getElementById("susfs-add-error");

  function setControlsDisabled(disabled) {
    for (const id of [
      "susfs-btn-add",
      "susfs-btn-presets",
      "susfs-btn-raw",
      "susfs-btn-apply-all",
      "susfs-set-hide-mnts",
      "susfs-set-log",
      "susfs-set-avc",
      "susfs-btn-uname-apply",
      "susfs-btn-uname-reset",
      "susfs-btn-bootcfg-apply",
    ]) {
      const node = document.getElementById(id);
      if (node) node.disabled = disabled;
    }
  }

  function renderStatus(data) {
    const caps = data.capabilities ?? {};
    const st = data.status ?? {};

    if (!caps.supercall) {
      bannerEl.hidden = false;
      bannerEl.className = "audit-banner is-err";
      bannerEl.textContent = t("susfs_not_loaded_banner");
      setControlsDisabled(true);
    } else if (!caps.proc_inspect) {
      bannerEl.hidden = false;
      bannerEl.className = "audit-banner is-warn";
      bannerEl.textContent = t("susfs_upstream_banner");
      setControlsDisabled(false);
    } else {
      bannerEl.hidden = true;
      setControlsDisabled(false);
    }

    if (data.kstat_layer_inactive) {
      kstatWarnEl.hidden = false;
      kstatWarnEl.textContent = t("susfs_kstat_inactive_banner");
    } else {
      kstatWarnEl.hidden = true;
    }

    const lastApplyText = data.last_apply
      ? `${data.last_apply.succeeded}/${data.last_apply.total_attempted} OK (${data.last_apply.stage})`
      : t("susfs_none");

    statusKv.replaceChildren();
    const rows = [
      ["SUSFS", st.loaded ? `${st.version ?? "loaded"} (${st.variant ?? "kernel"})` : "Not loaded"],
      ["Rules File", data.rules_path],
      [t("susfs_last_apply"), lastApplyText],
    ];
    if (st.module_card_description) {
      rows.push(["LKM Module", st.module_card_description]);
    }
    for (const [k, v] of rows) {
      statusKv.append(el("dt", null, k), el("dd", null, v ?? "—"));
    }

    capRow.replaceChildren();
    const capItems = [
      [t("susfs_cap_supercall"), Boolean(caps.supercall)],
      [t("susfs_cap_proc"), Boolean(caps.proc_inspect)],
      [t("susfs_cap_bootd"), Boolean(caps.boot_hook_dir)],
    ];
    for (const [label, ok] of capItems) {
      capRow.append(el("span", `pill ${ok ? "pill-ok" : "pill-muted"}`, `${ok ? "✓ " : "— "}${label}`));
    }
  }

  function renderSettings(data) {
    const s = data.settings ?? {};
    chkHideMnts.checked = Boolean(s.hide_sus_mnts);
    chkLog.checked = Boolean(s.enable_log);
    chkAvc.checked = Boolean(s.avc_spoof);
    if (document.activeElement !== inpUnameRel) {
      inpUnameRel.value = s.uname_release ?? "";
    }
    if (document.activeElement !== inpUnameVer) {
      inpUnameVer.value = s.uname_version ?? "";
    }
    bootcfgPre.textContent = s.bootconfig_preview || "(unavailable)";
  }

  function renderRules(data) {
    const canEdit = Boolean(data.capabilities?.supercall);
    parseErrBox.replaceChildren();
    if (data.parse_errors?.length) {
      parseErrBox.hidden = false;
      for (const e of data.parse_errors) {
        parseErrBox.append(el("div", "pill pill-err", `Line ${e.line_no}: ${e.message}`));
      }
    } else {
      parseErrBox.hidden = true;
    }

    const filtered = (data.rules ?? []).filter((r) => {
      if (r.source === "susfs_ours" && !showOurs) return false;
      if (r.source === "droidfacker" && !showBuiltin) return false;
      if (activeFilter !== "all" && r.category !== activeFilter) return false;
      return true;
    });

    rulesListEl.replaceChildren();
    if (!filtered.length) {
      rulesListEl.append(el("p", "hint", t("susfs_empty_rules")));
      return;
    }

    for (const rule of filtered) {
      const row = el("article", "rule-row");
      const top = el("div", "rule-top");
      const titleWrap = el("div", "rule-title");
      titleWrap.append(el("code", "rule-cmd", rule.command));
      const badge = stateBadgeInfo(rule.state);
      titleWrap.append(el("span", `pill ${badge.cls}`, badge.label));
      if (rule.line_no) {
        titleWrap.append(el("span", "pill pill-muted", `L${rule.line_no}`));
      }
      top.append(titleWrap);
      row.append(top);

      row.append(el("div", "rule-target", rule.display));

      if (rule.error_detail) {
        row.append(el("div", "rule-err", `↳ ${rule.error_detail}`));
      }

      const actions = el("div", "rule-actions");

      if (rule.source === "user" && rule.line_no && canEdit) {
        if (rule.state === "saved_inactive" || rule.state === "saved_unverified") {
          const btnApply = el("button", "btn btn-sm btn-primary", t("susfs_act_apply"));
          btnApply.type = "button";
          btnApply.addEventListener("click", async () => {
            try {
              const rep = await runDroidfackerd(["susfs", "apply", "--stage", "manual", "--line", String(rule.line_no)]);
              announce(rep.failed ? `Apply failed (${rep.items?.[0]?.error_detail ?? "error"})` : `Applied line ${rule.line_no}.`);
              await refreshSusfs();
            } catch (err) {
              announce(`Apply error: ${err.message}`);
            }
          });
          actions.append(btnApply);
        }

        const btnToggle = el(
          "button",
          "btn btn-sm btn-secondary",
          rule.enabled ? t("susfs_act_disable") : t("susfs_act_enable")
        );
        btnToggle.type = "button";
        btnToggle.addEventListener("click", async () => {
          try {
            const nextEnabled = !rule.enabled;
            const args = ["susfs", "toggle", "--line", String(rule.line_no), "--enabled", String(nextEnabled)];
            if (nextEnabled) args.push("--apply");
            const res = await runDroidfackerd(args);
            announce(res.reboot_required ? `${res.message} ${t("susfs_reboot_note")}` : res.message);
            await refreshSusfs();
          } catch (err) {
            announce(`Toggle failed: ${err.message}`);
          }
        });
        actions.append(btnToggle);

        const btnDel = el("button", "btn btn-sm btn-danger", t("susfs_act_delete"));
        btnDel.type = "button";
        btnDel.addEventListener("click", async () => {
          try {
            const res = await runDroidfackerd(["susfs", "delete", "--line", String(rule.line_no), "--live"]);
            announce(res.reboot_required ? `${res.message} ${t("susfs_reboot_note")}` : res.message);
            await refreshSusfs();
          } catch (err) {
            announce(`Delete failed: ${err.message}`);
          }
        });
        actions.append(btnDel);
      } else if (rule.source === "external" && canEdit) {
        if (rule.adopt_rule) {
          const btnAdopt = el("button", "btn btn-sm btn-secondary", t("susfs_act_adopt"));
          btnAdopt.type = "button";
          btnAdopt.addEventListener("click", async () => {
            try {
              const res = await runDroidfackerd(["susfs", "adopt", "--rule", rule.adopt_rule]);
              announce(res.message);
              await refreshSusfs();
            } catch (err) {
              announce(`Adopt failed: ${err.message}`);
            }
          });
          actions.append(btnAdopt);
        }
        if (rule.can_delete_live && rule.live_delete_kind && rule.live_delete_target) {
          const btnDelLive = el("button", "btn btn-sm btn-danger", t("susfs_act_delete_live"));
          btnDelLive.type = "button";
          btnDelLive.addEventListener("click", async () => {
            try {
              await runDroidfackerd([
                "susfs",
                "delete-live",
                "--kind",
                rule.live_delete_kind,
                "--target",
                rule.live_delete_target,
              ]);
              announce(t("susfs_ext_delete_warn"));
              await refreshSusfs();
            } catch (err) {
              announce(`Live delete failed: ${err.message}`);
            }
          });
          actions.append(btnDelLive);
        }
      }

      if (actions.childElementCount > 0) {
        row.append(actions);
      }
      rulesListEl.append(row);
    }
  }

  function renderAdvanced(data) {
    const adv = data.advanced ?? {};
    advCard.hidden = !adv.available;
    if (!adv.available) return;

    const mntList = document.getElementById("susfs-adv-mounts-list");
    mntList.replaceChildren();
    for (const prefix of adv.hide_mounts_prefixes ?? []) {
      const chip = el("span", "pill pill-muted adv-chip");
      chip.append(document.createTextNode(prefix + " "));
      const x = el("button", "chip-del", "×");
      x.type = "button";
      x.setAttribute("aria-label", `Remove ${prefix}`);
      x.addEventListener("click", async () => {
        try {
          await runDroidfackerd(["susfs", "advanced", "--kind", "hide_mounts", "--op", "del", "--value", prefix]);
          announce(`Removed mount prefix '${prefix}'.`);
          await refreshSusfs();
        } catch (err) {
          announce(err.message);
        }
      });
      chip.append(x);
      mntList.append(chip);
    }

    const modList = document.getElementById("susfs-adv-modules-list");
    modList.replaceChildren();
    for (const modName of adv.hide_modules_names ?? []) {
      const chip = el("span", "pill pill-muted adv-chip");
      chip.append(document.createTextNode(modName + " "));
      const x = el("button", "chip-del", "×");
      x.type = "button";
      x.setAttribute("aria-label", `Remove ${modName}`);
      x.addEventListener("click", async () => {
        try {
          await runDroidfackerd(["susfs", "advanced", "--kind", "hide_modules", "--op", "del", "--value", modName]);
          announce(`Removed hidden module '${modName}'.`);
          await refreshSusfs();
        } catch (err) {
          announce(err.message);
        }
      });
      chip.append(x);
      modList.append(chip);
    }
  }

  function renderPresetsModal() {
    const box = document.getElementById("susfs-presets-list");
    box.replaceChildren();
    const isZh = getLang() === "zh-TW";
    for (const preset of latestInspect?.presets ?? []) {
      const card = el("article", "profile-card");
      card.append(el("h3", null, isZh ? preset.title_zh : preset.title_en));
      card.append(el("div", "profile-meta", isZh ? preset.description_zh : preset.description_en));
      const ul = el("ul", "preset-rules");
      for (const r of preset.rules ?? []) {
        const li = document.createElement("li");
        li.append(el("code", null, r.rule), document.createTextNode(` — ${r.reason}`));
        ul.append(li);
      }
      card.append(ul);
      const btn = el("button", "btn btn-primary", isZh ? "加入並立即套用" : "Add & Apply Preset");
      btn.type = "button";
      btn.addEventListener("click", async () => {
        try {
          const res = await runDroidfackerd(["susfs", "apply-preset", "--id", preset.id, "--apply"]);
          closeDialog(dlgPresets);
          announce(res.message);
          await refreshSusfs();
        } catch (err) {
          announce(`Preset failed: ${err.message}`);
        }
      });
      card.append(btn);
      box.append(card);
    }
  }

  function renderAll() {
    if (!latestInspect) return;
    renderStatus(latestInspect);
    renderSettings(latestInspect);
    renderRules(latestInspect);
    renderAdvanced(latestInspect);
  }

  async function refreshSusfs() {
    try {
      latestInspect = await runDroidfackerd(["susfs", "inspect"]);
      renderAll();
    } catch (err) {
      announce(`SUSFS inspect failed: ${err.message}`);
    }
  }

  // Filter buttons
  for (const btn of document.querySelectorAll("[data-susfs-filter]")) {
    btn.addEventListener("click", () => {
      activeFilter = btn.getAttribute("data-susfs-filter");
      for (const b of document.querySelectorAll("[data-susfs-filter]")) {
        b.setAttribute("aria-pressed", String(b === btn));
      }
      if (latestInspect) renderRules(latestInspect);
    });
  }

  document.getElementById("susfs-chk-builtin").addEventListener("change", (e) => {
    showBuiltin = e.target.checked;
    if (latestInspect) renderRules(latestInspect);
  });
  document.getElementById("susfs-chk-ours").addEventListener("change", (e) => {
    showOurs = e.target.checked;
    if (latestInspect) renderRules(latestInspect);
  });

  // Quick toggle settings
  async function applyToggleSetting(key, checked) {
    try {
      const res = await runDroidfackerd([
        "susfs",
        "setting",
        "--key",
        key,
        "--value",
        checked ? "1" : "0",
        "--save",
      ]);
      announce(res.message);
      await refreshSusfs();
    } catch (err) {
      announce(`Setting error: ${err.message}`);
    }
  }
  chkHideMnts.addEventListener("change", (e) => applyToggleSetting("hide_mounts", e.target.checked));
  chkLog.addEventListener("change", (e) => applyToggleSetting("enable_log", e.target.checked));
  chkAvc.addEventListener("change", (e) => applyToggleSetting("avc_spoof", e.target.checked));

  document.getElementById("susfs-btn-uname-apply").addEventListener("click", async () => {
    const rel = inpUnameRel.value.trim() || "default";
    const ver = inpUnameVer.value.trim() || "default";
    try {
      const res = await runDroidfackerd([
        "susfs",
        "setting",
        "--key",
        "uname",
        "--value",
        rel,
        "--value2",
        ver,
        "--save",
      ]);
      announce(res.message);
      await refreshSusfs();
    } catch (err) {
      announce(`uname error: ${err.message}`);
    }
  });

  document.getElementById("susfs-btn-uname-reset").addEventListener("click", async () => {
    try {
      const res = await runDroidfackerd([
        "susfs",
        "setting",
        "--key",
        "uname",
        "--value",
        "default",
        "--value2",
        "default",
        "--save",
      ]);
      announce(res.message);
      await refreshSusfs();
    } catch (err) {
      announce(`uname reset error: ${err.message}`);
    }
  });

  document.getElementById("susfs-btn-bootcfg-apply").addEventListener("click", async () => {
    const file = inpBootcfg.value.trim();
    if (!file) {
      announce("Enter a fake bootconfig file path first.");
      return;
    }
    try {
      const res = await runDroidfackerd([
        "susfs",
        "setting",
        "--key",
        "bootconfig",
        "--value",
        file,
        "--save",
      ]);
      announce(`${res.message} ${t("susfs_bootconfig_warn")}`);
      await refreshSusfs();
    } catch (err) {
      announce(`bootconfig error: ${err.message}`);
    }
  });

  // Add Rule Modal dynamic fields
  function syncAddFormVisibility() {
    const kind = addTypeSel.value;
    addPathField.hidden = kind === "add_open_redirect";
    addRedirectFields.hidden = kind !== "add_open_redirect";
    addKstatFields.hidden = kind !== "add_sus_kstat_statically";
    addErrEl.hidden = true;
  }
  addTypeSel.addEventListener("change", syncAddFormVisibility);

  document.getElementById("susfs-btn-add").addEventListener("click", () => {
    addForm.reset();
    syncAddFormVisibility();
    openDialog(dlgAdd);
  });
  document.getElementById("susfs-add-close").addEventListener("click", () => closeDialog(dlgAdd));

  addForm.addEventListener("submit", async (e) => {
    e.preventDefault();
    addErrEl.hidden = true;
    const kind = addTypeSel.value;
    const applyNow = document.getElementById("susfs-add-apply-now").checked;
    let ruleLine = "";

    if (kind === "add_open_redirect") {
      const target = document.getElementById("susfs-add-target").value.trim();
      const redir = document.getElementById("susfs-add-redirected").value.trim();
      const uid = document.getElementById("susfs-add-uid").value;
      if (!target || !redir || target.length > 255 || redir.length > 255) {
        addErrEl.textContent = "Target and redirected paths are required (max 255 bytes each).";
        addErrEl.hidden = false;
        return;
      }
      ruleLine = `add_open_redirect ${quoteRuleArg(target)} ${quoteRuleArg(redir)} ${uid}`;
    } else if (kind === "add_sus_kstat_statically") {
      const p = document.getElementById("susfs-add-path").value.trim();
      if (!p || p.length > 255) {
        addErrEl.textContent = "Path is required (max 255 bytes).";
        addErrEl.hidden = false;
        return;
      }
      const fieldIds = [
        "kstat-ino", "kstat-dev", "kstat-nlink", "kstat-size",
        "kstat-atime", "kstat-atime-ns", "kstat-mtime", "kstat-mtime-ns",
        "kstat-ctime", "kstat-ctime-ns", "kstat-blocks", "kstat-blksize",
      ];
      const vals = fieldIds.map((id) => document.getElementById(id).value.trim() || "default");
      ruleLine = `add_sus_kstat_statically ${quoteRuleArg(p)} ${vals.join(" ")}`;
    } else {
      const p = document.getElementById("susfs-add-path").value.trim();
      if (!p || p.length > 255) {
        addErrEl.textContent = "Path is required (max 255 bytes).";
        addErrEl.hidden = false;
        return;
      }
      ruleLine = `${kind} ${quoteRuleArg(p)}`;
    }

    try {
      const args = ["susfs", "add", "--rule", ruleLine];
      if (applyNow) args.push("--apply");
      const res = await runDroidfackerd(args);
      closeDialog(dlgAdd);
      announce(res.message);
      await refreshSusfs();
    } catch (err) {
      addErrEl.textContent = err.message;
      addErrEl.hidden = false;
    }
  });

  // Presets Modal
  document.getElementById("susfs-btn-presets").addEventListener("click", () => {
    renderPresetsModal();
    openDialog(dlgPresets);
  });
  document.getElementById("susfs-presets-close").addEventListener("click", () => closeDialog(dlgPresets));

  // Raw Rules Modal
  document.getElementById("susfs-btn-raw").addEventListener("click", () => {
    rawArea.value = latestInspect?.raw_rules_text ?? "";
    rawErrEl.hidden = true;
    openDialog(dlgRaw);
  });
  document.getElementById("susfs-raw-close").addEventListener("click", () => closeDialog(dlgRaw));
  document.getElementById("susfs-raw-save").addEventListener("click", async () => {
    rawErrEl.hidden = true;
    try {
      const b64 = encodeUtf8Base64(rawArea.value);
      const res = await runDroidfackerd(["susfs", "set-raw", "--content-b64", b64]);
      closeDialog(dlgRaw);
      announce(res.message);
      await refreshSusfs();
    } catch (err) {
      rawErrEl.textContent = err.message;
      rawErrEl.hidden = false;
    }
  });

  // Apply All & Apply Log
  document.getElementById("susfs-btn-apply-all").addEventListener("click", async () => {
    try {
      const rep = await runDroidfackerd(["susfs", "apply", "--stage", "manual"]);
      announce(`Applied ${rep.succeeded}/${rep.total_attempted} rule(s) (${rep.failed} failed).`);
      await refreshSusfs();
    } catch (err) {
      announce(`Apply failed: ${err.message}`);
    }
  });

  document.getElementById("susfs-btn-apply-log").addEventListener("click", () => {
    const content = latestInspect?.last_apply
      ? JSON.stringify(latestInspect.last_apply, null, 2)
      : "(No susfs-apply.log recorded yet)";
    openLogModal("susfs-apply.log", content);
  });

  // LKM Advanced add/reset buttons
  document.getElementById("susfs-adv-mnt-add").addEventListener("click", async () => {
    const inp = document.getElementById("susfs-adv-mnt-input");
    const val = inp.value.trim();
    if (!val) return;
    try {
      await runDroidfackerd(["susfs", "advanced", "--kind", "hide_mounts", "--op", "add", "--value", val]);
      inp.value = "";
      announce(`Added mount prefix '${val}'.`);
      await refreshSusfs();
    } catch (err) {
      announce(err.message);
    }
  });
  document.getElementById("susfs-adv-mnt-reset").addEventListener("click", async () => {
    try {
      await runDroidfackerd(["susfs", "advanced", "--kind", "hide_mounts", "--op", "reset"]);
      announce("Reset hide_mounts prefixes to default.");
      await refreshSusfs();
    } catch (err) {
      announce(err.message);
    }
  });
  document.getElementById("susfs-adv-mod-add").addEventListener("click", async () => {
    const inp = document.getElementById("susfs-adv-mod-input");
    const val = inp.value.trim();
    if (!val) return;
    try {
      await runDroidfackerd(["susfs", "advanced", "--kind", "hide_modules", "--op", "add", "--value", val]);
      inp.value = "";
      announce(`Added hidden module '${val}'.`);
      await refreshSusfs();
    } catch (err) {
      announce(err.message);
    }
  });

  return { refreshSusfs, rerenderForLang: renderAll };
}
