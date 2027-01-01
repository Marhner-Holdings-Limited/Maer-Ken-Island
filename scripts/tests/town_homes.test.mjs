import test from "node:test";
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";

const source = await readFile(new URL("../../apps/island/static/app.js", import.meta.url), "utf8");
const { townHomeRows } = await import("data:text/javascript," + encodeURIComponent(source));

const dollars = (cents) => `$${(cents / 100).toFixed(2)}`;
const home = {
  label: "Town House 0", bedrooms: 2, tenant: "town-0-0", people: 3, owner: null, evicted: false,
  rent_cents_per_month: 260000, rent_owed_cents: 0, power_owed_cents: 0, water_owed_cents: 0, power_connected: true,
  school_owed_cents: 0, arrears_written_up: false, gas_kg: 0,
};

test("a home's bills are added up and its standing is said in words", () => {
  assert.deepEqual(townHomeRows([home], dollars), [
    ["Town House 0", "3", "2", "Let to town-0-0", "$2600.00", "$0.00", "On", "Paid up"],
  ]);
  const behind = { ...home, rent_owed_cents: 100, power_owed_cents: 50, water_owed_cents: 25, power_connected: false };
  assert.deepEqual(townHomeRows([behind], dollars)[0].slice(5), ["$1.75", "Cut off", "Behind"]);
  const written = { ...behind, arrears_written_up: true };
  assert.equal(townHomeRows([written], dollars)[0][7], "Overdue rent written up");
  assert.equal(townHomeRows([{ ...written, evicted: true }], dollars)[0][7], "Household put out");
});

test("an owner pays no rent", () => {
  const row = townHomeRows([{ ...home, owner: "town-0-1" }], dollars)[0];
  assert.deepEqual(row.slice(3, 5), ["Owned by town-0-1", "None"]);
});

test("a backend without homes gives no rows", () => {
  assert.deepEqual(townHomeRows(undefined, dollars), []);
});
