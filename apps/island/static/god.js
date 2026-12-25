// God's UI controller: operator command console, live targeting map,
// embodiment governance, quick spawn, and omniscient telemetry.
"use strict";

import {
  ageWords,
  clearOffline,
  count,
  el,
  emptyState,
  explain,
  fillChrome,
  getImage,
  getJson,
  isReadOnlyPublicViewer,
  message,
  mountServerChrome,
  postJson,
  readIfAvailable,
  rememberToken,
  reportOffline,
  storedToken,
} from "/static/app.js";
import { cellEnvironmentDetails, createCellSelectionGate } from "/static/cell-details.mjs";
import {
  buildAdmitEmbodimentPayload,
  buildFisheryPayload,
  buildAdminPayload,
  buildFundingPayload,
  buildInterventionPayload,
  buildModerationPayload,
  buildQuickSpawnPayload,
  formatCommandOutcome,
  getClimateParameter,
} from "/static/god-controls.mjs";
import {
  buildLineageTree,
  providerBadgeInfo,
} from "/static/lineage-tree.mjs";
import {
  buildSectorInspectorCards,
  buildSpectatorChronicle,
  createVisibilityAwarePoller,
  dayPhaseInfo,
  filterPublicPeople,
  shouldAcceptWorldSnapshot,
} from "/static/spectator-view.mjs";
import { createWorldMap } from "/static/world-map.mjs";

const offlineEl = document.getElementById("offline");
const viewerBannerEl = document.getElementById("viewer-mode-banner");
const noWorldEl = document.getElementById("no-world");
const authModePill = document.getElementById("auth-mode-pill");
const authSummaryText = document.getElementById("auth-summary-text");
const tokenForm = document.getElementById("token-form");
const tokenInput = document.getElementById("operator-token-input");
const tokenUnlockBtn = document.getElementById("token-unlock-btn");
const tokenLockBtn = document.getElementById("token-lock-btn");

const clockReadout = document.getElementById("clock-readout");
const simStatePill = document.getElementById("sim-state-pill");
const dayPhasePill = document.getElementById("day-phase-pill");
const auditsPill = document.getElementById("audits-pill");
const clockMeta = document.getElementById("clock-meta");
const pauseBtn = document.getElementById("ctrl-pause");
const snapshotBtn = document.getElementById("ctrl-snapshot");
const payrollBtn = document.getElementById("ctrl-payroll");
const godFeedback = document.getElementById("god-feedback");

const cellReadoutEl = document.getElementById("god-cell-readout");
const mapFollowBtn = document.getElementById("god-map-follow");
const mapTownBtn = document.getElementById("god-map-town");
const mapScaleEl = document.getElementById("god-map-scale");

const ivForm = document.getElementById("god-intervene-form");
const ivActionEl = document.getElementById("iv-action");
const ivClimateRow = document.getElementById("iv-climate-row");
const ivClimateParam = document.getElementById("iv-climate-param");
const ivWholeIsland = document.getElementById("iv-whole-island");
const ivAmountWrap = document.getElementById("iv-amount-wrap");
const ivAmountLabel = document.getElementById("iv-amount-label");
const ivAmountEl = document.getElementById("iv-amount");
const ivRadiusWrap = document.getElementById("iv-radius-wrap");
const ivRadiusEl = document.getElementById("iv-radius");
const ivStructureWrap = document.getElementById("iv-structure-wrap");
const ivStructureEl = document.getElementById("iv-structure");
const ivPersonWrap = document.getElementById("iv-person-wrap");
const ivPersonEl = document.getElementById("iv-person");
const ivRemoveWarn = document.getElementById("iv-remove-warn");
const ivRemoveConfirm = document.getElementById("iv-remove-confirm");
const ivWhereWrap = document.getElementById("iv-where-wrap");
const ivWhereEl = document.getElementById("iv-where");
const ivHintEl = document.getElementById("iv-hint");
const ivResultEl = document.getElementById("iv-result");

const fundForm = document.getElementById("fund-form");
const fundResultEl = document.getElementById("fund-result");
const adminForm = document.getElementById("admin-form");
const adminResultEl = document.getElementById("admin-result");
const fisheryForm = document.getElementById("fishery-form");
const fisheryResultEl = document.getElementById("fishery-result");
const embodimentsListEl = document.getElementById("embodiments-list");
const governanceResultEl = document.getElementById("governance-result");
const modOperatorIdEl = document.getElementById("mod-operator-id");
const modReasonEl = document.getElementById("mod-reason");
const admitForm = document.getElementById("admit-form");
const admitPlacementEl = document.getElementById("admit-placement");
const admitSpaceWrap = document.getElementById("admit-space-wrap");
const admitSpaceEl = document.getElementById("admit-space");
const admitCellChip = document.getElementById("admit-cell-chip");
const deceasedEstatesEl = document.getElementById("deceased-estates");

const spawnForm = document.getElementById("quick-spawn-form");
const spawnPlacementEl = document.getElementById("spawn-placement");
const spawnSpaceWrap = document.getElementById("spawn-space-wrap");
const spawnSpaceEl = document.getElementById("spawn-space");
const spawnCellChip = document.getElementById("spawn-cell-chip");
const spawnResultEl = document.getElementById("spawn-result");

const peopleSearchEl = document.getElementById("god-people-search");
const peopleListEl = document.getElementById("god-people-list");
const personDetailEl = document.getElementById("god-person-detail");
const sectorsGridEl = document.getElementById("god-sectors-grid");
const sectorsDetailsEl = document.getElementById("god-sectors-details");
const lineageStatsEl = document.getElementById("god-lineage-stats");
const lineageTreeEl = document.getElementById("god-lineage-tree");
const conversationsEl = document.getElementById("god-conversations");
const provenanceListEl = document.getElementById("god-provenance-list");

const confirmDialogEl = document.getElementById("god-confirm-dialog");
const confirmTitleEl = document.getElementById("god-confirm-title");
const confirmBodyEl = document.getElementById("god-confirm-body");
const confirmAcceptEl = document.getElementById("god-confirm-accept");

let currentWorld = null;
let currentOperator = null;
let currentStatus = null;
let paused = false;
let places = [];
let clickedCell = null;
let selectedAgentId = null;
let followSelected = false;
let peopleFilter = "all";
let lastAcceptedTick = null;
let personSelectSeq = 0;
let personSelectAbort = null;
const cellGate = createCellSelectionGate();
const detailedPeople = new Map();

function confirmDestructive({ title, detail, confirmLabel = "Confirm" }) {
  if (!confirmDialogEl || typeof confirmDialogEl.showModal !== "function") {
    return Promise.resolve(true);
  }
  confirmTitleEl.textContent = title;
  confirmBodyEl.textContent = detail;
  confirmAcceptEl.textContent = confirmLabel;
  confirmDialogEl.returnValue = "";
  return new Promise((resolve) => {
    confirmDialogEl.addEventListener(
      "close",
      () => {
        const result = confirmDialogEl.returnValue;
        confirmDialogEl.returnValue = "";
        resolve(result === "confirm");
      },
      { once: true },
    );
    confirmDialogEl.showModal();
  });
}

function showBanner(node, text, severity) {
  if (!node) return;
  node.hidden = false;
  node.className = `banner${severity ? " " + severity : ""}`;
  node.textContent = text;
}

function fillSelectPreserving(select, options) {
  if (!select) return;
  const key = (o) => `${o.value}\u0001${o.label}`;
  const wanted = options.map(key).join("\u0000");
  const have = [...select.options].map((o) => `${o.value}\u0001${o.text}`).join("\u0000");
  if (wanted === have) return;
  const chosen = select.value;
  select.replaceChildren(...options.map((o) => el("option", o.label, { value: o.value })));
  if (options.some((o) => o.value === chosen)) select.value = chosen;
}

function activateTab(buttons, targetBtn, attr, panelPrefix) {
  const target = targetBtn.getAttribute(attr);
  for (const other of buttons) {
    const active = other === targetBtn;
    other.setAttribute("aria-selected", String(active));
    other.setAttribute("tabindex", active ? "0" : "-1");
    const panel = document.getElementById(`${panelPrefix}${other.getAttribute(attr)}`);
    if (panel) {
      panel.hidden = active ? false : "until-found";
      if (active) panel.setAttribute("tabindex", "0");
      else panel.removeAttribute("tabindex");
    }
  }
  if (typeof targetBtn.scrollIntoView === "function") {
    targetBtn.scrollIntoView({ block: "nearest", inline: "nearest" });
  }
  if (target === "sectors" || target === "lineage" || target === "provenance") {
    void loadSecondary();
  }
}

function wireTabs(selector, attr, panelPrefix) {
  const buttons = [...document.querySelectorAll(selector)];
  for (const btn of buttons) {
    const panel = document.getElementById(`${panelPrefix}${btn.getAttribute(attr)}`);
    if (panel) {
      panel.addEventListener("beforematch", () => {
        activateTab(buttons, btn, attr, panelPrefix);
      });
    }
    btn.addEventListener("click", () => activateTab(buttons, btn, attr, panelPrefix));
    btn.addEventListener("keydown", (event) => {
      const index = buttons.indexOf(btn);
      if (index === -1) return;
      let nextIndex = null;
      if (event.key === "ArrowRight") nextIndex = (index + 1) % buttons.length;
      else if (event.key === "ArrowLeft") nextIndex = (index - 1 + buttons.length) % buttons.length;
      else if (event.key === "Home") nextIndex = 0;
      else if (event.key === "End") nextIndex = buttons.length - 1;
      if (nextIndex === null) return;
      event.preventDefault();
      const nextBtn = buttons[nextIndex];
      activateTab(buttons, nextBtn, attr, panelPrefix);
      nextBtn.focus();
    });
  }
}

wireTabs("[data-deck-tab]", "data-deck-tab", "deck-");
wireTabs("[data-tel-tab]", "data-tel-tab", "tel-");

const map = createWorldMap({
  canvas: document.getElementById("god-map"),
  getJson,
  getImage,
  onScaleChange(info) {
    if (mapScaleEl) mapScaleEl.textContent = info.acrossLabel;
  },
  onPersonClick(person) {
    const peopleTab = document.getElementById("tel-btn-people");
    if (peopleTab) {
      activateTab([...document.querySelectorAll("[data-tel-tab]")], peopleTab, "data-tel-tab", "tel-");
    }
    void selectPerson(person.agent_id);
  },
  async onCellClick({ row, col }) {
    const token = cellGate.begin();
    try {
      const data = await getJson(`/api/cell/${row}/${col}`);
      if (!cellGate.isCurrent(token)) return;
      const c = data.cell;
      clickedCell = {
        row: c.row,
        col: c.col,
        label: `Clicked — cell ${c.row}, ${c.col}${c.land ? "" : " (sea)"}`,
        latitude: c.latitude,
        longitude: c.longitude,
        land: c.land,
      };
      const notes = [
        el("p", `Cell ${c.row}, ${c.col} (${c.latitude.toFixed(4)}°, ${c.longitude.toFixed(4)}°)`),
        el(
          "p",
          c.land
            ? `Land, ${c.elevation_m.toFixed(0)} m elevation. ${c.buildable ? "Buildable." : "Too steep to build."}`
            : `Sea, ${(-c.elevation_m).toFixed(0)} m deep.`,
        ),
        ...cellEnvironmentDetails(c).map((line) => el("p", line)),
      ];
      if (Number.isSafeInteger(c.marine_aquatic_species) && c.marine_aquatic_species > 0) {
        notes.push(
          el(
            "p",
            `Marine biota: ${c.marine_aquatic_species} species, ${Number(c.marine_aquatic_biomass_t || 0).toFixed(1)} t biomass (uncalibrated estimate).`,
          ),
        );
      }
      cellReadoutEl.replaceChildren(...notes);
      syncTargetChips();
      refreshPlacesDropdown(true);
    } catch (error) {
      if (cellGate.isCurrent(token)) {
        cellReadoutEl.replaceChildren(el("p", explain(error)));
      }
    }
  },
  onLayerError(error) {
    reportOffline(error);
  },
});

function syncTargetChips() {
  const text = clickedCell
    ? `Target cell: row ${clickedCell.row}, col ${clickedCell.col}${clickedCell.land ? "" : " (sea — pick land to spawn)"}`
    : "Target cell: none clicked yet (click any land cell on the map)";
  if (admitCellChip) admitCellChip.textContent = text;
  if (spawnCellChip) spawnCellChip.textContent = text;
}

function refreshPlacesDropdown(selectClicked = false) {
  if (!currentWorld?.estate) return;
  places = [
    {
      label: `Estate — cell ${currentWorld.estate.cell[0]}, ${currentWorld.estate.cell[1]}`,
      latitude: currentWorld.estate.latitude,
      longitude: currentWorld.estate.longitude,
    },
  ];
  if (clickedCell) places.push(clickedCell);
  fillSelectPreserving(
    ivWhereEl,
    places.map((p, i) => ({ value: String(i), label: p.label })),
  );
  if (selectClicked && clickedCell) ivWhereEl.value = "1";
}

document.getElementById("god-map-in").addEventListener("click", () => map.zoomIn());
document.getElementById("god-map-out").addEventListener("click", () => map.zoomOut());
document.getElementById("god-map-whole").addEventListener("click", () => map.fitWhole());
document.getElementById("god-map-estate").addEventListener("click", () => map.focusEstate());
document.getElementById("god-map-town").addEventListener("click", () => map.focusTown());
document.getElementById("god-map-trees").addEventListener("click", () => map.focusTrees());
document.getElementById("god-map-layer").addEventListener("change", (e) => {
  map.setLayer(e.target.value);
});
mapFollowBtn.addEventListener("click", () => {
  followSelected = !followSelected;
  mapFollowBtn.setAttribute("aria-pressed", String(followSelected));
  map.setFollowPerson(followSelected ? selectedAgentId : null);
});

function updateAuthorityChrome(status, operatorError) {
  const hasToken = Boolean(storedToken());
  tokenLockBtn.hidden = !hasToken;
  const readOnly = isReadOnlyPublicViewer(status, location.search);
  if (viewerBannerEl) viewerBannerEl.hidden = !readOnly;

  const mode = status?.writes_mode || "unknown";
  if (mode === "loopback") {
    authModePill.textContent = "Loopback Authority";
    authModePill.className = "pill is-live";
    authSummaryText.textContent = "Writes open on loopback.";
  } else if (mode === "token") {
    authModePill.textContent = hasToken && !operatorError ? "Token Unlocked" : "Control Token Needed";
    authModePill.className = `pill ${hasToken && !operatorError ? "is-live" : "is-paused"}`;
    authSummaryText.textContent =
      hasToken && !operatorError
        ? "Control token active in this browser tab."
        : "Enter ISLAND_CONTROL_TOKEN to unlock operator endpoints and commands.";
  } else if (mode === "disabled") {
    authModePill.textContent = "Writes Disabled";
    authModePill.className = "pill is-danger";
    authSummaryText.textContent = status?.writes || "Server has writes disabled.";
  }
}

tokenForm.addEventListener("submit", (event) => {
  event.preventDefault();
  const value = tokenInput.value.trim();
  if (!value) return;
  rememberToken(value);
  tokenInput.value = "";
  void refreshAll();
});

tokenLockBtn.addEventListener("click", () => {
  rememberToken("");
  currentOperator = null;
  void refreshAll();
});

async function settleCommand(id) {
  const deadline = Date.now() + 60_000;
  for (;;) {
    const answer = await getJson(`/api/world/commands/${id}`);
    if (answer.state !== "queued") return answer;
    if (Date.now() > deadline) return { state: "unknown" };
    await new Promise((r) => setTimeout(r, 350));
  }
}

async function runQueuedPost(path, body, resultNode, pendingLabel = "Dispatching to island thread…") {
  showBanner(resultNode, pendingLabel, "");
  try {
    const { status, body: answer } = await postJson(path, body, storedToken());
    if (status === 401 || status === 403) {
      showBanner(
        resultNode,
        (answer.errors && answer.errors.join(" ")) ||
          "Control token required. Unlock at the top of God's UI.",
        "is-error",
      );
      return null;
    }
    if (status !== 202 && status !== 200) {
      showBanner(
        resultNode,
        (answer.errors && answer.errors.join(" ")) || `Server returned ${status}.`,
        "is-error",
      );
      return null;
    }
    if (answer.command !== undefined) {
      const outcome = await settleCommand(answer.command);
      const formatted = formatCommandOutcome(outcome);
      showBanner(resultNode, formatted.text, formatted.severity);
      await refreshAll();
      return outcome;
    }
    showBanner(resultNode, "Applied.", "is-ok");
    await refreshAll();
    return answer;
  } catch (error) {
    showBanner(resultNode, explain(error), "is-error");
    return null;
  }
}

async function sendControl(body, stepping) {
  showBanner(godFeedback, "Sending pacing command…", "");
  try {
    const { status, body: answer } = await postJson("/api/control", body, storedToken());
    if (status !== 200) {
      showBanner(
        godFeedback,
        (answer.errors && answer.errors.join(" ")) || `Control returned ${status}.`,
        "is-error",
      );
      return;
    }
    if (body.command === "snapshot" && answer.command !== undefined) {
      const outcome = await settleCommand(answer.command);
      const formatted = formatCommandOutcome(outcome);
      showBanner(godFeedback, formatted.text, formatted.severity);
    } else {
      paused = Boolean(answer.paused);
      pauseBtn.textContent = paused ? "Resume" : "Pause";
      showBanner(
        godFeedback,
        stepping
          ? `Stepping ${count(stepping, "minute", "minutes")}, then pausing.`
          : paused
            ? "Paused."
            : `Running at ${answer.speed}.`,
        "is-ok",
      );
    }
    await refreshWorldAndOperator();
  } catch (error) {
    showBanner(godFeedback, explain(error), "is-error");
  }
}

pauseBtn.addEventListener("click", () => void sendControl({ command: paused ? "resume" : "pause" }));
for (const btn of document.querySelectorAll("#time-controls [data-step]")) {
  const ticks = Number(btn.dataset.step);
  btn.addEventListener("click", () => void sendControl({ command: "step", ticks }, ticks));
}
for (const btn of document.querySelectorAll("#time-controls [data-speed]")) {
  btn.addEventListener("click", () =>
    void sendControl({ command: "set_speed", speed: btn.dataset.speed }),
  );
}
snapshotBtn.addEventListener("click", () => void sendControl({ command: "snapshot" }));
payrollBtn.addEventListener("click", () => void runQueuedPost("/api/world/payroll", {}, godFeedback, "Calling payday…"));

function shapeInterventionForm() {
  const action = ivActionEl.value;
  ivClimateRow.hidden = action !== "ModifyClimate";
  ivStructureWrap.hidden = action !== "ConstructStructure";
  ivPersonWrap.hidden = action !== "RemoveHuman";
  ivRemoveWarn.hidden = action !== "RemoveHuman";
  ivAmountWrap.hidden = action === "ConstructStructure" || action === "RemoveHuman";
  ivRadiusWrap.hidden =
    action === "InjectResource" ||
    action === "ConstructStructure" ||
    action === "RemoveHuman" ||
    (action === "ModifyClimate" && ivWholeIsland.checked);
  ivWhereWrap.hidden =
    action === "RemoveHuman" || (action === "ModifyClimate" && ivWholeIsland.checked);

  if (action === "InjectResource") {
    ivAmountLabel.textContent = "Water mass (kg)";
    ivHintEl.textContent = "Books water from OperatorIntervention into the island's material ledger.";
  } else if (action === "InjectBiomass") {
    ivAmountLabel.textContent = "Producer carbon (kgC)";
    ivHintEl.textContent = "Distributed evenly across land cells within the target radius.";
  } else if (action === "ModifyClimate") {
    const param = getClimateParameter(ivClimateParam.value);
    ivAmountLabel.textContent = param.label;
    ivHintEl.textContent = param.unitHint;
  } else if (action === "SculptTerrain") {
    ivAmountLabel.textContent = "Elevation delta (m)";
    ivHintEl.textContent = "Expected refusal: island terrain is canon-locked and hashed into state digests.";
  } else if (action === "RemoveHuman") {
    ivHintEl.textContent = "Irreversible removal from registry, estate, and material ledger.";
  } else {
    ivHintEl.textContent = "Places the selected structure on a buildable land cell.";
  }
}

ivActionEl.addEventListener("change", shapeInterventionForm);
ivClimateParam.addEventListener("change", () => {
  const param = getClimateParameter(ivClimateParam.value);
  ivAmountEl.value = String(param.defaultValue);
  shapeInterventionForm();
});
ivWholeIsland.addEventListener("change", shapeInterventionForm);
shapeInterventionForm();

ivForm.addEventListener("submit", async (event) => {
  event.preventDefault();
  if (ivActionEl.value === "RemoveHuman" && !ivRemoveConfirm.checked) {
    showBanner(ivResultEl, "Tick the confirmation checkbox before removing an inhabitant.", "is-warn");
    return;
  }
  const place = places[Number(ivWhereEl.value) || 0];
  const built = buildInterventionPayload({
    action: ivActionEl.value,
    place,
    climateParameter: ivClimateParam.value,
    wholeIsland: ivWholeIsland.checked,
    amount: ivAmountEl.value,
    radiusKm: ivRadiusEl.value,
    structure: ivStructureEl.value,
    humanId: ivPersonEl.value,
  });
  if (!built.ok) {
    showBanner(ivResultEl, built.error, "is-warn");
    return;
  }
  if (ivActionEl.value === "RemoveHuman") {
    const confirmed = await confirmDestructive({
      title: `Remove ${ivPersonEl.value}?`,
      detail: "Removing an inhabitant erases them from the living registry, estate, and material ledger. This cannot be undone.",
      confirmLabel: "Remove inhabitant",
    });
    if (!confirmed) return;
  }
  await runQueuedPost("/api/world/interventions", built.body, ivResultEl);
});

fundForm.addEventListener("submit", async (event) => {
  event.preventDefault();
  const built = buildFundingPayload({
    enterprise: document.getElementById("fund-enterprise").value,
    dollars: document.getElementById("fund-dollars").value,
  });
  if (!built.ok) {
    showBanner(fundResultEl, built.error, "is-warn");
    return;
  }
  await runQueuedPost("/api/world/enterprises/fund", built.body, fundResultEl, "Moving the founders' money…");
});

adminForm.addEventListener("submit", async (event) => {
  event.preventDefault();
  const built = buildAdminPayload({ enterprise: document.getElementById("admin-enterprise").value });
  if (!built.ok) {
    showBanner(adminResultEl, built.error, "is-warn");
    return;
  }
  await runQueuedPost("/api/world/enterprises/admin", built.body, adminResultEl, "Offering the job…");
});

fisheryForm.addEventListener("submit", async (event) => {
  event.preventDefault();
  const built = buildFisheryPayload({
    resilience: document.getElementById("fishery-resilience").value,
    carryingCapacityT: document.getElementById("fishery-capacity").value,
  });
  if (!built.ok) {
    showBanner(fisheryResultEl, built.error, "is-warn");
    return;
  }
  await runQueuedPost("/api/world/fishery", built.body, fisheryResultEl, "Enabling coastal fishery…");
});

admitPlacementEl.addEventListener("change", () => {
  admitSpaceWrap.hidden = admitPlacementEl.value !== "estate";
});

admitForm.addEventListener("submit", async (event) => {
  event.preventDefault();
  const placementMode = admitPlacementEl.value;
  const built = buildAdmitEmbodimentPayload({
    accountId: document.getElementById("admit-account-id").value,
    providerKind: document.getElementById("admit-provider-kind").value,
    name: document.getElementById("admit-name").value,
    biologicalSex: document.getElementById("admit-sex").value,
    ageYears: document.getElementById("admit-age").value,
    latitude: clickedCell?.latitude ?? currentWorld?.estate?.latitude ?? -41.3,
    longitude: clickedCell?.longitude ?? currentWorld?.estate?.longitude ?? 174.8,
    placementMode,
    spaceId: admitSpaceEl.value,
    row: clickedCell?.row,
    col: clickedCell?.col,
  });
  if (!built.ok) {
    showBanner(governanceResultEl, built.error, "is-warn");
    return;
  }
  await runQueuedPost("/api/world/embodiments/admit", built.body, governanceResultEl, "Admitting external embodiment…");
});

spawnPlacementEl.addEventListener("change", () => {
  spawnSpaceWrap.hidden = spawnPlacementEl.value !== "estate";
});

spawnForm.addEventListener("submit", async (event) => {
  event.preventDefault();
  const placementMode = spawnPlacementEl.value;
  const built = buildQuickSpawnPayload({
    name: document.getElementById("spawn-name").value,
    biologicalSex: document.getElementById("spawn-sex").value,
    ageYears: document.getElementById("spawn-age").value,
    heightCm: document.getElementById("spawn-height").value,
    latitude: clickedCell?.latitude ?? currentWorld?.estate?.latitude ?? -41.3,
    longitude: clickedCell?.longitude ?? currentWorld?.estate?.longitude ?? 174.8,
    placementMode,
    spaceId: spawnSpaceEl.value,
    row: clickedCell?.row,
    col: clickedCell?.col,
  });
  if (!built.ok) {
    showBanner(spawnResultEl, built.error, "is-warn");
    return;
  }
  await runQueuedPost("/api/world/humans", built.body, spawnResultEl, "Spawning native inhabitant…");
});

function renderEmbodiments(op) {
  if (!op) {
    embodimentsListEl.replaceChildren(
      emptyState("Operator data locked", "Unlock with the control token to view external account bindings."),
    );
    deceasedEstatesEl.replaceChildren();
    return;
  }
  const rows = op.embodiments || [];
  if (!rows.length) {
    embodimentsListEl.replaceChildren(
      emptyState("No external embodiments", "Admit an external AI account below to bind one to an adult body."),
    );
  } else {
    const tbl = el("table", null, { class: "data-table" });
    const thead = el("thead");
    const hr = el("tr");
    for (const h of ["Account", "Inhabitant", "Provider", "State", "Actions"]) {
      hr.append(el("th", h, { scope: "col" }));
    }
    thead.append(hr);
    const tbody = el("tbody");
    for (const row of rows) {
      const tr = el("tr");
      tr.append(
        el("td", row.account_id),
        el("td", row.inhabitant_id),
        el("td", row.provider_kind),
        el("td", row.state_tick !== null ? `${row.state} @ ${row.state_tick}` : row.state),
      );
      const actionTd = el("td");
      const wrap = el("div", null, { class: "reality-actions" });
      if (row.state === "ActiveConnected") {
        const disc = el("button", "Disconnect", { type: "button", class: "secondary" });
        disc.addEventListener("click", async () => {
          const built = buildModerationPayload({
            accountId: row.account_id,
            operatorId: modOperatorIdEl.value,
            reason: modReasonEl.value,
            revoke: false,
          });
          if (!built.ok) return showBanner(governanceResultEl, built.error, "is-warn");
          const confirmed = await confirmDestructive({
            title: `Disconnect ${row.account_id}?`,
            detail: `The external AI account will be detached while ${row.inhabitant_id} continues living under SafeSurvival.`,
            confirmLabel: "Disconnect",
          });
          if (!confirmed) return;
          void runQueuedPost("/api/world/moderation/suspend", built.body, governanceResultEl);
        });
        wrap.append(disc);
      } else if (row.state === "ActiveDisconnected") {
        const rec = el("button", "Reconnect", { type: "button", class: "secondary" });
        rec.addEventListener("click", () => {
          void runQueuedPost(
            "/api/world/embodiments/lifecycle",
            { Reconnect: { account_id: row.account_id } },
            governanceResultEl,
          );
        });
        wrap.append(rec);
      }
      if (row.state === "ActiveConnected" || row.state === "ActiveDisconnected") {
        const rev = el("button", "Revoke", { type: "button", class: "secondary" });
        rev.addEventListener("click", async () => {
          const built = buildModerationPayload({
            accountId: row.account_id,
            operatorId: modOperatorIdEl.value,
            reason: modReasonEl.value,
            revoke: true,
          });
          if (!built.ok) return showBanner(governanceResultEl, built.error, "is-warn");
          const confirmed = await confirmDestructive({
            title: `Revoke ${row.account_id}?`,
            detail: `Permanent revocation of ${row.account_id}. ${row.inhabitant_id} stays alive under SafeSurvival.`,
            confirmLabel: "Revoke account",
          });
          if (!confirmed) return;
          void runQueuedPost("/api/world/moderation/suspend", built.body, governanceResultEl);
        });
        wrap.append(rev);
      }
      actionTd.append(wrap);
      tr.append(actionTd);
      tbody.append(tr);
    }
    tbl.append(thead, tbody);
    embodimentsListEl.replaceChildren(tbl);
  }

  const deceased = op.deceased_ids || [];
  if (!deceased.length) {
    deceasedEstatesEl.replaceChildren(el("p", "No deceased inhabitants requiring settlement.", { class: "hint" }));
  } else {
    const list = el("div", null, { class: "reality-actions" });
    for (const id of deceased) {
      const btn = el("button", `Settle ${id}`, { type: "button", class: "secondary" });
      btn.addEventListener("click", () => {
        void runQueuedPost("/api/world/estates/settle", { deceased_id: id }, governanceResultEl);
      });
      list.append(btn);
    }
    deceasedEstatesEl.replaceChildren(list);
  }
}

function renderPeopleList() {
  if (!currentWorld?.people) return;
  const filtered = filterPublicPeople(currentWorld.people, {
    query: peopleSearchEl.value,
    provider: peopleFilter,
    onlyAlive: false,
  });
  if (!filtered.length) {
    peopleListEl.replaceChildren(el("li", "No matching inhabitants.", { class: "hint" }));
    return;
  }
  const nodes = filtered.map((person) => {
    const badge = providerBadgeInfo(person);
    const btn = el("button", null, {
      type: "button",
      role: "option",
      "aria-selected": String(person.agent_id === selectedAgentId),
    });
    const top = el("span", null, { class: "watchlist-top" });
    top.append(
      el("span", person.agent_id),
      el("span", badge.label, { class: `badge-inline ${badge.label === "External" ? "is-external" : "is-native"}` }),
    );
    const statusWord = !person.alive ? "deceased" : person.asleep ? "asleep" : "awake";
    const meta = el(
      "span",
      `${statusWord} · ${person.space || "island"} · ${ageWords(person.age_years)}`,
      { class: "watchlist-meta" },
    );
    btn.append(top, meta);
    btn.addEventListener("click", () => void selectPerson(person.agent_id));
    return el("li", null).appendChild(btn).parentNode;
  });
  peopleListEl.replaceChildren(...nodes);
}

async function selectPerson(agentId) {
  selectedAgentId = agentId;
  personSelectSeq += 1;
  const seq = personSelectSeq;
  if (personSelectAbort) personSelectAbort.abort();
  personSelectAbort = new AbortController();
  const signal = personSelectAbort.signal;

  map.setSelectedPerson(agentId);
  if (followSelected) map.setFollowPerson(agentId);
  renderPeopleList();
  try {
    const detail = await getJson(`/api/world/humans/${encodeURIComponent(agentId)}`, { signal });
    if (seq !== personSelectSeq) return;
    detailedPeople.set(agentId, detail);
    renderPersonDetail(detail);
  } catch (error) {
    if (error?.name === "AbortError" || seq !== personSelectSeq) return;
    message(personDetailEl, explain(error), "errors");
  }
}

function renderPersonDetail(detail) {
  const summary = detail.summary || {};
  const badge = providerBadgeInfo(detail);
  const head = el("div", null, { class: "profile-actions" });
  const focusBtn = el("button", "Focus on map", { type: "button", class: "secondary" });
  focusBtn.addEventListener("click", () => map.focusPerson(summary.agent_id));
  const followBtn = el("button", followSelected ? "Following" : "Follow", { type: "button", class: "secondary" });
  followBtn.addEventListener("click", () => {
    followSelected = !followSelected;
    mapFollowBtn.setAttribute("aria-pressed", String(followSelected));
    map.setFollowPerson(followSelected ? summary.agent_id : null);
    followBtn.textContent = followSelected ? "Following" : "Follow";
  });
  head.append(
    el("h3", summary.agent_id || "Inhabitant"),
    el("span", badge.label, { class: badge.cssClass }),
    focusBtn,
    followBtn,
  );

  const sectionsWrap = el("div", null, { class: "detail-sections" });
  for (const section of detail.sections || []) {
    const det = el("details");
    det.append(el("summary", section.title));
    const dl = el("dl", null, { class: "facts" });
    for (const f of section.fields || []) {
      dl.append(el("dt", f.label), el("dd", f.value));
    }
    det.append(dl);
    sectionsWrap.append(det);
  }
  personDetailEl.replaceChildren(head, sectionsWrap);
}

peopleSearchEl.addEventListener("input", renderPeopleList);
for (const btn of document.querySelectorAll("[data-god-filter]")) {
  btn.addEventListener("click", () => {
    peopleFilter = btn.dataset.godFilter;
    for (const other of document.querySelectorAll("[data-god-filter]")) {
      other.setAttribute("aria-pressed", String(other === btn));
    }
    renderPeopleList();
  });
}

function renderWorld(world) {
  if (!shouldAcceptWorldSnapshot(lastAcceptedTick, world)) return;
  currentWorld = world;
  if (!world || world.running !== true) {
    lastAcceptedTick = null;
    noWorldEl.hidden = false;
    return;
  }
  lastAcceptedTick = Number(world.clock?.tick ?? 0);
  noWorldEl.hidden = true;
  map.updateWorld(world);
  refreshPlacesDropdown();

  const phase = dayPhaseInfo(world.clock);
  clockReadout.textContent = `Year ${phase.yearNumber}, Day ${phase.dayOfYear} · ${phase.timeText} / ${phase.dayLengthHours.toFixed(0)}h`;
  dayPhasePill.textContent = phase.phase;
  dayPhasePill.className = `pill ${phase.cssClass}`;
  auditsPill.textContent = `Audits: ${Number(world.stocks?.audits_closed || 0).toLocaleString()}`;
  const digestShort = world.digest?.value ? `${world.digest.value.slice(0, 12)}…` : "—";
  clockMeta.textContent = `Tick ${Number(world.clock?.tick || 0).toLocaleString()} · Speed ${world.clock?.requested_speed || "—"} · Digest ${digestShort}`;

  const spaceOpts = (world.estate?.spaces || []).map((s) => ({
    value: String(s.id),
    label: `${s.label} (${s.kind.toLowerCase()})`,
  }));
  fillSelectPreserving(admitSpaceEl, spaceOpts);
  fillSelectPreserving(spawnSpaceEl, spaceOpts);
  fillSelectPreserving(
    ivPersonEl,
    (world.people || []).map((p) => ({ value: p.agent_id, label: p.agent_id })),
  );

  renderPeopleList();
}

async function loadSecondary() {
  if (!currentWorld?.running) return;
  try {
    const [industry, town, power, timber, food, economy, properties, conversations, provenance, timeline] =
      await Promise.all([
        readIfAvailable(getJson, "/api/industry"),
        readIfAvailable(getJson, "/api/town"),
        readIfAvailable(getJson, "/api/power"),
        readIfAvailable(getJson, "/api/timber"),
        readIfAvailable(getJson, "/api/food"),
        readIfAvailable(getJson, "/api/economy"),
        readIfAvailable(getJson, "/api/properties"),
        readIfAvailable(getJson, "/api/conversations"),
        readIfAvailable(getJson, "/api/world/provenance"),
        readIfAvailable(getJson, "/api/timeline"),
      ]);

    if (town?.town?.cell) {
      map.setTownCell(town.town.cell);
      if (mapTownBtn) mapTownBtn.disabled = false;
    }
    if (economy?.structures) {
      map.setStructures(economy.structures);
    }

    const cards = buildSectorInspectorCards({ world: currentWorld, industry, town, power, timber, food });
    sectorsGridEl.replaceChildren(
      ...cards.map((card) => {
        const art = el("article", null, { class: "card inspector-card" });
        const head = el("div", null, { class: "inspector-head" });
        head.append(
          el("h3", card.title),
          el("span", card.status, { class: `inspector-status ${card.statusClass}`.trim() }),
        );
        const dl = el("dl", null, { class: "inspector-metrics" });
        for (const m of card.metrics) {
          dl.append(el("dt", m.label), el("dd", m.value));
        }
        art.append(head, el("p", card.summary, { class: "inspector-summary" }), dl);
        return art;
      }),
    );

    const sectorDetails = [];
    const props = properties?.properties || [];
    if (props.length) {
      const propWrap = el("div", null, { class: "card-grid" });
      for (const prop of props) {
        const art = el("article", null, { class: "card" });
        art.append(
          el("h4", prop.name),
          el("p", `${count(prop.buildings.length, "building", "buildings")} · ${count(prop.items.length, "item", "items")}`, { class: "panel-note" }),
        );
        propWrap.append(art);
      }
      sectorDetails.push(el("h3", "Properties"), propWrap);
    }
    const structures = economy?.structures || [];
    if (structures.length) {
      const list = el("ul", null, { class: "chronicle-list" });
      for (const s of structures) {
        const li = el("li", null, { class: "chronicle-item" });
        li.append(
          el("span", `${s.recipe} (#${s.id})`),
          el("span", `Cell ${s.cell[0]}, ${s.cell[1]} · Cost ${s.material_cost}`, { class: "chronicle-tick" }),
        );
        list.append(li);
      }
      sectorDetails.push(el("h3", "Built Structures"), list);
    }
    if (sectorsDetailsEl) {
      sectorsDetailsEl.replaceChildren(...sectorDetails);
    }

    const lineagePeople = (currentWorld.people || []).map((p) => {
      const det = detailedPeople.get(p.agent_id);
      return det ? { ...p, ...det } : p;
    });
    const tree = buildLineageTree(lineagePeople);
    lineageStatsEl.replaceChildren(
      el("span", `Total: ${tree.stats.total}`, { class: "lineage-stat" }),
      el("span", `Native: ${tree.stats.native}`, { class: "lineage-stat" }),
      el("span", `External: ${tree.stats.external}`, { class: "lineage-stat" }),
      el("span", `Founders: ${tree.stats.founders}`, { class: "lineage-stat" }),
      el("span", `Generations: ${tree.generations.length}`, { class: "lineage-stat" }),
    );
    const genList = el("ul", null, { class: "lineage-generations" });
    for (const gen of tree.generations) {
      const genLi = el("li", null, { class: "lineage-gen" });
      genLi.append(el("h4", gen.label, { class: "lineage-gen-title" }));
      const nodes = el("ul", null, { class: "lineage-nodes" });
      for (const node of gen.nodes) {
        const card = el("li", null, { class: "lineage-node" });
        const btn = el("button", null, { type: "button", class: "lineage-node-select" });
        const head = el("div", null, { class: "lineage-node-head" });
        head.append(
          el("span", node.name, { class: "lineage-node-name" }),
          el("span", node.provider.label, { class: node.provider.cssClass }),
        );
        btn.append(head, el("span", `${node.status} · ${ageWords(node.ageYears)}`, { class: "lineage-node-meta" }));
        btn.addEventListener("click", () => void selectPerson(node.id));
        card.append(btn);
        nodes.append(card);
      }
      genLi.append(nodes);
      genList.append(genLi);
    }
    lineageTreeEl.replaceChildren(genList);

    const convs = conversations?.conversations || [];
    if (!convs.length) {
      conversationsEl.replaceChildren(el("p", "No recent conversations recorded yet.", { class: "hint" }));
    } else {
      const ul = el("ul", null, { class: "chronicle-list" });
      for (const conv of convs.slice(0, 12)) {
        const li = el("li", null, { class: "chronicle-item" });
        const latest = conv.lines?.[conv.lines.length - 1];
        li.append(
          el("span", `${conv.speakers.join(" ↔ ")} (${conv.relationship}): ${latest ? `${latest.speaker}: "${latest.text}"` : "active exchange"}`),
          el("span", `Tick ${conv.last_tick}`, { class: "chronicle-tick" }),
        );
        ul.append(li);
      }
      conversationsEl.replaceChildren(ul);
    }

    const chronicle = buildSpectatorChronicle(provenance, timeline);
    if (!chronicle.length) {
      provenanceListEl.replaceChildren(el("p", "No causal provenance entries yet.", { class: "hint" }));
    } else {
      const ul = el("ul", null, { class: "chronicle-list" });
      for (const entry of chronicle.slice(0, 80)) {
        const li = el("li", null, { class: "chronicle-item" });
        li.append(
          el("span", entry.what),
          el("span", `Tick ${entry.tick} #${entry.sequence}`, { class: "chronicle-tick" }),
        );
        ul.append(li);
      }
      provenanceListEl.replaceChildren(ul);
    }
  } catch (error) {
    if (error?.name === "AbortError") return;
    if (error?.status === 401 || error?.status === 403 || !error?.status) {
      reportOffline(error);
    }
  }
}

async function refreshWorldAndOperator() {
  let operatorError = null;
  const [status, world] = await Promise.all([getJson("/api/status"), getJson("/api/world")]);
  currentStatus = status;
  fillChrome(status);

  try {
    currentOperator = await getJson("/api/world/operator");
    paused = Boolean(currentOperator.paused);
    pauseBtn.textContent = paused ? "Resume" : "Pause";
    const stepsOwed = Number(currentOperator.steps_owed || 0);
    simStatePill.textContent =
      stepsOwed > 0
        ? `Stepping (${stepsOwed})`
        : paused
          ? "Paused"
          : currentOperator.running
            ? "Running"
            : "Idle";
    simStatePill.className = `pill ${paused && stepsOwed === 0 ? "is-paused" : currentOperator.running ? "is-live" : ""}`;
    snapshotBtn.disabled = !currentOperator.can_snapshot;
    snapshotBtn.title = currentOperator.can_snapshot
      ? "Write an .mks snapshot to --snapshot-dir"
      : "Start island serve with --snapshot-dir to enable snapshots";
  } catch (error) {
    operatorError = error;
    currentOperator = null;
    simStatePill.textContent = world?.running ? "Live" : "Idle";
    simStatePill.className = `pill ${world?.running ? "is-live" : ""}`;
  }

  updateAuthorityChrome(status, operatorError);
  renderEmbodiments(currentOperator);
  renderWorld(world);
}

async function refreshAll() {
  try {
    await refreshWorldAndOperator();
    clearOffline();
    await loadSecondary();
  } catch (error) {
    reportOffline(error);
  }
}

mountServerChrome();
syncTargetChips();
void refreshAll();
createVisibilityAwarePoller(() => refreshWorldAndOperator().catch(() => {}), 2500);
createVisibilityAwarePoller(() => loadSecondary(), 10_000);
