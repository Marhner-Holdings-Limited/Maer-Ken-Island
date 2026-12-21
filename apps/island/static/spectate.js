// Public Spectator UI controller.
// Strictly read-only: zero mutations, zero operator endpoints, zero control tokens.
"use strict";

import {
  ageWords,
  clearOffline,
  count,
  el,
  explain,
  getImage,
  getJson,
  mountServerChrome,
  readIfAvailable,
  reportOffline,
} from "/static/app.js";
import { cellEnvironmentDetails, createCellSelectionGate } from "/static/cell-details.mjs";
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
  sanitizePublicPersonDetail,
  shouldAcceptWorldSnapshot,
  summarizePublicPopulation,
} from "/static/spectator-view.mjs";
import { createWorldMap } from "/static/world-map.mjs";

const noWorldEl = document.getElementById("no-world");
const clockEl = document.getElementById("spectate-clock");
const phasePill = document.getElementById("spectate-phase-pill");
const auditsPill = document.getElementById("spectate-audits-pill");
const metaEl = document.getElementById("spectate-meta");
const vitalsEl = document.getElementById("spectate-vitals");

const mapFollowBtn = document.getElementById("sp-map-follow");
const mapTownBtn = document.getElementById("sp-map-town");
const mapScaleEl = document.getElementById("sp-map-scale");
const cellReadoutEl = document.getElementById("sp-cell-readout");

const rosterSummaryEl = document.getElementById("sp-roster-summary");
const searchEl = document.getElementById("sp-search");
const aliveOnlyBtn = document.getElementById("sp-alive-only");
const watchlistEl = document.getElementById("sp-watchlist");
const profileEl = document.getElementById("sp-profile");

const sectorsGridEl = document.getElementById("sp-sectors-grid");
const propertiesListEl = document.getElementById("sp-properties-list");
const lineageStatsEl = document.getElementById("sp-lineage-stats");
const lineageTreeEl = document.getElementById("sp-lineage-tree");
const conversationsEl = document.getElementById("sp-conversations");
const chronicleEl = document.getElementById("sp-chronicle");

let currentWorld = null;
let selectedAgentId = null;
let followSelected = false;
let providerFilter = "all";
let onlyAlive = false;
let lastAcceptedTick = null;
let personSelectSeq = 0;
let personSelectAbort = null;
const cellGate = createCellSelectionGate();
const detailedPeople = new Map();

function statCard(label, value, note) {
  const card = el("div", null, { class: "stat" });
  card.append(
    el("div", label, { class: "label" }),
    el("div", value, { class: "value" }),
    el("div", note || " ", { class: "note" }),
  );
  return card;
}

function activateExploreTab(name) {
  const buttons = [...document.querySelectorAll("[data-sp-tab]")];
  for (const btn of buttons) {
    const active = btn.dataset.spTab === name;
    btn.setAttribute("aria-selected", String(active));
    btn.setAttribute("tabindex", active ? "0" : "-1");
    const panel = document.getElementById(`sp-tab-${btn.dataset.spTab}`);
    if (panel) {
      panel.hidden = active ? false : "until-found";
      if (active) panel.setAttribute("tabindex", "0");
      else panel.removeAttribute("tabindex");
    }
    if (active && typeof btn.scrollIntoView === "function") {
      btn.scrollIntoView({ block: "nearest", inline: "nearest" });
    }
  }
}

const spTabButtons = [...document.querySelectorAll("[data-sp-tab]")];
for (const btn of spTabButtons) {
  const panel = document.getElementById(`sp-tab-${btn.dataset.spTab}`);
  if (panel) {
    panel.addEventListener("beforematch", () => activateExploreTab(btn.dataset.spTab));
  }
  btn.addEventListener("click", () => activateExploreTab(btn.dataset.spTab));
  btn.addEventListener("keydown", (event) => {
    const index = spTabButtons.indexOf(btn);
    if (index === -1) return;
    let nextIndex = null;
    if (event.key === "ArrowRight") nextIndex = (index + 1) % spTabButtons.length;
    else if (event.key === "ArrowLeft") nextIndex = (index - 1 + spTabButtons.length) % spTabButtons.length;
    else if (event.key === "Home") nextIndex = 0;
    else if (event.key === "End") nextIndex = spTabButtons.length - 1;
    if (nextIndex === null) return;
    event.preventDefault();
    const nextBtn = spTabButtons[nextIndex];
    activateExploreTab(nextBtn.dataset.spTab);
    nextBtn.focus();
  });
}
document.getElementById("nav-lineage-jump")?.addEventListener("click", () => activateExploreTab("lineage"));
document.getElementById("nav-chronicle-jump")?.addEventListener("click", () => activateExploreTab("chronicle"));

const map = createWorldMap({
  canvas: document.getElementById("spectate-map"),
  getJson,
  getImage,
  onScaleChange(info) {
    if (mapScaleEl) mapScaleEl.textContent = info.acrossLabel;
  },
  onPersonClick(person) {
    void selectPerson(person.agent_id);
  },
  async onCellClick({ row, col }) {
    const token = cellGate.begin();
    try {
      const data = await getJson(`/api/cell/${row}/${col}`);
      if (!cellGate.isCurrent(token)) return;
      const c = data.cell;
      const lines = [
        el("p", `Cell ${c.row}, ${c.col} (${c.latitude.toFixed(4)}°, ${c.longitude.toFixed(4)}°)`),
        el(
          "p",
          c.land
            ? `Land, ${c.elevation_m.toFixed(0)} m above sea level.`
            : `Sea, ${(-c.elevation_m).toFixed(0)} m deep.`,
        ),
        ...cellEnvironmentDetails(c).map((line) => el("p", line)),
      ];
      if (Number.isSafeInteger(c.marine_aquatic_species) && c.marine_aquatic_species > 0) {
        lines.push(
          el(
            "p",
            `Marine biota: ${c.marine_aquatic_species} species, ${Number(c.marine_aquatic_biomass_t || 0).toFixed(1)} t biomass (uncalibrated estimate).`,
          ),
        );
      }
      cellReadoutEl.replaceChildren(...lines);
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

document.getElementById("sp-map-in").addEventListener("click", () => map.zoomIn());
document.getElementById("sp-map-out").addEventListener("click", () => map.zoomOut());
document.getElementById("sp-map-whole").addEventListener("click", () => map.fitWhole());
document.getElementById("sp-map-estate").addEventListener("click", () => map.focusEstate());
document.getElementById("sp-map-town").addEventListener("click", () => map.focusTown());
document.getElementById("sp-map-trees").addEventListener("click", () => map.focusTrees());
document.getElementById("sp-map-layer").addEventListener("change", (e) => {
  map.setLayer(e.target.value);
});
mapFollowBtn.addEventListener("click", () => {
  followSelected = !followSelected;
  mapFollowBtn.setAttribute("aria-pressed", String(followSelected));
  map.setFollowPerson(followSelected ? selectedAgentId : null);
});

function renderWatchlist() {
  if (!currentWorld?.people) return;
  const active = document.activeElement;
  const focusedId = watchlistEl.contains(active) ? active.dataset.inhabitantId : undefined;
  let replacement;
  const filtered = filterPublicPeople(currentWorld.people, {
    query: searchEl.value,
    provider: providerFilter,
    onlyAlive,
  });
  if (!filtered.length) {
    watchlistEl.replaceChildren(el("li", "No matching inhabitants.", { class: "hint" }));
    if (focusedId !== undefined) searchEl.focus();
    return;
  }
  const items = filtered.map((person) => {
    const badge = providerBadgeInfo(person);
    const btn = el("button", null, {
      type: "button",
      "aria-pressed": String(person.agent_id === selectedAgentId),
    });
    btn.dataset.inhabitantId = person.agent_id;
    if (person.agent_id === focusedId) replacement = btn;
    const top = el("span", null, { class: "watchlist-top" });
    top.append(
      el("span", person.agent_id),
      el("span", badge.label, { class: `badge-inline ${badge.label === "External" ? "is-external" : "is-native"}` }),
    );
    const state = !person.alive ? "deceased" : person.asleep ? "asleep" : "awake";
    const meta = el(
      "span",
      `${state} · ${person.space || "on island"} · ${ageWords(person.age_years)}`,
      { class: "watchlist-meta" },
    );
    btn.append(top, meta);
    btn.addEventListener("click", () => void selectPerson(person.agent_id));
    const li = el("li");
    li.append(btn);
    return li;
  });
  watchlistEl.replaceChildren(...items);
  if (focusedId !== undefined) (replacement ?? searchEl).focus({ preventScroll: true });
}

function renderPublicProfile(person, detail) {
  const clean = sanitizePublicPersonDetail(detail);
  const id = person?.agent_id || clean?.agent_id || "Inhabitant";
  const badge = providerBadgeInfo(clean || person);
  const wrap = el("div");
  const head = el("div", null, { class: "profile-actions" });
  const focusBtn = el("button", "Focus on map", { type: "button", class: "secondary" });
  focusBtn.addEventListener("click", () => map.focusPerson(id));
  const followBtn = el("button", followSelected ? "Following" : "Follow", { type: "button", class: "secondary" });
  followBtn.addEventListener("click", () => {
    followSelected = !followSelected;
    mapFollowBtn.setAttribute("aria-pressed", String(followSelected));
    map.setFollowPerson(followSelected ? id : null);
    followBtn.textContent = followSelected ? "Following" : "Follow";
  });
  head.append(el("h3", id), el("span", badge.label, { class: badge.cssClass }), focusBtn, followBtn);
  wrap.append(head);

  if (person) {
    const stateWord = !person.alive ? "Deceased" : person.asleep ? "Asleep" : "Awake";
    wrap.append(
      el(
        "p",
        `${stateWord} · ${ageWords(person.age_years)} · ${person.space || "out on the island"}`,
        { class: "panel-note" },
      ),
    );
  }

  if (clean?.sections?.length) {
    const sections = el("div", null, { class: "detail-sections" });
    for (const section of clean.sections) {
      const det = el("details");
      det.append(el("summary", section.title));
      const dl = el("dl", null, { class: "facts" });
      for (const f of section.fields) {
        dl.append(el("dt", f.label), el("dd", f.value));
      }
      det.append(dl);
      sections.append(det);
    }
    wrap.append(sections);
  }
  profileEl.replaceChildren(wrap);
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
  renderWatchlist();
  const basePerson = currentWorld?.people?.find((p) => p.agent_id === agentId) || null;
  renderPublicProfile(basePerson, detailedPeople.get(agentId) || null);
  try {
    const detail = await readIfAvailable(
      (path) => getJson(path, { signal }),
      `/api/world/humans/${encodeURIComponent(agentId)}`,
    );
    if (seq !== personSelectSeq) return;
    if (detail) {
      detailedPeople.set(agentId, detail);
      if (selectedAgentId === agentId) renderPublicProfile(basePerson, detail);
    }
  } catch (error) {
    if (error?.name === "AbortError") return;
    // Public projection summary remains displayed if detailed endpoint is locked.
  }
}

searchEl.addEventListener("input", renderWatchlist);
for (const btn of document.querySelectorAll("[data-sp-provider]")) {
  btn.addEventListener("click", () => {
    providerFilter = btn.dataset.spProvider;
    for (const other of document.querySelectorAll("[data-sp-provider]")) {
      other.setAttribute("aria-pressed", String(other === btn));
    }
    renderWatchlist();
  });
}
aliveOnlyBtn.addEventListener("click", () => {
  onlyAlive = !onlyAlive;
  aliveOnlyBtn.setAttribute("aria-pressed", String(onlyAlive));
  renderWatchlist();
});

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

  const phase = dayPhaseInfo(world.clock);
  clockEl.textContent = `Year ${phase.yearNumber}, Day ${phase.dayOfYear} · ${phase.timeText} / ${phase.dayLengthHours.toFixed(0)}h`;
  phasePill.textContent = phase.phase;
  phasePill.className = `pill ${phase.cssClass}`;
  auditsPill.textContent = `Audits: ${Number(world.stocks?.audits_closed || 0).toLocaleString()}`;
  metaEl.textContent = `Tick ${Number(world.clock?.tick || 0).toLocaleString()} · Speed ${world.clock?.requested_speed || "—"}`;

  const pop = summarizePublicPopulation(world.people);
  rosterSummaryEl.textContent = `${count(pop.alive, "living inhabitant", "living inhabitants")} (${pop.nativeAlive} Native, ${pop.externalAlive} External)`;
  vitalsEl.replaceChildren(
    statCard(
      "Living inhabitants",
      pop.alive.toLocaleString(),
      `${pop.nativeAlive} Native · ${pop.externalAlive} External`,
    ),
    statCard("Awake / Asleep", `${pop.awake} / ${pop.asleep}`, `${pop.deceased} deceased`),
    statCard(
      "Island vegetation",
      `${Number(world.land?.trees || 0).toLocaleString()} stems`,
      `${Math.round(world.land?.island_biomass_kgc || 0).toLocaleString()} kgC island biomass`,
    ),
    statCard(
      "Estate power & fuel",
      `${Number(world.estate?.battery_charge_kwh || 0).toFixed(1)} kWh`,
      `${Number(world.estate?.fuel_litres || 0).toFixed(0)} L fuel stored`,
    ),
  );

  renderWatchlist();
}

async function loadSecondary() {
  if (!currentWorld?.running) return;
  try {
    const [industry, town, power, timber, food, economy, properties, conversations, provenance] =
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
      ]);
    const timeline = provenance ? null : await readIfAvailable(getJson, "/api/timeline");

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

    const props = properties?.properties || [];
    if (props.length) {
      const wrap = el("div", null, { class: "card-grid" });
      for (const prop of props) {
        const art = el("article", null, { class: "card" });
        art.append(
          el("h3", prop.name),
          el("p", `${count(prop.buildings.length, "building", "buildings")} · ${count(prop.items.length, "item", "items")}`, { class: "panel-note" }),
        );
        wrap.append(art);
      }
      propertiesListEl.replaceChildren(el("h3", "Properties"), wrap);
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
      chronicleEl.replaceChildren(el("p", "No world events recorded yet.", { class: "hint" }));
    } else {
      const ul = el("ul", null, { class: "chronicle-list" });
      for (const entry of chronicle.slice(0, 60)) {
        const li = el("li", null, { class: "chronicle-item" });
        li.append(
          el("span", entry.what),
          el("span", `Tick ${entry.tick}`, { class: "chronicle-tick" }),
        );
        ul.append(li);
      }
      chronicleEl.replaceChildren(ul);
    }
  } catch (error) {
    if (error?.name === "AbortError") return;
    if (error?.status === 401 || error?.status === 403 || !error?.status) {
      reportOffline(error);
    }
  }
}

async function refreshPublicWorld() {
  const world = await getJson("/api/public/world");
  clearOffline();
  renderWorld(world);
}

async function init() {
  try {
    const version = await readIfAvailable(getJson, "/api/version");
    const verEl = document.getElementById("version");
    if (verEl && version?.server_version) verEl.textContent = `v${version.server_version}`;
    await refreshPublicWorld();
    await loadSecondary();
  } catch (error) {
    reportOffline(error);
  }
}

mountServerChrome();
void init();
createVisibilityAwarePoller(() => refreshPublicWorld().catch(() => {}), 2500);
createVisibilityAwarePoller(() => loadSecondary(), 10_000);
