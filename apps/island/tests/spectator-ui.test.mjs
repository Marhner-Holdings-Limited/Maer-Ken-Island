import test from "node:test";
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import {
  buildSectorInspectorCards,
  buildSpectatorChronicle,
  createVisibilityAwarePoller,
  dayPhaseInfo,
  filterPublicPeople,
  sanitizePublicPersonDetail,
  shouldAcceptWorldSnapshot,
  summarizePublicPopulation,
} from "../static/spectator-view.mjs";
import { buildLineageTree } from "../static/lineage-tree.mjs";

test("dayPhaseInfo computes 36-hour Marr'Kena clock phases and year/day", () => {
  const dawn = dayPhaseInfo({ days: 0, hour_of_day: 9, day_length_hours: 36, year_length_days: 288 });
  assert.equal(dawn.yearNumber, 1);
  assert.equal(dawn.dayOfYear, 1);
  assert.equal(dawn.timeText, "09:00");
  assert.equal(dawn.phase, "Dawn");

  const midday = dayPhaseInfo({ days: 288.5, hour_of_day: 18, day_length_hours: 36, year_length_days: 288 });
  assert.equal(midday.yearNumber, 2);
  assert.equal(midday.dayOfYear, 1);
  assert.equal(midday.phase, "Daylight");

  const dusk = dayPhaseInfo({ days: 5, hour_of_day: 27, day_length_hours: 36 });
  assert.equal(dusk.phase, "Dusk");

  const night = dayPhaseInfo({ days: 5, hour_of_day: 33, day_length_hours: 36 });
  assert.equal(night.phase, "Night");
});

test("summarizePublicPopulation and filterPublicPeople classify Native and External citizens", () => {
  const people = [
    { agent_id: "Gem-D", alive: true, asleep: false, cognition_provider: "Native", space: "Bedroom" },
    { agent_id: "Ext-1", alive: true, asleep: true, cognition_provider: "External", space: "Workshop" },
    { agent_id: "Elder", alive: false, asleep: false, cognition_provider: "Native", space: null },
  ];
  const summary = summarizePublicPopulation(people);
  assert.deepEqual(summary, {
    total: 3,
    alive: 2,
    deceased: 1,
    awake: 1,
    asleep: 1,
    nativeAlive: 1,
    externalAlive: 1,
  });

  assert.deepEqual(
    filterPublicPeople(people, { provider: "External", onlyAlive: true }).map((p) => p.agent_id),
    ["Ext-1"],
  );
  assert.deepEqual(
    filterPublicPeople(people, { query: "gem", provider: "all" }).map((p) => p.agent_id),
    ["Gem-D"],
  );
});

test("sanitizePublicPersonDetail strips any sensitive or operator fields", () => {
  const sanitized = sanitizePublicPersonDetail({
    summary: { agent_id: "Ext-1" },
    cognition_provider: "External",
    sections: [
      {
        title: "Identity",
        fields: [
          { label: "Age", value: "26 years" },
          { label: "External account_id", value: "acct_secret_123" },
          { label: "Control token", value: "tok-xyz" },
        ],
      },
    ],
  });
  assert.equal(sanitized.sections.length, 1);
  assert.deepEqual(sanitized.sections[0].fields, [{ label: "Age", value: "26 years" }]);
});

test("buildSpectatorChronicle sorts newest ticks first", () => {
  const items = buildSpectatorChronicle(
    {
      entries: [
        { tick: 10, sequence: 0, what: "first" },
        { tick: 12, sequence: 0, what: "second" },
        { tick: 12, sequence: 1, what: "third" },
      ],
    },
    null,
  );
  assert.deepEqual(
    items.map((e) => e.what),
    ["third", "second", "first"],
  );
});

test("spectate.html and spectate.js contain zero mutation controls, operator links, or secret chrome", async () => {
  const html = await readFile(new URL("../static/spectate.html", import.meta.url), "utf8");
  const js = await readFile(new URL("../static/spectate.js", import.meta.url), "utf8");

  assert.match(html, /<a class="skip-link" href="#main">/);
  assert.match(html, /<nav class="site-nav" aria-label="Main">/);
  assert.match(html, /<main id="main" tabindex="-1">/);
  assert.match(html, /id="viewer-mode-banner"[^>]*role="status"/);
  assert.doesNotMatch(html, /\sstyle=/i);
  assert.doesNotMatch(html, /<script(?![^>]*\bsrc=)/i);

  for (const forbidden of [
    "/god",
    "/creator",
    ".secret_storage_key",
    "MK_STORAGE_KEY",
    "data_dir",
    "postJson",
    "/api/control",
    "/api/world/interventions",
    "/api/world/moderation",
    "/api/world/operator",
    "method=\"post\"",
  ]) {
    assert.ok(!html.includes(forbidden), `spectate.html must not contain ${forbidden}`);
    assert.ok(!js.includes(forbidden), `spectate.js must not contain ${forbidden}`);
  }

  for (const broken of ["formatIndustryInspectors", "tree.counts", "gen.generation", "statusTone"]) {
    assert.ok(!js.includes(broken), `spectate.js must not contain broken reference ${broken}`);
  }
});

test("buildSectorInspectorCards returns ordered 7-sector array with statusClass for full and fallback worlds", () => {
  const fallbackCards = buildSectorInspectorCards({
    world: {
      estate: { battery_charge_kwh: 12.5, battery_capacity_kwh: 40, fuel_litres: 90 },
      land: { trees: 200000 },
      stocks: { material_water_kg: 1200, food_shortfalls: 0, water_shortfalls: 0 },
    },
    industry: null,
    town: null,
    power: null,
    timber: null,
    food: null,
  });
  assert.equal(fallbackCards.length, 7);
  assert.deepEqual(
    fallbackCards.map((c) => c.id),
    ["power", "petroleum", "town", "food", "timber", "payroll", "finance"],
  );
  for (const card of fallbackCards) {
    assert.ok(typeof card.statusClass === "string");
    assert.ok(!card.statusClass.includes("undefined"));
  }

  const fullCards = buildSectorInspectorCards({
    world: { estate: {}, land: {}, stocks: {} },
    industry: {
      chain: true,
      fields: [{ analogue: "Taranaki" }],
      refined_m3: 42,
      atmos_ch4_kgc: 1.5,
      money: true,
      issued_cents: 10000,
      held_cents: 10000,
      money_closes: true,
      accounts: [{ kind: "Person", name: "Gem-D", cents: 10000 }],
      loans: [],
      enterprises: [{ name: "TimberCo" }],
      payslips: [{ gross: 5000, paid: 4500, kiwisaver_paid: 500, owed: 0 }],
    },
    town: { founded: true, residents: ["Gem-D"], enterprises: [] },
    power: {
      battery_charge_kwh: 20,
      battery_capacity_kwh: 40,
      solar_rated_kw: 5,
      fuel_stores: [{ litres: 100 }],
      generators: [],
      loads: [{ in_use: true }],
      vehicles: [],
    },
    timber: { standing_trees: 199500, seasoned_wood_kg: 500, stored: { count: 4, dry_kg: 300 } },
    food: { material_food_kg: 120, material_water_kg: 800, house_food_kg: 40, house_water_kg: 150 },
  });
  assert.equal(fullCards.find((c) => c.id === "power")?.statusClass, "is-active");
  assert.equal(fullCards.find((c) => c.id === "finance")?.statusClass, "is-active");
});

test("buildLineageTree exposes stats and generation labels expected by god.js and spectate.js", () => {
  const tree = buildLineageTree([
    { agent_id: "Gem-D", alive: true, age_years: 28, cognition_provider: "Native" },
    {
      agent_id: "Child-1",
      alive: true,
      age_years: 2,
      cognition_provider: "Native",
      parent_ids: ["Gem-D"],
    },
  ]);
  assert.equal(tree.stats.total, 2);
  assert.equal(tree.stats.founders, 1);
  assert.equal(tree.generations.length, 2);
  assert.ok(typeof tree.generations[0].label === "string" && tree.generations[0].label.length > 0);
});

test("shouldAcceptWorldSnapshot enforces monotonic ticks and surfaces stopped worlds", () => {
  assert.equal(shouldAcceptWorldSnapshot(100, { running: false }), true);
  assert.equal(shouldAcceptWorldSnapshot(100, null), true);
  assert.equal(shouldAcceptWorldSnapshot(100, { running: true, clock: { tick: 99 } }), false);
  assert.equal(shouldAcceptWorldSnapshot(100, { running: true, clock: { tick: 100 } }), true);
  assert.equal(shouldAcceptWorldSnapshot(100, { running: true, clock: { tick: 105 } }), true);
  assert.equal(shouldAcceptWorldSnapshot(null, { running: true, clock: { tick: -1 } }), false);
});

test("createVisibilityAwarePoller prevents overlapping runs and resumes on visibilitychange", async () => {
  const listeners = new Map();
  const fakeDoc = {
    hidden: false,
    addEventListener(type, fn) {
      listeners.set(type, fn);
    },
    removeEventListener(type) {
      listeners.delete(type);
    },
  };
  let calls = 0;
  let release;
  const gate = new Promise((resolve) => {
    release = resolve;
  });
  const poller = createVisibilityAwarePoller(
    async () => {
      calls += 1;
      await gate;
    },
    60_000,
    { doc: fakeDoc },
  );

  const first = poller.runNow();
  const overlapped = poller.runNow();
  assert.equal(calls, 1);
  release();
  await Promise.all([first, overlapped]);

  fakeDoc.hidden = true;
  listeners.get("visibilitychange")?.();
  assert.equal(calls, 1);

  fakeDoc.hidden = false;
  await listeners.get("visibilitychange")?.();
  assert.equal(calls, 2);

  poller.stop();
  assert.equal(listeners.size, 0);
});
