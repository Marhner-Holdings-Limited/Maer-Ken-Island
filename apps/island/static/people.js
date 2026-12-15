// The People page: the roster on the left, one person's record on the right.
"use strict";

import {
  explain,
  mountServerChrome,
  ageWords,
  clearOffline,
  count,
  el,
  emptyState,
  fillChrome,
  getJson,
  isReadOnlyPublicViewer,
  message,
  reportOffline,
  syncViewerNavigation,
} from "/static/app.js";
import { createLivePersonInspector, createLatestRequest, createLiveRosterPoller, reconcileLiveRoster, loadPeopleRoster, preparePeopleRoster, personRecordPath, personRecordExport, validateConversationFeed, createConversationClockGuard } from "/static/people-selection.mjs";
import { providerBadgeInfo, extractPersonLineage, buildLineageTree } from "/static/lineage-tree.mjs";

const rosterEl = document.getElementById("roster");
const rosterCountEl = document.getElementById("roster-count");
const detailEl = document.getElementById("detail");
const statusEl = document.getElementById("status");
const searchEl = document.getElementById("search");
const sortEl = document.getElementById("sort");
const providerFilterEl = document.getElementById("provider-filter");
const lineagePanelEl = document.getElementById("lineage-panel");
const lineageNoteEl = document.getElementById("lineage-note");
const lineageStatsEl = document.getElementById("lineage-stats");
const lineageTreeEl = document.getElementById("lineage-tree");
const lineageLoadAllEl = document.getElementById("lineage-load-all");
const lineageFilterButtons = [...document.querySelectorAll(".lineage-filter-btn")];
const viewerModeBannerEl = document.getElementById("viewer-mode-banner");

async function syncPublicViewerBanner() {
  let serverStatus = null;
  try {
    serverStatus = await getJson("/api/status");
  } catch (error) {
    console.warn("Could not read /api/status for viewer banner:", error);
  }
  const readOnlyPublic = isReadOnlyPublicViewer(serverStatus, location.search);
  syncViewerNavigation(readOnlyPublic);
  if (viewerModeBannerEl) viewerModeBannerEl.hidden = !readOnlyPublic;
}
void syncPublicViewerBanner();

/// Whose roster this is. When an island is running the page shows *its*
/// people: a dashboard with a world should not have two different lists of
/// humans, one stored and one alive. Without a world it shows the stored
/// population exactly as before.
let onTheIsland = false;

const leadEl = document.getElementById("people-lead");

let everyone = [];
let selected = null;
let lineageProviderFilter = "all";
const inspectedLineage = new Map();

function mergedPerson(human) {
  const cached = inspectedLineage.get(human.agent_id);
  if (!cached) return human;
  return {
    ...human,
    cognition_provider: cached.provider.label,
    parent_ids: cached.parentIds.length ? cached.parentIds : human.parent_ids,
    guardian_parent_ids: cached.guardianParentIds.length
      ? cached.guardianParentIds
      : human.guardian_parent_ids,
    children_ids: cached.explicitChildrenIds.length
      ? cached.explicitChildrenIds
      : human.children_ids,
    pair_bond: cached.pairBond ?? human.pair_bond,
    is_founder: cached.isFounder || human.is_founder,
  };
}

function resolvedProviderBadge(human) {
  return providerBadgeInfo(mergedPerson(human));
}

function displayName(human) {
  return human.name || human.agent_id;
}

function matches(human, needle) {
  const providerWanted = providerFilterEl ? providerFilterEl.value : "all";
  if (providerWanted !== "all" && resolvedProviderBadge(human).label !== providerWanted) {
    return false;
  }
  if (!needle) return true;
  const hay = `${human.name || ""} ${human.agent_id} ${human.human_id}`.toLowerCase();
  return hay.includes(needle);
}

function sorted(people, order) {
  const list = [...people];
  switch (order) {
    case "age-desc":
      return list.sort((a, b) => b.age_years - a.age_years);
    case "age-asc":
      return list.sort((a, b) => a.age_years - b.age_years);
    case "id":
      return list.sort((a, b) => a.human_id.localeCompare(b.human_id));
    default:
      return list.sort((a, b) => displayName(a).localeCompare(displayName(b)));
  }
}

function inlineProviderBadge(badge) {
  return el("span", badge.label, {
    class: `badge-inline ${badge.label === "External" ? "is-external" : "is-native"}`,
    "aria-label": badge.ariaLabel,
  });
}

function rosterButton(human) {
  const badge = resolvedProviderBadge(human);
  const button = el("button", null, {
    type: "button",
    role: "option",
    "aria-selected": String(human.agent_id === selected),
    "data-agent": human.agent_id,
  });
  const top = el("span", null, { class: "roster-row-top" });
  top.append(el("span", displayName(human), { class: "roster-name" }), inlineProviderBadge(badge));
  const metaParts = [human.biological_sex, ageWords(human.age_years), human.status].filter(Boolean);
  button.append(
    top,
    el("span", metaParts.join(" · "), {
      class: "meta",
    }),
  );
  button.addEventListener("click", () => select(human.agent_id));
  return button;
}

function updateRosterBadge(agentId, badge) {
  for (const button of rosterEl.querySelectorAll("button")) {
    if (button.dataset.agent !== agentId) continue;
    const existing = button.querySelector(".badge-inline");
    if (existing) {
      existing.textContent = badge.label;
      existing.className = `badge-inline ${badge.label === "External" ? "is-external" : "is-native"}`;
      existing.setAttribute("aria-label", badge.ariaLabel);
    }
  }
}

/** Arrow keys walk the roster the way a listbox should. */
function onRosterKey(event) {
  if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
  const buttons = [...rosterEl.querySelectorAll("button")];
  const here = buttons.indexOf(document.activeElement);
  if (here === -1) return;
  const next = buttons[here + (event.key === "ArrowDown" ? 1 : -1)];
  if (!next) return;
  event.preventDefault();
  next.focus();
}

function drawRoster() {
  const needle = (searchEl.value || "").trim().toLowerCase();
  const shown = sorted(everyone.filter((human) => matches(human, needle)), sortEl.value);
  if (shown.length === 0) {
    rosterEl.replaceChildren();
    rosterCountEl.textContent = `Nobody matches “${searchEl.value.trim()}”.`;
    return;
  }
  rosterEl.replaceChildren(
    ...shown.map((human) => {
      const item = el("li", null, { role: "presentation" });
      item.append(rosterButton(human));
      return item;
    }),
  );
  rosterCountEl.textContent =
    shown.length === everyone.length
      ? `${count(everyone.length, "person", "people")} on the island.`
      : `Showing ${shown.length} of ${count(everyone.length, "person", "people")}.`;
}

function markSelected(agentId) {
  for (const button of rosterEl.querySelectorAll("button")) {
    button.setAttribute("aria-selected", String(button.dataset.agent === agentId));
  }
}

function chip(text, kind) {
  return el("li", text, { class: kind ? `chip ${kind}` : "chip" });
}

const LONG_VALUE = 26;

function reading(field) {
  const value = String(field.value);
  // A long value reads better under its label than squeezed beside it, and
  // one with no spaces in it — a path, an id, a timestamp — reads better
  // still in a monospaced face. A long sentence does not.
  const classes = ["reading"];
  if (value.length > LONG_VALUE) classes.push("is-long");
  if (value.length > LONG_VALUE && !/\s/.test(value)) classes.push("is-code");
  const wrap = el("div", null, { class: classes.join(" ") });
  const line = el("div", null, { class: "line" });
  line.append(el("span", field.label, { class: "name" }), el("span", field.value, { class: "amount" }));
  wrap.append(line);
  if (typeof field.meter === "number") {
    const track = el("span", null, { class: "meter" });
    const fill = el("span");
    fill.style.width = `${Math.round(field.meter * 100)}%`;
    track.append(fill);
    wrap.append(track);
  }
  if (field.detail) wrap.append(el("p", field.detail, { class: "detail" }));
  return wrap;
}

function readingGroup(section) {
  const group = el("section", null, { class: "reading-group", id: `section-${section.id}` });
  group.append(el("h3", section.title), el("p", section.blurb, { class: "blurb" }));
  for (const field of section.fields) group.append(reading(field));
  return group;
}

function recordDetails(person) {
  const { filename, json: text } = personRecordExport(person);
  const details = el("details", null, { class: "record" });
  details.append(
    el("summary", `Everything stored about ${displayName(person.summary)}`),
    el(
      "p",
      "The inspected record at the time it was loaded. Live records may change as the island runs.",
      { class: "hint" },
    ),
  );

  const tools = el("div", null, { class: "record-tools" });
  const copy = el("button", "Copy as JSON", { type: "button", class: "secondary" });
  copy.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(text);
      copy.textContent = "Copied";
    } catch (error) {
      copy.textContent = "Could not copy — select the text instead";
    }
    setTimeout(() => {
      copy.textContent = "Copy as JSON";
    }, 2500);
  });
  const download = el("button", "Download", { type: "button", class: "button secondary" });
  download.addEventListener("click", () => {
    // A normal anchor GET omits our bearer token, and a second fetch may read
    // a different simulation tick. Download the inspected snapshot instead.
    const objectUrl = URL.createObjectURL(new Blob([text], { type: "application/json;charset=utf-8" }));
    const link = document.createElement("a");
    link.href = objectUrl;
    link.download = filename;
    link.click();
    setTimeout(() => URL.revokeObjectURL(objectUrl), 1000);
  });
  tools.append(copy, download);
  details.append(tools, el("pre", text));
  return details;
}

function absorbLineageRecords(records) {
  if (!Array.isArray(records)) return;
  for (const item of records) {
    const info = extractPersonLineage(item);
    if (!info) continue;
    const prev = inspectedLineage.get(info.id);
    if (!prev) {
      inspectedLineage.set(info.id, info);
      continue;
    }
    const parentSet = new Set(prev.parentIds);
    const parentIds = [...prev.parentIds];
    for (const pid of info.parentIds) {
      if (!parentSet.has(pid)) {
        parentSet.add(pid);
        parentIds.push(pid);
      }
    }
    const guardianSet = new Set(prev.guardianParentIds);
    const guardianParentIds = [...prev.guardianParentIds];
    for (const gid of info.guardianParentIds) {
      if (!guardianSet.has(gid)) {
        guardianSet.add(gid);
        guardianParentIds.push(gid);
      }
    }
    const childSet = new Set(prev.explicitChildrenIds);
    const explicitChildrenIds = [...prev.explicitChildrenIds];
    for (const cid of info.explicitChildrenIds) {
      if (!childSet.has(cid)) {
        childSet.add(cid);
        explicitChildrenIds.push(cid);
      }
    }
    const provider =
      info.provider.label === "External" ? info.provider : prev.provider;
    inspectedLineage.set(info.id, {
      ...info,
      provider,
      parentIds,
      guardianParentIds,
      explicitChildrenIds,
      pairBond: info.pairBond || prev.pairBond,
      isFounder: (info.isFounder || prev.isFounder) && parentIds.length === 0,
      isChildAdmittedExternal:
        provider.label === "External" &&
        (info.isChildAdmittedExternal ||
          prev.isChildAdmittedExternal ||
          guardianParentIds.length > 0 ||
          parentIds.length > 0),
    });
  }
}

function roleLabel(role) {
  switch (role) {
    case "founder":
      return "Founder";
    case "child-external":
      return "Child-admitted external";
    case "offspring":
      return "Island offspring";
    case "external-entrant":
      return "External entrant";
    default:
      return "Settler";
  }
}

function makeKinRow(label, ids, knownIds) {
  const row = el("p", null, { class: "lineage-kin-row" });
  row.append(el("span", `${label}: `, { class: "lineage-kin-label" }));
  ids.forEach((id, idx) => {
    if (idx > 0) row.append(document.createTextNode(", "));
    if (knownIds.has(id)) {
      const jump = el("button", id, {
        type: "button",
        class: "linkish lineage-kin-link",
        "aria-label": `Select ${id}`,
      });
      jump.addEventListener("click", () => {
        void select(id);
      });
      row.append(jump);
    } else {
      row.append(el("span", `${id} (off-island)`, { class: "lineage-kin-missing" }));
    }
  });
  return row;
}

function drawLineageTree() {
  if (!lineagePanelEl || !lineageTreeEl) return;
  if (!everyone.length) {
    lineagePanelEl.hidden = true;
    lineageTreeEl.replaceChildren();
    if (lineageStatsEl) lineageStatsEl.replaceChildren();
    return;
  }

  const tree = buildLineageTree(everyone.map(mergedPerson));
  const knownIds = new Set(tree.nodes.map((n) => n.id));
  const filteredNodes =
    lineageProviderFilter === "all"
      ? tree.nodes
      : tree.nodes.filter((n) => n.provider.label === lineageProviderFilter);

  if (lineageStatsEl) {
    const statItems = [
      ["People", String(tree.stats.total)],
      ["Founders", String(tree.stats.founders)],
      ["Native", String(tree.stats.native)],
      ["External", String(tree.stats.external)],
      ["With recorded parents", String(tree.stats.offspring)],
    ];
    lineageStatsEl.replaceChildren(
      ...statItems.map(([label, val]) => {
        const pill = el("span", null, { class: "lineage-stat" });
        pill.append(el("span", `${label}: `, { class: "lineage-stat-label" }), el("strong", val));
        return pill;
      }),
    );
  }

  if (lineageLoadAllEl) {
    const uninspected = everyone.filter((h) => !inspectedLineage.get(h.agent_id)?.inspectedFull);
    lineageLoadAllEl.hidden = uninspected.length === 0;
  }

  if (filteredNodes.length === 0) {
    lineageTreeEl.replaceChildren(
      emptyState(
        `No ${lineageProviderFilter.toLowerCase()} inhabitants in lineage`,
        "Choose another provider filter to view everyone on the island.",
      ),
    );
    lineagePanelEl.hidden = false;
    return;
  }

  const generations = tree.generations
    .map((gen) => ({
      ...gen,
      nodes: gen.nodes.filter(
        (n) => lineageProviderFilter === "all" || n.provider.label === lineageProviderFilter,
      ),
    }))
    .filter((gen) => gen.nodes.length > 0);

  const list = el("ol", null, {
    class: "lineage-generations",
    role: "tree",
    "aria-label": "Family and lineage tree by generation",
  });

  for (const gen of generations) {
    const genLi = el("li", null, { class: "lineage-gen", role: "presentation" });
    genLi.append(el("h3", gen.label, { class: "lineage-gen-title" }));
    const group = el("ul", null, { class: "lineage-nodes", role: "group" });
    for (const node of gen.nodes) {
      const card = el("li", null, {
        class: `lineage-node${node.id === selected ? " is-selected" : ""}`,
        role: "presentation",
      });
      const selectBtn = el("button", null, {
        type: "button",
        class: "lineage-node-select",
        role: "treeitem",
        "aria-selected": String(node.id === selected),
        "data-lineage-agent": node.id,
        "aria-label": `${node.name}, ${node.provider.label}, ${roleLabel(node.role)}, ${node.status}`,
      });
      const head = el("span", null, { class: "lineage-node-head" });
      head.append(el("span", node.name, { class: "lineage-node-name" }), inlineProviderBadge(node.provider));
      const metaParts = [
        roleLabel(node.role),
        node.ageYears !== null ? ageWords(node.ageYears) : null,
        node.status !== "Unknown" ? node.status : null,
      ].filter(Boolean);
      selectBtn.append(head, el("span", metaParts.join(" · "), { class: "lineage-node-meta" }));
      selectBtn.addEventListener("click", () => {
        void select(node.id);
      });
      card.append(selectBtn);

      const kinWrap = el("div", null, { class: "lineage-kin" });
      if (node.parentIds.length > 0) {
        kinWrap.append(
          makeKinRow(
            node.isChildAdmittedExternal ? "Consenting parents" : "Parents",
            node.parentIds,
            knownIds,
          ),
        );
      }
      if (node.childrenIds.length > 0) {
        kinWrap.append(makeKinRow("Children", node.childrenIds, knownIds));
      }
      if (node.siblingIds.length > 0) {
        kinWrap.append(makeKinRow("Siblings", node.siblingIds, knownIds));
      }
      if (node.pairBond) {
        kinWrap.append(makeKinRow("Pair bond", [node.pairBond], knownIds));
      }
      if (kinWrap.childNodes.length > 0) card.append(kinWrap);
      group.append(card);
    }
    genLi.append(group);
    list.append(genLi);
  }

  lineageTreeEl.replaceChildren(list);
  lineagePanelEl.hidden = false;
}

function onLineageTreeKey(event) {
  if (!lineageTreeEl) return;
  const keys = ["ArrowDown", "ArrowUp", "ArrowRight", "ArrowLeft", "Home", "End"];
  if (!keys.includes(event.key)) return;
  const items = [...lineageTreeEl.querySelectorAll('[role="treeitem"]')];
  if (!items.length) return;
  const idx = items.indexOf(document.activeElement);
  if (idx === -1) return;
  event.preventDefault();
  let nextIdx = idx;
  if (event.key === "ArrowDown" || event.key === "ArrowRight") {
    nextIdx = Math.min(items.length - 1, idx + 1);
  } else if (event.key === "ArrowUp" || event.key === "ArrowLeft") {
    nextIdx = Math.max(0, idx - 1);
  } else if (event.key === "Home") {
    nextIdx = 0;
  } else if (event.key === "End") {
    nextIdx = items.length - 1;
  }
  items[nextIdx].focus();
}

function drawPerson(person) {
  const summary = person.summary || {};
  const extracted = extractPersonLineage(person);
  if (extracted) {
    inspectedLineage.set(extracted.id, { ...extracted, inspectedFull: true });
    updateRosterBadge(extracted.id, extracted.provider);
  }
  const badge = providerBadgeInfo(person);
  const head = el("div", null, { class: "person-head" });
  head.append(el("h2", displayName(summary)));
  const chips = el("ul", null, { class: "chips" });
  chips.append(
    chip(summary.status === "alive" ? "Alive" : summary.status, summary.status === "alive" ? "is-alive" : "is-dead"),
    el("li", badge.label, { class: badge.cssClass, "aria-label": badge.ariaLabel }),
    chip(summary.biological_sex),
    chip(ageWords(summary.age_years)),
    chip(summary.human_id),
  );

  detailEl.replaceChildren(
    el("h2", "Selected person", { class: "visually-hidden", id: "detail-heading" }),
    head,
    chips,
  );

  const grid = el("div", null, { class: "section-grid" });
  for (const section of person.sections || []) grid.append(readingGroup(section));
  detailEl.append(grid, recordDetails(person));
  drawLineageTree();
}

function loadingPerson() {
  const wrap = el("div", null, { class: "loading" });
  wrap.append(
    el("span", null, { class: "skeleton half" }),
    el("span", null, { class: "skeleton wide" }),
    el("span", null, { class: "skeleton" }),
    el("span", null, { class: "skeleton wide" }),
  );
  detailEl.replaceChildren(wrap);
}

const personInspection = createLivePersonInspector(
  (live, agentId, signal) => getJson(personRecordPath(live, agentId), { signal }),
  (person) => {
    clearOffline();
    drawPerson(person);
  },
  (error) => {
    detailEl.replaceChildren(emptyState("That record could not be read", explain(error)));
    const retry = el("button", "Try again", { type: "button", class: "secondary" });
    retry.addEventListener("click", () => select(selected));
    detailEl.append(retry);
  },
  (error) => {
    // Do not replace the last good inspected snapshot on a transient poll
    // failure. The next successful refresh will clear the offline warning.
    if (error.status !== 404) reportOffline(error);
  },
);

async function select(agentId) {
  selected = agentId;
  markSelected(agentId);
  const url = new URL(location.href);
  url.searchParams.set("human", agentId);
  history.replaceState(null, "", url);
  loadingPerson();
  await personInspection.select(agentId, onTheIsland);
}

function describeStatus(status) {
  const where = status.data_dir ? `stored in ${status.data_dir}` : "held in memory only";
  const clock = status.time_running ? "the island clock is running" : "the island clock has not started";
  return `${count(status.population, "person", "people")}, ${where} · ${clock}.`;
}

/// What this roster is of, said plainly. A reader should never have to work
/// out whether they are looking at people who live somewhere or records on
/// a disk.
function describeWorld(world) {
  const behind = world.tick - world.records_at_tick;
  const freshness =
    behind <= 0
      ? "Their records are current."
      : `Their full records were read ${behind} step${behind === 1 ? "" : "s"} ago; where they are and whether they are asleep is current.`;
  return `${count(world.people.length, "person", "people")} living on the island. ${freshness}`;
}

async function load() {
  try {
    const { status, roster, onTheIsland: live } = await loadPeopleRoster(getJson);
    // Validate the complete source before changing visible mode or people.
    // A malformed response must leave the previous valid roster intact.
    const nextPeople = preparePeopleRoster(roster, live, selected);
    if (live) liveRosterPoller.seed(roster);
    clearOffline();
    onTheIsland = live;
    absorbLineageRecords(live ? roster.people : roster);
    if (onTheIsland) {
      // The standing copy says nothing has stepped these people, which is
      // true of a stored population and false of a living one.
      leadEl.textContent =
        "Pick someone to see how they are: who they are, what their body is " +
        "doing, how they feel and how they think. These people are living on " +
        "the island — the readings move as they breathe, sleep and eat.";
      // The world's people in the shape this roster already draws.
      everyone = nextPeople;
      statusEl.textContent = describeWorld(roster);
    } else {
      everyone = nextPeople;
      statusEl.textContent = describeStatus(status);
    }
    fillChrome(status);
    if (everyone.length === 0) {
      personInspection.invalidate();
      selected = null;
      rosterEl.replaceChildren();
      detailEl.replaceChildren(
        emptyState(
          "Nobody lives here yet",
          onTheIsland
            ? "The island is running but has nobody on it."
            : "Create the first person and they will appear in this roster.",
        ),
      );
      rosterCountEl.textContent = "";
      drawLineageTree();
      return;
    }
    drawRoster();
    drawLineageTree();
    const wanted = new URLSearchParams(location.search).get("human");
    const first = everyone.find((human) => human.agent_id === wanted) || sorted(everyone, sortEl.value)[0];
    if (first) select(first.agent_id);
  } catch (error) {
    reportOffline(error);
    statusEl.textContent = "The roster could not be loaded.";
    message(detailEl, `Nothing can be read: ${explain(error)}`, "hint");
  }
}

// The selected record already refreshes, but the roster must also reflect
// arrivals and deaths. Keep the current selection and inspector intact when
// it still exists; only select a different person when the old one disappears.
const liveRosterPoller = createLiveRosterPoller(
  (signal) => getJson("/api/world/humans", { signal }),
  (roster) => {
    const next = reconcileLiveRoster(roster, selected);
    absorbLineageRecords(roster.people);
    everyone = next.people;
    statusEl.textContent = describeWorld(roster);
    clearOffline();
    if (everyone.length === 0) {
      personInspection.invalidate();
      selected = null;
      rosterEl.replaceChildren();
      rosterCountEl.textContent = "Nobody lives on the island right now.";
      detailEl.replaceChildren(emptyState("Nobody lives here yet", "The running island has nobody to inspect."));
      drawLineageTree();
      return;
    }
    drawRoster();
    drawLineageTree();
    if (next.selectionChanged) void select(next.selected);
  },
  (error) => { if (error.status !== 404) reportOffline(error); },
);

async function loadAllFamilyRecords() {
  if (!lineageLoadAllEl || !everyone.length) return;
  const missing = everyone.filter((h) => !inspectedLineage.get(h.agent_id)?.inspectedFull);
  if (!missing.length) {
    drawLineageTree();
    return;
  }
  lineageLoadAllEl.disabled = true;
  const previousText = lineageLoadAllEl.textContent;
  lineageLoadAllEl.textContent = `Loading ${missing.length} record${missing.length === 1 ? "" : "s"}…`;
  try {
    for (const human of missing) {
      const record = await getJson(personRecordPath(onTheIsland, human.agent_id));
      const extracted = extractPersonLineage(record);
      if (extracted) {
        inspectedLineage.set(extracted.id, { ...extracted, inspectedFull: true });
      }
    }
    drawRoster();
    drawLineageTree();
  } catch (error) {
    if (error.status !== 404) reportOffline(error);
  } finally {
    lineageLoadAllEl.disabled = false;
    lineageLoadAllEl.textContent = previousText;
  }
}

searchEl.addEventListener("input", drawRoster);
sortEl.addEventListener("change", drawRoster);
if (providerFilterEl) providerFilterEl.addEventListener("change", drawRoster);
rosterEl.addEventListener("keydown", onRosterKey);
if (lineageTreeEl) lineageTreeEl.addEventListener("keydown", onLineageTreeKey);
if (lineageLoadAllEl) lineageLoadAllEl.addEventListener("click", () => { void loadAllFamilyRecords(); });
for (const btn of lineageFilterButtons) {
  btn.addEventListener("click", () => {
    lineageProviderFilter = btn.dataset.provider || "all";
    for (const b of lineageFilterButtons) {
      b.setAttribute("aria-pressed", String(b === btn));
    }
    drawLineageTree();
  });
}
// A back or forward step should land on the person in the address bar.
addEventListener("popstate", () => {
  const wanted = new URLSearchParams(location.search).get("human");
  if (wanted && wanted !== selected) select(wanted);
});

// Before anything is asked for, so the control is there to type a
// token into when the first request comes back 401.
mountServerChrome();
load();

// Refresh the roster too: the initial list must not stay frozen while the
// simulated population changes. Hidden tabs and stored populations do not poll.
setInterval(() => {
  if (onTheIsland && !document.hidden) void liveRosterPoller.refresh();
}, 5000);

// A request started while visible can finish after the tab is hidden. Stop
// that request so its stale roster cannot replace the last inspected state.
document.addEventListener("visibilitychange", () => {
  if (document.hidden) liveRosterPoller.suspend();
});
addEventListener("pagehide", () => liveRosterPoller.suspend());

// Live human records change on every simulation tick. Refresh the selected
// person's snapshot without resetting the scroll, URL or loading skeleton.
// Hidden tabs and stored (non-running) populations do not poll.
setInterval(() => {
  if (onTheIsland && selected && !document.hidden) {
    void personInspection.refresh();
  }
}, 5000);

// ---------------------------------------------------------------------------
// What the islanders have said to each other.
//
// The engine has generated these all along and nothing has ever shown them:
// `HumanSystem` keeps a bounded feed, `mk_view` projects it, and no surface
// read it. A simulation whose people talk and whose dashboard cannot show a
// word of it is only half observable, and it is the half that cannot be
// checked by looking.
// ---------------------------------------------------------------------------

const talkPanelEl = document.getElementById("talk-panel");
const talkEl = document.getElementById("talk");
const talkNoteEl = document.getElementById("talk-note");

/// One conversation, as the end of an exchange with the speakers named.
///
/// A conversation is the whole exchange between a pair, not the minute of
/// it that happened on one tick, so it spans `tick` to `last_tick` and can
/// hold hundreds of lines. The backend sends the most recent of them and
/// `lines_said` says how many there really are; this card shows that span
/// and that count, so nobody reads a tail as the whole thing.
function conversationCard(conversation) {
  const card = el("article", null, { class: "talk-card" });
  const head = el("p", null, { class: "talk-head" });
  const last = conversation.last_tick ?? conversation.tick;
  const when =
    last > conversation.tick
      ? `ticks ${conversation.tick}-${last}`
      : `tick ${conversation.tick}`;
  head.append(
    el("span", when, { class: "talk-tick" }),
    el("span", conversation.relationship, { class: "talk-rel" }),
  );
  card.append(head);
  // `lines_said` is 0 from a backend too old to send it, which means "no
  // count given" rather than "nothing was said" -- so only say the lines
  // are a tail when the count is there and is actually larger.
  const linesSaid = conversation.lines_said ?? 0;
  if (linesSaid > conversation.lines.length) {
    card.append(
      el("p", `the last ${conversation.lines.length} of ${linesSaid} lines`, {
        class: "talk-more",
      }),
    );
  }
  for (const line of conversation.lines) {
    const said = el("p", null, { class: "talk-line" });
    // The name the engine used. When a person has no typed-in name it is
    // their id, which is what `Person` does everywhere else on this
    // dashboard rather than inventing something friendlier.
    said.append(el("span", `${line.speaker_name}: `, { class: "talk-who" }));
    said.append(document.createTextNode(line.text));
    card.append(said);
  }
  return card;
}

const conversationRequest = createLatestRequest();
const conversationClock = createConversationClockGuard();

async function loadConversations() {
  if (document.hidden) return;
  // A slow earlier poll must not replace newer dialogue or hide the panel
  // after a later poll succeeded. Both successes and failures are ordered.
  await conversationRequest.load(
    (signal) => getJson("/api/conversations", { signal }),
    (data) => {
      // Reject malformed snapshots before changing the note or dialogue cards.
      validateConversationFeed(data);
      // A later HTTP response can still carry an older simulation projection.
      // Ignore it without hiding the last good dialogue or rewinding the clock.
      if (!conversationClock.accept(data)) return;
      // Shown rather than paraphrased, like the island page's notes: a reader
      // needs to know these lines are composed from real state and that no
      // language model wrote them.
      talkNoteEl.textContent = data.note;
      if (!data.conversations.length) {
        talkEl.replaceChildren(
          emptyState(
            "Nobody has spoken yet",
            "Conversations happen when people are near each other or are kin. None has been generated on this island so far.",
          ),
        );
      } else {
        talkEl.replaceChildren(...data.conversations.map(conversationCard));
      }
      talkPanelEl.hidden = false;
    },
    (error) => {
      // A missing island is not an error worth shouting about here: the page
      // already says there is no world. Any other failure hides the panel
      // rather than showing an empty one that looks like silence.
      if (error.status === 404) conversationClock.reset();
      else reportOffline(error);
      talkPanelEl.hidden = true;
    },
  );
}

loadConversations();
// People keep talking while the page is open, so this refreshes. Five
// seconds matches the island page's own cadence.
setInterval(() => {
  if (!document.hidden) void loadConversations();
}, 5000);
document.addEventListener("visibilitychange", () => {
  if (document.hidden) conversationRequest.invalidate();
  else void loadConversations();
});
addEventListener("pagehide", () => conversationRequest.invalidate());
