import test from "node:test";
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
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
} from "../static/god-controls.mjs";

test("buildInterventionPayload builds all supported interventions and validates inputs", () => {
  const place = { latitude: -41.3, longitude: 174.8 };

  const tempParam = getClimateParameter("Temperature");
  assert.equal(tempParam.defaultValue, 288);
  assert.match(tempParam.label, /K/);

  const temp = buildInterventionPayload({
    action: "ModifyClimate",
    place,
    climateParameter: "Temperature",
    wholeIsland: false,
    amount: 288,
    radiusKm: 10,
  });
  assert.equal(temp.ok, true);
  assert.deepEqual(temp.body, {
    ModifyClimate: {
      parameter: "Temperature",
      value: 288,
      region: { center: { latitude: -41.3, longitude: 174.8, altitude: null }, radius_km: 10 },
    },
  });

  const negTemp = buildInterventionPayload({
    action: "ModifyClimate",
    place,
    climateParameter: "Temperature",
    wholeIsland: true,
    amount: -5,
  });
  assert.equal(negTemp.ok, false);

  const wholeWind = buildInterventionPayload({
    action: "ModifyClimate",
    place: null,
    climateParameter: "WindSpeed",
    wholeIsland: true,
    amount: 12,
  });
  assert.equal(wholeWind.ok, true);
  assert.deepEqual(wholeWind.body, {
    ModifyClimate: {
      parameter: "WindSpeed",
      value: 12,
      region: null,
    },
  });

  const water = buildInterventionPayload({
    action: "InjectResource",
    place,
    amount: 500,
  });
  assert.equal(water.ok, true);
  assert.equal(water.body.InjectResource.resource_type, "Water");

  const biomass = buildInterventionPayload({
    action: "InjectBiomass",
    place,
    amount: 1000,
    radiusKm: 4,
  });
  assert.equal(biomass.ok, true);
  assert.equal(biomass.body.InjectBiomass.biomass_type, "Producers");

  const structure = buildInterventionPayload({
    action: "ConstructStructure",
    place,
    structure: "Workshop",
  });
  assert.equal(structure.ok, true);
  assert.equal(structure.body.ConstructStructure.structure, "Workshop");

  const remove = buildInterventionPayload({
    action: "RemoveHuman",
    humanId: "HUM-000003",
  });
  assert.equal(remove.ok, true);
  assert.deepEqual(remove.body, { RemoveHuman: { human_id: "HUM-000003" } });

  const missingPlace = buildInterventionPayload({
    action: "ConstructStructure",
    place: null,
    structure: "Storage",
  });
  assert.equal(missingPlace.ok, false);
});

test("buildAdminPayload names the business and refuses none", () => {
  assert.deepEqual(buildAdminPayload({ enterprise: " Gem Health " }), {
    ok: true,
    body: { enterprise: "Gem Health" },
  });
  assert.equal(buildAdminPayload({ enterprise: " " }).ok, false);
});

test("buildFundingPayload sends whole cents and refuses what cannot be paid", () => {
  assert.deepEqual(buildFundingPayload({ enterprise: " Gem Health ", dollars: "1234.56" }), {
    ok: true,
    body: { enterprise: "Gem Health", cents: 123456 },
  });
  for (const dollars of ["", "0", "-5", "abc", "0.001"]) {
    assert.equal(buildFundingPayload({ enterprise: "Gem Health", dollars }).ok, false, dollars);
  }
  assert.equal(buildFundingPayload({ enterprise: " ", dollars: "5" }).ok, false);
});

test("buildFisheryPayload and buildModerationPayload enforce domain rules", () => {
  assert.equal(buildFisheryPayload({ resilience: "Medium", carryingCapacityT: 2500 }).ok, true);
  assert.equal(buildFisheryPayload({ resilience: "Medium", carryingCapacityT: -10 }).ok, false);

  const mod = buildModerationPayload({
    accountId: "acct_alpha",
    operatorId: "owner-1",
    reason: "Maintenance detach",
    revoke: false,
    nowMs: 12345,
  });
  assert.equal(mod.ok, true);
  assert.deepEqual(mod.body, {
    audit_id: "god-12345-acct_alpha",
    operator_id: "owner-1",
    account_id: "acct_alpha",
    reason: "Maintenance detach",
    revoke: false,
  });
  assert.equal(
    buildModerationPayload({ accountId: "bad id", operatorId: "owner", reason: "x", revoke: false }).ok,
    false,
  );
});

test("buildAdmitEmbodimentPayload and buildQuickSpawnPayload enforce age and canonical shapes", () => {
  const underage = buildAdmitEmbodimentPayload({
    accountId: "acct_1",
    providerKind: "openai.gpt",
    name: "Young Agent",
    biologicalSex: "Female",
    ageYears: 16,
    spaceId: 2,
  });
  assert.equal(underage.ok, false);

  const validAdmit = buildAdmitEmbodimentPayload({
    accountId: "acct_1",
    providerKind: "openai.gpt",
    name: "Aria Vance",
    biologicalSex: "Female",
    ageYears: 24,
    placementMode: "estate",
    spaceId: 2,
  });
  assert.equal(validAdmit.ok, true);
  assert.deepEqual(validAdmit.body.human.location, { EstateSpace: 2 });
  assert.equal(validAdmit.body.human.biological_sex, "Female");

  const validSpawn = buildQuickSpawnPayload({
    name: "Hine Moana",
    biologicalSex: "female",
    ageYears: 20,
    heightCm: 168,
    placementMode: "cell",
    row: 12,
    col: 34,
  });
  assert.equal(validSpawn.ok, true);
  assert.equal(validSpawn.body.row, 12);
  assert.equal(validSpawn.body.col, 34);
  assert.equal(validSpawn.body.biological_sex, "female");
});

test("formatCommandOutcome handles all server outcome variants", () => {
  assert.equal(formatCommandOutcome({ state: "intervened", summary: "ok", tick: 5 }).severity, "is-ok");
  assert.equal(formatCommandOutcome({ state: "refused", problems: ["No"] }).severity, "is-warn");
  assert.equal(formatCommandOutcome({ state: "unknown" }).severity, "is-error");
});

test("god.html satisfies WCAG landmarks and strict CSP (no inline scripts or styles)", async () => {
  const html = await readFile(new URL("../static/god.html", import.meta.url), "utf8");
  const js = await readFile(new URL("../static/god.js", import.meta.url), "utf8");
  assert.match(html, /<a class="skip-link" href="#main">/);
  assert.match(html, /<nav class="site-nav" aria-label="Main">/);
  assert.match(html, /<main id="main">/);
  assert.match(html, /id="viewer-mode-banner"[^>]*role="status"/);
  assert.match(html, /id="god-intervene-form"/);
  assert.match(html, /id="embodiments-list"/);
  assert.match(html, /id="quick-spawn-form"/);
  assert.match(html, /<dialog id="god-confirm-dialog"/);
  assert.doesNotMatch(html, /<dialog[^>]*\b(?:role="dialog"|aria-modal)/i);
  assert.doesNotMatch(html, /`POST \/api\/world\/fishery`/);
  assert.match(html, /<code>POST \/api\/world\/fishery<\/code>/);
  assert.match(html, /tabindex="0"/);
  assert.doesNotMatch(html, /\sstyle=/i);
  assert.doesNotMatch(html, /<script(?![^>]*\bsrc=)/i);

  for (const broken of ["formatIndustryInspectors", "tree.counts", "gen.generation", "statusTone"]) {
    assert.ok(!js.includes(broken), `god.js must not contain broken reference ${broken}`);
  }
});
