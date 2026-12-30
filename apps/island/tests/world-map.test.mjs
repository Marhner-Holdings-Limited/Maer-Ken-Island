import test from "node:test";
import assert from "node:assert/strict";
import {
  clampMapView,
  findNearestPersonAtScreen,
  fireMarks,
  metresToScreen,
  personMarkerStyle,
  personWorldPosition,
  screenToMetres,
} from "../static/world-map.mjs";

test("metresToScreen and screenToMetres round-trip accurately", () => {
  const view = { cx: 1200, cy: 960, mpp: 10, ready: true };
  const [sx, sy] = metresToScreen(view, 800, 600, 1500, 1100);
  const [mx, my] = screenToMetres(view, 800, 600, sx, sy);
  assert.ok(Math.abs(mx - 1500) < 1e-9);
  assert.ok(Math.abs(my - 1100) < 1e-9);
});

test("clampMapView bounds zoom and pan within island domain", () => {
  const ground = { widthM: 100_000, heightM: 80_000, cellM: 2000 };
  const clamped = clampMapView({ cx: -50, cy: 999_999, mpp: 10_000, ready: true }, ground, 1000, 800);
  assert.equal(clamped.cx, 0);
  assert.equal(clamped.cy, 80_000);
  assert.equal(clamped.mpp, 100);
});

test("personWorldPosition prefers metre coordinates and falls back to medium cell centre", () => {
  assert.deepEqual(personWorldPosition({ position_m: [100, 200], cell: [1, 2] }, 2000), [100, 200]);
  assert.deepEqual(personWorldPosition({ position_m: null, cell: [3, 4] }, 2000), [9000, 7000]);
  assert.equal(personWorldPosition({ position_m: null, cell: null }, 2000), null);
});

test("personMarkerStyle distinguishes Native vs External and selected inhabitants", () => {
  const nativeAwake = personMarkerStyle(
    { agent_id: "Gem-D", alive: true, asleep: false, cognition_provider: "Native" },
    "Gem-D",
  );
  const externalAwake = personMarkerStyle(
    { agent_id: "Ext-1", alive: true, asleep: false, cognition_provider: "External" },
    "Gem-D",
  );
  assert.notEqual(nativeAwake.fill, externalAwake.fill);
  assert.equal(nativeAwake.ring, "#ffffff");
  assert.equal(externalAwake.ring, null);
});

test("findNearestPersonAtScreen locates a clicked inhabitant within hit radius", () => {
  const ground = { cellM: 2000 };
  const view = { cx: 5000, cy: 5000, mpp: 10, ready: true };
  const people = [
    { agent_id: "Gem-D", alive: true, position_m: [5000, 5000] },
    { agent_id: "Gem-K", alive: true, position_m: [7000, 5000] },
  ];
  const [sx, sy] = metresToScreen(view, 800, 600, 5004, 5003);
  const found = findNearestPersonAtScreen(people, ground, view, 800, 600, sx, sy, 12);
  assert.equal(found?.agent_id, "Gem-D");
  assert.equal(findNearestPersonAtScreen(people, ground, view, 800, 600, 10, 10, 12), null);
});

test("a wildfire is drawn on its cell, to scale but never too small to see", () => {
  const ground = { cellM: 2000 };
  const view = { cx: 9000, cy: 7000, mpp: 100, ready: true };
  const fires = [
    { cell: [3, 4], burnt_km2: 0.001 },
    { cell: [3, 5], burnt_km2: 100 },
    { cell: null, burnt_km2: 1 },
  ];
  const [small, big, ...rest] = fireMarks(fires, ground, view, 800, 600);
  assert.equal(rest.length, 0);
  assert.deepEqual([small.x, small.y, small.radius], [400, 300, 6]);
  assert.equal(big.x, 420);
  assert.ok(Math.abs(Math.PI * (big.radius * view.mpp) ** 2 - 100e6) < 1);
  assert.deepEqual(fireMarks(undefined, ground, view, 800, 600), []);
});
