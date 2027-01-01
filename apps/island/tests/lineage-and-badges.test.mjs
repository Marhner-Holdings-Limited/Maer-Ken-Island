import test from "node:test";
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import {
  providerBadgeInfo,
  extractPersonLineage,
  buildLineageTree,
  formatIndustryInspectors,
} from "../static/lineage-tree.mjs";

const SECRET_CANARIES = [
  "sk-live-secret-token-999",
  "bearer-override-xyz",
  "system-prompt-do-not-leak",
  "hash-abc-12345",
  "acct-private-id-77",
  "db-password-qwerty",
];

function assertNoSecrets(value, context = "output") {
  const serialized = JSON.stringify(value);
  for (const canary of SECRET_CANARIES) {
    assert.equal(
      serialized.includes(canary),
      false,
      `${context} must never expose secret canary ${canary}`,
    );
  }
}

test("providerBadgeInfo returns Native by default and External for embodied inhabitants without leaking secrets", () => {
  assert.deepEqual(providerBadgeInfo(null), {
    label: "Native",
    cssClass: "chip badge-provider is-native",
    ariaLabel: "Cognition provider: Native autonomous inhabitant",
  });
  assert.deepEqual(providerBadgeInfo({ agent_id: "Gem-D", alive: true }), {
    label: "Native",
    cssClass: "chip badge-provider is-native",
    ariaLabel: "Cognition provider: Native autonomous inhabitant",
  });

  const externalVariants = [
    { agent_id: "ext-1", cognition_provider: "External" },
    {
      agent_id: "ext-2",
      cognition_provider: {
        External: {
          account_id: SECRET_CANARIES[4],
          state: "ActiveConnected",
          fallback: "SafeSurvival",
        },
      },
    },
    { agent_id: "ext-3", provider: "external", is_external: true },
    {
      agent_id: "ext-4",
      embodiment: {
        state: "ActiveDisconnected",
        provider_kind: "openai.gpt-5",
        account_id: SECRET_CANARIES[4],
      },
    },
    {
      agent_id: "ext-5",
      sections: [{ id: "identity", fields: [{ label: "Cognition provider", value: "External" }] }],
    },
  ];

  for (const variant of externalVariants) {
    const badge = providerBadgeInfo({
      ...variant,
      token: SECRET_CANARIES[0],
      token_hash: SECRET_CANARIES[3],
      prompt: SECRET_CANARIES[2],
      system_prompt: SECRET_CANARIES[2],
      password: SECRET_CANARIES[5],
      credentials: { bearer: SECRET_CANARIES[1] },
    });
    assert.deepEqual(badge, {
      label: "External",
      cssClass: "chip badge-provider is-external",
      ariaLabel: "Cognition provider: External AI-controlled inhabitant",
    });
    assertNoSecrets(badge, `badge for ${variant.agent_id}`);
  }
});

test("buildLineageTree handles founders, natural offspring, child-admitted external entrants, and siblings deterministically", () => {
  const population = [
    {
      agent_id: "Gem-K",
      alive: true,
      age_years: 30,
      pair_bond: "Gem-D",
      generation: "First",
      token: SECRET_CANARIES[0],
    },
    {
      agent_id: "Gem-D",
      alive: true,
      age_years: 31,
      pair_bond: "Gem-K",
      generation: "First",
      system_prompt: SECRET_CANARIES[2],
    },
    {
      agent_id: "Native-Child-1",
      alive: true,
      age_years: 4.5,
      cognition_provider: "Native",
      profile: {
        canonical_schema: {
          reproductive_systems: {
            genetics_system: {
              birth_records: [
                {
                  birth_id: "birth_1",
                  agent_id: "Native-Child-1",
                  father_id: "Gem-D",
                  mother_id: "Gem-K",
                },
              ],
            },
          },
        },
      },
    },
    {
      agent_id: "Native-Child-2",
      alive: true,
      age_years: 2.0,
      father_id: "Gem-D",
      mother_id: "Gem-K",
    },
    {
      agent_id: "Child-Ext-1",
      alive: true,
      age_years: 10.0,
      cognition_provider: { External: { account_id: SECRET_CANARIES[4], state: "ActiveConnected" } },
      guardian_parent_ids: ["Gem-D"],
      birth_records: [
        {
          birth_id: "placed_Child-Ext-1_tick42",
          agent_id: "Child-Ext-1",
          father_id: "Gem-D",
          mother_id: "Gem-D",
        },
      ],
      credentials: { secret: SECRET_CANARIES[1] },
    },
    {
      agent_id: "Adult-Ext-1",
      alive: true,
      age_years: 25.0,
      cognition_provider: "External",
      api_key: SECRET_CANARIES[0],
    },
    {
      agent_id: "Grandchild-1",
      alive: true,
      age_years: 0.5,
      parent_ids: ["Native-Child-1", "OffIsland-Parent"],
    },
  ];

  const snapshotBefore = JSON.stringify(population);
  const forward = buildLineageTree(population);
  const reversed = buildLineageTree([...population].reverse());

  assert.equal(JSON.stringify(population), snapshotBefore, "input population must not be mutated");
  assert.deepEqual(forward, reversed, "lineage tree must be deterministic regardless of input order");
  assertNoSecrets(forward, "lineage tree");

  assert.deepEqual(forward.stats, {
    total: 7,
    founders: 2,
    native: 5,
    external: 2,
    offspring: 4,
    childAdmittedExternal: 1,
    siblingsLinked: 3,
  });

  const byId = new Map(forward.nodes.map((n) => [n.id, n]));
  assert.equal(byId.get("Gem-D").depth, 0);
  assert.equal(byId.get("Gem-D").role, "founder");
  assert.deepEqual(byId.get("Gem-D").childrenIds, [
    "Child-Ext-1",
    "Native-Child-1",
    "Native-Child-2",
  ]);
  assert.equal(byId.get("Adult-Ext-1").depth, 0);
  assert.equal(byId.get("Adult-Ext-1").role, "external-entrant");

  const childExt = byId.get("Child-Ext-1");
  assert.equal(childExt.depth, 1);
  assert.equal(childExt.role, "child-external");
  assert.equal(childExt.isChildAdmittedExternal, true);
  assert.equal(childExt.provider.label, "External");
  assert.deepEqual(childExt.parentIds, ["Gem-D"]);

  const grandchild = byId.get("Grandchild-1");
  assert.equal(grandchild.depth, 2);
  assert.deepEqual(grandchild.knownParentIds, ["Native-Child-1"]);
  assert.deepEqual(grandchild.unresolvedParentIds, ["OffIsland-Parent"]);

  assert.ok(
    forward.edges.some((e) => e.kind === "founder-pair" && e.from === "Gem-D" && e.to === "Gem-K"),
  );
  assert.ok(
    forward.edges.some(
      (e) => e.kind === "guardian-parent" && e.from === "Gem-D" && e.to === "Child-Ext-1",
    ),
  );
  assert.ok(
    forward.edges.some(
      (e) =>
        e.kind === "sibling" &&
        e.from === "Native-Child-1" &&
        e.to === "Native-Child-2" &&
        e.sharedParents.includes("Gem-D"),
    ),
  );
});

test("buildLineageTree handles empty, null, and cyclic inputs safely", () => {
  const empty = buildLineageTree([]);
  assert.equal(empty.nodes.length, 0);
  assert.equal(empty.stats.total, 0);
  assert.equal(buildLineageTree(null).nodes.length, 0);

  const cyclic = buildLineageTree([
    { agent_id: "A", parent_ids: ["B"] },
    { agent_id: "B", parent_ids: ["A"] },
  ]);
  assert.equal(cyclic.nodes.length, 2);
  for (const node of cyclic.nodes) {
    assert.ok(Number.isSafeInteger(node.depth) && node.depth >= 0);
  }

  const fromSections = extractPersonLineage({
    summary: { agent_id: "Child-Sec", name: "Child-Sec", age_years: 6, status: "alive" },
    sections: [
      {
        id: "family",
        fields: [
          { label: "Father", value: "Gem-D" },
          { label: "Mother", value: "Gem-K (dead)" },
          { label: "Children", value: "None" },
        ],
      },
      {
        id: "social",
        fields: [{ label: "Pair bond", value: "None" }],
      },
    ],
  });
  assert.deepEqual(fromSections.parentIds, ["Gem-D", "Gem-K"]);
  assert.equal(fromSections.pairBond, null);
});

test("formatIndustryInspectors formats all 7 sectors with graceful fallbacks and zero secret leakage", () => {
  const fullWorld = {
    clock: { tick: 120 },
    token: SECRET_CANARIES[0],
    credentials: { prompt: SECRET_CANARIES[2] },
    power: {
      fuel_stores: [["Diesel", 240.5]],
      generators: [[12, "Diesel", 0.32]],
      solar_rated_kw: 6.4,
      battery_charge_kwh: 18.2,
      battery_capacity_kwh: 24.0,
      hydro_lines: 1,
      loads: [{ name: "Water pump", kw: 0.75, in_use: true }],
      lights_on: 2,
      lights_kw: 0.04,
      vehicles: [{ name: "Fendt", fuel: "Diesel", litres: 80, tank_litres: 150 }],
    },
    industry: {
      chain: true,
      fields: [
        {
          analogue: "Taranaki",
          cell: [40, 50],
          remaining_oil_m3: 1000,
          remaining_gas_gj: 5000,
          produced_oil_m3: 120,
          produced_gas_gj: 400,
          leaked_kgc: 1.5,
        },
      ],
      products_t: [["Diesel", 12.5]],
      refined_m3: 95,
      atmos_ch4_kgc: 1.5,
      money: true,
      issued_cents: 500000,
      held_cents: 500000,
      money_closes: true,
      accounts: [{ kind: "person", name: "Gem-D", cents: 250000, secret: SECRET_CANARIES[1] }],
      loans: [],
      enterprises: [{ name: "Refinery", staff: 2, month_income_cents: 40000, month_costs_cents: 15000 }],
      payslips: [
        {
          person: "town-1",
          enterprise: "Gem Health",
          hours_worked: 8,
          hourly_cents: 3500,
          gross: 28000,
          paid: 25000,
          kiwisaver_paid: 840,
          owed: 0,
        },
      ],
    },
    town: {
      founded: true,
      cell: [12, 34],
      residents: 14,
      present: 11,
      enterprises: [
        {
          name: "Gem Health",
          staff: 2,
          unpaid_hours: 3.5,
          payslips: 4,
          workers: [{ person: "town-1", hourly_cents: 3500, hours_unpaid: 3.5, wages_owed_cents: 12250 }],
        },
      ],
    },
    food: {
      plant_food_kg: 180.5,
      meat_kg: 42.0,
      milk_kg: 12.5,
      vegetables_kg: 300,
      tank_capacity_kg: 10000,
      tank_stored_kg: 8450,
      food_shortfalls: 0,
      water_shortfalls: 0,
      foraging: ["Gem-D"],
      fetching_water: [],
    },
    timber: {
      standing_trees: 200000,
      ground: { count: 3, dry_kg: 90, water_kg: 30 },
      on_vehicles: { count: 0, dry_kg: 0, water_kg: 0 },
      stored: { count: 5, dry_kg: 210, water_kg: 20 },
      seasoned_wood_kg: 450,
    },
  };

  const formatted = formatIndustryInspectors(fullWorld);
  assertNoSecrets(formatted, "industry inspectors");

  for (const key of ["power", "petroleum", "town", "food", "timber", "payroll", "finance"]) {
    assert.equal(formatted[key].available, true, `${key} should be available`);
    assert.ok(formatted[key].summary.length > 0, `${key} should have summary`);
    assert.ok(formatted[key].metrics.length > 0, `${key} should have metrics`);
  }
  assert.match(formatted.power.summary, /18\.2 \/ 24 kWh/);
  assert.match(formatted.petroleum.summary, /1 producing field/);
  assert.match(formatted.town.summary, /cell 12, 34/);
  assert.match(formatted.food.summary, /180\.5 kg plant food/);
  assert.match(formatted.timber.summary, /200,000 standing trees/);
  assert.match(formatted.payroll.summary, /\$250\.00 paid/);
  assert.match(formatted.finance.summary, /books close/);

  const empty = formatIndustryInspectors(null);
  for (const key of ["power", "petroleum", "town", "food", "timber", "payroll", "finance"]) {
    assert.equal(empty[key].available, false);
    assert.equal(empty[key].status, "unavailable");
    assert.ok(empty[key].summary.length > 0);
  }

  const partial = formatIndustryInspectors({
    estate: { battery_charge_kwh: 5, battery_capacity_kwh: 10, fuel_litres: 50 },
    land: { trees: 1500 },
    stocks: { food_shortfalls: 1, water_shortfalls: 2 },
    industry: { chain: false, money: false },
    town: { founded: false },
  });
  assert.equal(partial.power.status, "summary");
  assert.equal(partial.timber.status, "summary");
  assert.equal(partial.food.status, "summary");
  assert.equal(partial.petroleum.status, "inactive");
  assert.equal(partial.finance.status, "inactive");
  assert.equal(partial.town.status, "inactive");
});

test("nothing used reads as zero, not as minus zero", () => {
  const { power } = formatIndustryInspectors({ power: { power: true, lights_on: 0, lights_kw: -0 } });
  assert.equal(power.metrics.find((m) => m.label === "Lights on").value, "0 (0 kW)");
});

test("dashboard modules obey strict read-only and no-markup-injection invariants", async () => {
  const lineageSrc = await readFile(new URL("../static/lineage-tree.mjs", import.meta.url), "utf8");
  const peopleSrc = await readFile(new URL("../static/people.js", import.meta.url), "utf8");
  const islandSrc = await readFile(new URL("../static/island.js", import.meta.url), "utf8");
  const peopleHtml = await readFile(new URL("../static/people.html", import.meta.url), "utf8");
  const islandHtml = await readFile(new URL("../static/island.html", import.meta.url), "utf8");

  for (const [name, src] of [
    ["lineage-tree.mjs", lineageSrc],
    ["people.js", peopleSrc],
    ["island.js", islandSrc],
  ]) {
    for (const banned of ["innerHTML", "outerHTML", "insertAdjacentHTML", "document.write"]) {
      assert.equal(src.includes(banned), false, `${name} must not use ${banned}`);
    }
  }

  for (const forbidden of ["fetch(", "POST", "PUT", "DELETE", "PATCH", "localStorage", "sessionStorage"]) {
    assert.equal(
      lineageSrc.includes(forbidden),
      false,
      `lineage-tree.mjs must stay pure and read-only (found ${forbidden})`,
    );
  }

  assert.ok(peopleHtml.includes('id="lineage-panel"'));
  assert.ok(peopleHtml.includes('id="lineage-tree"'));
  assert.ok(islandHtml.includes('id="inspectors-panel"'));
  assert.ok(islandHtml.includes('id="viewer-mode-banner"'));
  for (const [name, html] of [
    ["people.html", peopleHtml],
    ["island.html", islandHtml],
  ]) {
    for (const placeholder of ["Lorem ipsum", "TODO", "FIXME", "TBD", "Coming soon"]) {
      assert.equal(html.includes(placeholder), false, `${name} must not contain ${placeholder}`);
    }
  }
});
