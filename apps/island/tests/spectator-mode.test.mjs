import test from "node:test";
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { isReadOnlyPublicViewer } from "../static/app.js";

test("isReadOnlyPublicViewer detects disabled writes and ?readonly=1 query flag", () => {
  assert.equal(isReadOnlyPublicViewer(null, ""), false);
  assert.equal(isReadOnlyPublicViewer({ writes_mode: "token" }, ""), false);
  assert.equal(isReadOnlyPublicViewer({ writes_mode: "loopback" }, ""), false);
  assert.equal(isReadOnlyPublicViewer({ writes_mode: "disabled" }, ""), true);
  assert.equal(isReadOnlyPublicViewer({ writes_mode: "token" }, "?readonly=1"), true);
  assert.equal(isReadOnlyPublicViewer(null, "?tab=power&readonly=1"), true);
});

test("all dashboard HTML pages include WCAG landmarks, skip links, and status live regions", async () => {
  for (const file of ["index.html", "people.html", "island.html", "creator.html"]) {
    const html = await readFile(new URL(`../static/${file}`, import.meta.url), "utf8");
    assert.match(html, /<a class="skip-link" href="#main">/, `${file} needs skip-link`);
    assert.match(html, /<nav class="site-nav" aria-label="Main">/, `${file} needs main nav`);
    assert.match(html, /<main id="main">/, `${file} needs main landmark`);
  }

  const indexHtml = await readFile(new URL("../static/index.html", import.meta.url), "utf8");
  const peopleHtml = await readFile(new URL("../static/people.html", import.meta.url), "utf8");
  const islandHtml = await readFile(new URL("../static/island.html", import.meta.url), "utf8");
  const creatorHtml = await readFile(new URL("../static/creator.html", import.meta.url), "utf8");
  assert.match(indexHtml, /id="viewer-mode-banner"[^>]*role="status"/);
  assert.match(peopleHtml, /id="viewer-mode-banner"[^>]*role="status"/);
  assert.match(islandHtml, /id="viewer-mode-banner"[^>]*role="status"/);
  assert.match(creatorHtml, /id="viewer-mode-banner"[^>]*role="status"/);
  assert.match(islandHtml, /id="inspectors-panel"/);
});

test("overview.js, island.js, and creator.js suppress mutation controls in read-only public spectator mode", async () => {
  const overviewJs = await readFile(new URL("../static/overview.js", import.meta.url), "utf8");
  const peopleJs = await readFile(new URL("../static/people.js", import.meta.url), "utf8");
  const islandJs = await readFile(new URL("../static/island.js", import.meta.url), "utf8");
  const creatorJs = await readFile(new URL("../static/creator.js", import.meta.url), "utf8");
  assert.match(overviewJs, /isReadOnlyPublicViewer/);
  assert.match(overviewJs, /worldControls\.hidden\s*=\s*readOnlyPublic/);
  assert.match(peopleJs, /isReadOnlyPublicViewer/);
  assert.match(islandJs, /isReadOnlyPublicViewer/);
  assert.match(islandJs, /intervenePanel\.hidden\s*=\s*readOnlyPublic/);
  assert.match(creatorJs, /isReadOnlyPublicViewer/);
  assert.match(creatorJs, /lockForm\(/);
});
