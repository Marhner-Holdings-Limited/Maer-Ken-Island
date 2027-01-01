// Pure read-only helpers for provider badges, family/lineage trees, and
// Phase 4b/5 industry & town inspectors.
//
// Strictly read-only: consumes IslandProjection / API JSON snapshots without
// mutating inputs, performing network writes, or exposing credentials, tokens,
// account identifiers, or provider prompts.
"use strict";

const NATIVE_BADGE = Object.freeze({
  label: "Native",
  cssClass: "chip badge-provider is-native",
  ariaLabel: "Cognition provider: Native autonomous inhabitant",
});

const EXTERNAL_BADGE = Object.freeze({
  label: "External",
  cssClass: "chip badge-provider is-external",
  ariaLabel: "Cognition provider: External AI-controlled inhabitant",
});

const SAFE_ID_CONTROL_RE = /[\u0000-\u001f\u007f-\u009f\p{Cf}]/u;

function compareIds(a, b) {
  if (a === b) return 0;
  return a < b ? -1 : 1;
}

function cleanId(value) {
  if (typeof value !== "string") return "";
  const trimmed = value.trim();
  if (!trimmed || SAFE_ID_CONTROL_RE.test(trimmed)) return "";
  return trimmed;
}

function cleanPositiveFinite(value) {
  return typeof value === "number" && Number.isFinite(value) && value >= 0 ? value : null;
}

function finiteNumber(value) {
  return typeof value === "number" && Number.isFinite(value) ? value : null;
}

function isPlainObject(value) {
  return Boolean(value) && typeof value === "object" && !Array.isArray(value);
}

function classifyProviderMarker(marker) {
  if (typeof marker === "string") {
    const norm = marker.trim().toLowerCase();
    if (norm === "external") return "External";
    if (norm === "native") return "Native";
    return null;
  }
  if (isPlainObject(marker)) {
    if (Object.prototype.hasOwnProperty.call(marker, "External")) return "External";
    if (Object.prototype.hasOwnProperty.call(marker, "Native")) return "Native";
    for (const key of ["kind", "type", "provider", "label"]) {
      if (typeof marker[key] === "string") {
        const inner = classifyProviderMarker(marker[key]);
        if (inner) return inner;
      }
    }
  }
  return null;
}

function classifyEmbodimentObject(embodiment) {
  if (!isPlainObject(embodiment)) return null;
  const direct = classifyProviderMarker(embodiment);
  if (direct) return direct;
  if (
    embodiment.state !== undefined ||
    embodiment.admitted_tick !== undefined ||
    embodiment.fallback_policy !== undefined ||
    embodiment.active === true
  ) {
    return "External";
  }
  return null;
}

function providerFromSections(sections) {
  if (!Array.isArray(sections)) return null;
  for (const section of sections) {
    if (!isPlainObject(section) || !Array.isArray(section.fields)) continue;
    for (const field of section.fields) {
      if (!isPlainObject(field) || typeof field.label !== "string") continue;
      const label = field.label.trim().toLowerCase();
      if (label === "provider" || label === "cognition provider" || label === "cognition") {
        if (typeof field.value === "string") {
          const val = field.value.trim().toLowerCase();
          if (val.startsWith("external")) return "External";
          if (val.startsWith("native")) return "Native";
        }
      }
    }
  }
  return null;
}

/**
 * Derive a non-sensitive provider badge descriptor for a person projection.
 * Never surfaces credentials, tokens, account IDs, or prompts.
 */
export function providerBadgeInfo(person) {
  if (!isPlainObject(person)) return { ...NATIVE_BADGE };

  const candidates = [
    person.cognition_provider,
    person.summary?.cognition_provider,
    person.human?.cognition_provider,
    person.provider,
    person.summary?.provider,
    person.human?.provider,
  ];
  for (const candidate of candidates) {
    const kind = classifyProviderMarker(candidate);
    if (kind === "External") return { ...EXTERNAL_BADGE };
    if (kind === "Native") return { ...NATIVE_BADGE };
  }

  if (
    person.is_external === true ||
    person.external === true ||
    person.summary?.is_external === true ||
    person.human?.is_external === true
  ) {
    return { ...EXTERNAL_BADGE };
  }

  for (const emb of [person.embodiment, person.summary?.embodiment, person.human?.embodiment]) {
    const kind = classifyEmbodimentObject(emb);
    if (kind === "External") return { ...EXTERNAL_BADGE };
    if (kind === "Native") return { ...NATIVE_BADGE };
  }

  const fromSections = providerFromSections(person.sections);
  if (fromSections === "External") return { ...EXTERNAL_BADGE };

  return { ...NATIVE_BADGE };
}

function parseParentLabel(raw) {
  if (typeof raw !== "string") return "";
  const trimmed = raw.trim();
  if (!trimmed || /^none\b/i.test(trimmed)) return "";
  const cleaned = trimmed
    .replace(/\s*\((?:dead|dormant|no record on the island|off-island)\)\s*$/i, "")
    .trim();
  return cleanId(cleaned);
}

function parseChildrenLabel(raw) {
  if (typeof raw !== "string") return [];
  const trimmed = raw.trim();
  if (!trimmed || /^none$/i.test(trimmed)) return [];
  return trimmed
    .split(",")
    .map((part) => parseParentLabel(part))
    .filter(Boolean);
}

function pushUniqueId(list, seen, candidate, selfId) {
  const id = cleanId(candidate);
  if (!id || id === selfId || seen.has(id)) return;
  seen.add(id);
  list.push(id);
}

function collectParentArray(value, list, seen, selfId) {
  if (Array.isArray(value)) {
    for (const entry of value) {
      if (typeof entry === "string") pushUniqueId(list, seen, entry, selfId);
      else if (isPlainObject(entry)) {
        pushUniqueId(list, seen, entry.agent_id ?? entry.id, selfId);
      }
    }
  } else if (isPlainObject(value)) {
    pushUniqueId(list, seen, value.father_id ?? value.father, selfId);
    pushUniqueId(list, seen, value.mother_id ?? value.mother, selfId);
  }
}

function readBirthRecords(person) {
  const sources = [
    person?.birth_records,
    person?.profile?.canonical_schema?.reproductive_systems?.genetics_system?.birth_records,
    person?.human?.profile?.canonical_schema?.reproductive_systems?.genetics_system?.birth_records,
  ];
  for (const src of sources) {
    if (Array.isArray(src) && src.length > 0) return src;
  }
  return [];
}

function readStatus(person) {
  if (typeof person?.alive === "boolean") {
    return person.alive ? "Alive" : "Dead";
  }
  const raw = person?.status ?? person?.summary?.status ?? person?.profile?.status ?? person?.human?.profile?.status;
  if (typeof raw === "string") {
    const lower = raw.trim().toLowerCase();
    if (lower === "alive") return "Alive";
    if (lower === "dead") return "Dead";
    if (lower === "dormant") return "Dormant";
  }
  return "Unknown";
}

/**
 * Extract safe, non-sensitive lineage metadata from any person projection shape
 * (`Person`, `HumanSummary`, `HumanBeing`, or `{ summary, human, sections }`).
 */
export function extractPersonLineage(person) {
  if (!isPlainObject(person)) return null;

  const id = cleanId(
    person.agent_id ??
      person.summary?.agent_id ??
      person.profile?.core_identity?.agent_id ??
      person.human?.profile?.core_identity?.agent_id ??
      person.id ??
      person.name,
  );
  if (!id) return null;

  const name =
    cleanId(person.name ?? person.summary?.name ?? person.human?.profile?.core_identity?.name) || id;
  const ageYears = cleanPositiveFinite(
    person.age_years ??
      person.summary?.age_years ??
      person.development?.age_years ??
      person.human?.development?.age_years,
  );
  const status = readStatus(person);
  const alive = typeof person.alive === "boolean" ? person.alive : status === "Alive";
  const provider = providerBadgeInfo(person);

  const parentIds = [];
  const parentSeen = new Set();
  const guardianParentIds = [];
  const guardianSeen = new Set();

  for (const guardianSource of [
    person.guardian_parent_ids,
    person.lineage?.guardian_parent_ids,
    person.minor_parent_placement?.parent_ids,
    person.summary?.guardian_parent_ids,
    person.human?.guardian_parent_ids,
  ]) {
    collectParentArray(guardianSource, guardianParentIds, guardianSeen, id);
    collectParentArray(guardianSource, parentIds, parentSeen, id);
  }

  for (const parentSource of [
    person.parent_ids,
    person.parents,
    person.lineage?.parent_ids,
    person.lineage?.parents,
    person.summary?.parent_ids,
    person.human?.parent_ids,
  ]) {
    collectParentArray(parentSource, parentIds, parentSeen, id);
  }

  for (const single of [
    person.father_id,
    person.mother_id,
    person.lineage?.father_id,
    person.lineage?.mother_id,
    person.summary?.father_id,
    person.summary?.mother_id,
  ]) {
    pushUniqueId(parentIds, parentSeen, single, id);
  }

  const birthRecords = readBirthRecords(person);
  let hasPlacedBirthRecord = false;
  for (let i = birthRecords.length - 1; i >= 0; i -= 1) {
    const rec = birthRecords[i];
    if (!isPlainObject(rec)) continue;
    const recAgent = cleanId(rec.agent_id);
    if (recAgent && recAgent !== id) continue;
    if (typeof rec.birth_id === "string" && rec.birth_id.startsWith("placed_")) {
      hasPlacedBirthRecord = true;
    }
    pushUniqueId(parentIds, parentSeen, rec.father_id, id);
    pushUniqueId(parentIds, parentSeen, rec.mother_id, id);
    break;
  }

  const explicitChildrenIds = [];
  const childSeen = new Set();
  for (const childSrc of [person.children_ids, person.children, person.lineage?.children_ids]) {
    collectParentArray(childSrc, explicitChildrenIds, childSeen, id);
  }

  let sectionPairBond = null;
  if (Array.isArray(person.sections)) {
    for (const section of person.sections) {
      if (!isPlainObject(section) || !Array.isArray(section.fields)) continue;
      if (section.id === "family") {
        for (const field of section.fields) {
          if (!isPlainObject(field)) continue;
          if (field.label === "Father" || field.label === "Mother") {
            pushUniqueId(parentIds, parentSeen, parseParentLabel(field.value), id);
          } else if (field.label === "Children") {
            for (const childId of parseChildrenLabel(field.value)) {
              pushUniqueId(explicitChildrenIds, childSeen, childId, id);
            }
          }
        }
      } else if (section.id === "social") {
        for (const field of section.fields) {
          if (isPlainObject(field) && field.label === "Pair bond" && typeof field.value === "string") {
            const parsed = parseParentLabel(field.value);
            if (parsed && parsed !== id) sectionPairBond = parsed;
          }
        }
      }
    }
  }

  const rawPairBond = cleanId(person.pair_bond ?? person.human?.pair_bond ?? person.lineage?.pair_bond);
  const pairBond = rawPairBond && rawPairBond !== id ? rawPairBond : sectionPairBond;

  const rawGen =
    person.generation ??
    person.profile?.core_identity?.generation ??
    person.human?.profile?.core_identity?.generation;
  const isFirstGen = rawGen === "First" || rawGen === 1;
  const isFounder =
    parentIds.length === 0 &&
    (id === "Gem-D" ||
      id === "Gem-K" ||
      person.is_founder === true ||
      person.founder === true ||
      person.role === "founder" ||
      (isFirstGen && provider.label === "Native"));

  const isChildAdmittedExternal =
    provider.label === "External" &&
    (guardianParentIds.length > 0 || hasPlacedBirthRecord || parentIds.length > 0);

  return {
    id,
    name,
    ageYears,
    status,
    alive,
    provider,
    parentIds,
    guardianParentIds,
    explicitChildrenIds,
    pairBond,
    isFounder,
    isChildAdmittedExternal,
  };
}

/**
 * Build a deterministic parent-child / founder / sibling lineage graph from a
 * roster or array of person projections.
 */
export function buildLineageTree(people) {
  if (!Array.isArray(people) || people.length === 0) {
    return {
      nodes: [],
      edges: [],
      roots: [],
      generations: [],
      stats: {
        total: 0,
        founders: 0,
        native: 0,
        external: 0,
        offspring: 0,
        childAdmittedExternal: 0,
        siblingsLinked: 0,
      },
    };
  }

  const extractedMap = new Map();
  for (const person of people) {
    const info = extractPersonLineage(person);
    if (!info) continue;
    const prev = extractedMap.get(info.id);
    if (!prev) {
      extractedMap.set(info.id, info);
      continue;
    }
    const mergedParents = [...prev.parentIds];
    const pSet = new Set(mergedParents);
    for (const pid of info.parentIds) {
      if (!pSet.has(pid) && pid !== info.id) {
        pSet.add(pid);
        mergedParents.push(pid);
      }
    }
    const mergedGuardians = [...prev.guardianParentIds];
    const gSet = new Set(mergedGuardians);
    for (const gid of info.guardianParentIds) {
      if (!gSet.has(gid) && gid !== info.id) {
        gSet.add(gid);
        mergedGuardians.push(gid);
      }
    }
    const mergedChildren = [...prev.explicitChildrenIds];
    const cSet = new Set(mergedChildren);
    for (const cid of info.explicitChildrenIds) {
      if (!cSet.has(cid) && cid !== info.id) {
        cSet.add(cid);
        mergedChildren.push(cid);
      }
    }
    const provider =
      info.provider.label === "External" || prev.provider.label === "External"
        ? { ...EXTERNAL_BADGE }
        : { ...NATIVE_BADGE };
    extractedMap.set(info.id, {
      id: info.id,
      name: info.name !== info.id ? info.name : prev.name,
      ageYears: info.ageYears ?? prev.ageYears,
      status: info.status !== "Unknown" ? info.status : prev.status,
      alive: info.status !== "Unknown" ? info.alive : prev.alive,
      provider,
      parentIds: mergedParents,
      guardianParentIds: mergedGuardians,
      explicitChildrenIds: mergedChildren,
      pairBond: info.pairBond || prev.pairBond,
      isFounder: (info.isFounder || prev.isFounder) && mergedParents.length === 0,
      isChildAdmittedExternal:
        provider.label === "External" &&
        (info.isChildAdmittedExternal ||
          prev.isChildAdmittedExternal ||
          mergedGuardians.length > 0 ||
          mergedParents.length > 0),
    });
  }

  // Reconcile explicit parent->children lists into child->parentIds deterministically.
  const sortedIds = [...extractedMap.keys()].sort(compareIds);
  for (const parentId of sortedIds) {
    const parentInfo = extractedMap.get(parentId);
    for (const childId of parentInfo.explicitChildrenIds) {
      const childInfo = extractedMap.get(childId);
      if (childInfo && !childInfo.parentIds.includes(parentId)) {
        childInfo.parentIds.push(parentId);
        childInfo.isFounder = false;
        if (childInfo.provider.label === "External") {
          childInfo.isChildAdmittedExternal = true;
        }
      }
    }
  }

  // Build adjacency maps.
  const knownParentsById = new Map();
  const unresolvedParentsById = new Map();
  const childrenById = new Map();
  for (const id of sortedIds) {
    childrenById.set(id, []);
  }

  for (const id of sortedIds) {
    const info = extractedMap.get(id);
    const known = [];
    const unresolved = [];
    for (const pid of info.parentIds) {
      if (extractedMap.has(pid)) {
        known.push(pid);
        childrenById.get(pid).push(id);
      } else {
        unresolved.push(pid);
      }
    }
    known.sort(compareIds);
    unresolved.sort(compareIds);
    knownParentsById.set(id, known);
    unresolvedParentsById.set(id, unresolved);
  }

  for (const children of childrenById.values()) {
    children.sort(compareIds);
  }

  // Cycle-safe generation depth computation.
  const depthById = new Map();
  function computeDepth(id, visiting) {
    if (depthById.has(id)) return depthById.get(id);
    if (visiting.has(id)) return 0;
    visiting.add(id);
    const parents = knownParentsById.get(id) || [];
    let maxParentDepth = -1;
    for (const pid of parents) {
      const d = computeDepth(pid, visiting);
      if (d > maxParentDepth) maxParentDepth = d;
    }
    visiting.delete(id);
    const depth = maxParentDepth + 1;
    depthById.set(id, depth);
    return depth;
  }
  for (const id of sortedIds) {
    computeDepth(id, new Set());
  }

  // Sibling links (shared parentId across all recorded parents).
  const siblingsById = new Map(sortedIds.map((id) => [id, new Set()]));
  const edges = [];

  for (const id of sortedIds) {
    const info = extractedMap.get(id);
    for (const pid of knownParentsById.get(id)) {
      edges.push({
        from: pid,
        to: id,
        kind: info.isChildAdmittedExternal ? "guardian-parent" : "parent-child",
      });
    }
  }

  let siblingsLinked = 0;
  for (let i = 0; i < sortedIds.length; i += 1) {
    const aId = sortedIds[i];
    const aParents = extractedMap.get(aId).parentIds;
    if (aParents.length === 0) continue;
    const aSet = new Set(aParents);
    for (let j = i + 1; j < sortedIds.length; j += 1) {
      const bId = sortedIds[j];
      const bParents = extractedMap.get(bId).parentIds;
      const sharedParents = bParents.filter((pid) => aSet.has(pid)).sort(compareIds);
      if (sharedParents.length > 0) {
        siblingsById.get(aId).add(bId);
        siblingsById.get(bId).add(aId);
        edges.push({
          from: aId,
          to: bId,
          kind: "sibling",
          sharedParents,
        });
        siblingsLinked += 1;
      }
    }
  }

  // Founder & pair-bond edges (deduplicated).
  const pairSeen = new Set();
  if (extractedMap.has("Gem-D") && extractedMap.has("Gem-K")) {
    pairSeen.add("Gem-D\u0000Gem-K");
    edges.push({ from: "Gem-D", to: "Gem-K", kind: "founder-pair" });
  }
  for (const id of sortedIds) {
    const partner = extractedMap.get(id).pairBond;
    if (!partner || !extractedMap.has(partner)) continue;
    const [first, second] = compareIds(id, partner) < 0 ? [id, partner] : [partner, id];
    const key = `${first}\u0000${second}`;
    if (!pairSeen.has(key)) {
      pairSeen.add(key);
      edges.push({ from: first, to: second, kind: "pair-bond" });
    }
  }

  edges.sort(
    (a, b) =>
      compareIds(a.kind, b.kind) || compareIds(a.from, b.from) || compareIds(a.to, b.to),
  );

  const nodes = sortedIds.map((id) => {
    const info = extractedMap.get(id);
    const parentIds = [...knownParentsById.get(id), ...unresolvedParentsById.get(id)];
    const role = info.isFounder
      ? "founder"
      : info.isChildAdmittedExternal
        ? "child-external"
        : parentIds.length > 0
          ? "offspring"
          : info.provider.label === "External"
            ? "external-entrant"
            : "settler";
    return {
      id: info.id,
      name: info.name,
      ageYears: info.ageYears,
      alive: info.alive,
      status: info.status,
      role,
      provider: info.provider,
      isFounder: info.isFounder,
      isChildAdmittedExternal: info.isChildAdmittedExternal,
      depth: depthById.get(id) ?? 0,
      parentIds,
      knownParentIds: knownParentsById.get(id),
      unresolvedParentIds: unresolvedParentsById.get(id),
      childrenIds: childrenById.get(id),
      siblingIds: [...siblingsById.get(id)].sort(compareIds),
      pairBond: info.pairBond,
    };
  });

  nodes.sort(
    (a, b) =>
      a.depth - b.depth ||
      (a.isFounder === b.isFounder ? 0 : a.isFounder ? -1 : 1) ||
      compareIds(a.id, b.id),
  );

  const genMap = new Map();
  for (const node of nodes) {
    if (!genMap.has(node.depth)) genMap.set(node.depth, []);
    genMap.get(node.depth).push(node);
  }
  const generations = [...genMap.entries()]
    .sort((a, b) => a[0] - b[0])
    .map(([depth, genNodes]) => ({
      depth,
      label: depth === 0 ? "Founders & first-generation entrants" : `Generation ${depth + 1}`,
      nodes: genNodes,
    }));

  const roots = nodes.filter((n) => n.depth === 0).map((n) => n.id);
  const stats = {
    total: nodes.length,
    founders: nodes.filter((n) => n.isFounder).length,
    native: nodes.filter((n) => n.provider.label === "Native").length,
    external: nodes.filter((n) => n.provider.label === "External").length,
    offspring: nodes.filter((n) => n.parentIds.length > 0).length,
    childAdmittedExternal: nodes.filter((n) => n.isChildAdmittedExternal).length,
    siblingsLinked,
  };

  return { nodes, edges, roots, generations, stats };
}

function formatQty(value, digits = null) {
  const n = finiteNumber(value);
  if (n === null) return "—";
  const maxDigits = digits !== null ? digits : n < 10 ? 2 : 0;
  // "negative" leaves the sign off a zero, such as the sum of no lights.
  return n.toLocaleString("en-US", { maximumFractionDigits: maxDigits, signDisplay: "negative" });
}

function formatDollars(cents) {
  const n = finiteNumber(cents);
  if (n === null) return "—";
  const whole = Math.trunc(n);
  const sign = whole < 0 ? "-" : "";
  const abs = Math.abs(whole);
  const dollars = Math.floor(abs / 100).toLocaleString("en-US");
  const rem = String(abs % 100).padStart(2, "0");
  return `${sign}$${dollars}.${rem}`;
}

function unwrapSection(world, key) {
  if (!isPlainObject(world)) return null;
  const candidate = world[key];
  if (!isPlainObject(candidate)) return null;
  if (isPlainObject(candidate[key])) return candidate[key];
  return candidate;
}

/**
 * Extract clean read-only inspector summaries for Power, Petroleum, Town, Food,
 * Timber, Payroll, and Finance from an `IslandProjection` / world snapshot
 * with graceful fallbacks when fields are absent.
 */
export function formatIndustryInspectors(world) {
  const safeWorld = isPlainObject(world) ? world : {};
  const industry = unwrapSection(safeWorld, "industry");
  const power = unwrapSection(safeWorld, "power");
  const town = unwrapSection(safeWorld, "town");
  const food = unwrapSection(safeWorld, "food");
  const timber = unwrapSection(safeWorld, "timber");
  const estate = isPlainObject(safeWorld.estate) ? safeWorld.estate : null;
  const land = isPlainObject(safeWorld.land) ? safeWorld.land : null;
  const stocks = isPlainObject(safeWorld.stocks) ? safeWorld.stocks : null;

  // 1. Power
  let powerInspector;
  if (power) {
    const fuelStores = Array.isArray(power.fuel_stores) ? power.fuel_stores : [];
    const totalFuelL = fuelStores.reduce((sum, entry) => {
      const litres = Array.isArray(entry) ? finiteNumber(entry[1]) : finiteNumber(entry?.litres);
      return sum + (litres ?? 0);
    }, 0);
    const generators = Array.isArray(power.generators) ? power.generators : [];
    const loads = Array.isArray(power.loads) ? power.loads : [];
    const activeLoads = loads.filter((l) => l && l.in_use === true).length;
    const vehicles = Array.isArray(power.vehicles) ? power.vehicles : [];
    const charge = finiteNumber(power.battery_charge_kwh);
    const cap = finiteNumber(power.battery_capacity_kwh);
    const solar = finiteNumber(power.solar_rated_kw);
    const lightsOn = finiteNumber(power.lights_on) ?? 0;
    const lightsKw = finiteNumber(power.lights_kw) ?? 0;
    const hydro = finiteNumber(power.hydro_lines) ?? 0;
    powerInspector = {
      id: "power",
      title: "Power",
      available: true,
      status: "active",
      summary:
        `Batteries ${formatQty(charge, 1)} / ${formatQty(cap, 1)} kWh, ` +
        `${formatQty(solar, 1)} kW solar, ${formatQty(totalFuelL, 1)} L fuel in store, ` +
        `${activeLoads} active load${activeLoads === 1 ? "" : "s"}.`,
      metrics: [
        { label: "Battery", value: `${formatQty(charge, 1)} / ${formatQty(cap, 1)} kWh` },
        { label: "Solar rated", value: `${formatQty(solar, 1)} kW` },
        { label: "Fuel in store", value: `${formatQty(totalFuelL, 1)} L` },
        { label: "Generators", value: String(generators.length) },
        { label: "Hydro lines", value: String(hydro) },
        { label: "Lights on", value: `${lightsOn} (${formatQty(lightsKw, 2)} kW)` },
        { label: "Vehicles", value: String(vehicles.length) },
      ],
    };
  } else if (
    estate &&
    (finiteNumber(estate.battery_charge_kwh) !== null || finiteNumber(estate.fuel_litres) !== null)
  ) {
    const charge = finiteNumber(estate.battery_charge_kwh);
    const cap = finiteNumber(estate.battery_capacity_kwh);
    const fuel = finiteNumber(estate.fuel_litres);
    powerInspector = {
      id: "power",
      title: "Power",
      available: true,
      status: "summary",
      summary:
        `Estate batteries ${formatQty(charge, 1)} / ${formatQty(cap, 1)} kWh; ` +
        `${formatQty(fuel, 1)} L fuel stored.`,
      metrics: [
        { label: "Battery", value: `${formatQty(charge, 1)} / ${formatQty(cap, 1)} kWh` },
        { label: "Fuel in store", value: `${formatQty(fuel, 1)} L` },
      ],
    };
  } else {
    powerInspector = {
      id: "power",
      title: "Power",
      available: false,
      status: "unavailable",
      summary: "Power telemetry is not present in this projection.",
      metrics: [],
    };
  }

  // 2. Petroleum
  let petroleumInspector;
  if (industry && typeof industry.chain === "boolean") {
    if (!industry.chain) {
      petroleumInspector = {
        id: "petroleum",
        title: "Petroleum",
        available: true,
        status: "inactive",
        summary: "No oil or gas field on this island; refinery chain is inactive.",
        metrics: [
          { label: "Active fields", value: "0" },
          { label: "Refined crude", value: "0 m³" },
        ],
      };
    } else {
      const fields = Array.isArray(industry.fields) ? industry.fields : [];
      const products = Array.isArray(industry.products_t) ? industry.products_t : [];
      const remOil = fields.reduce((s, f) => s + (finiteNumber(f?.remaining_oil_m3) ?? 0), 0);
      const remGas = fields.reduce((s, f) => s + (finiteNumber(f?.remaining_gas_gj) ?? 0), 0);
      const refined = finiteNumber(industry.refined_m3);
      const leaked = finiteNumber(industry.atmos_ch4_kgc);
      const storedT = products.reduce((s, p) => s + (Array.isArray(p) ? (finiteNumber(p[1]) ?? 0) : 0), 0);
      petroleumInspector = {
        id: "petroleum",
        title: "Petroleum",
        available: true,
        status: "active",
        summary:
          `${fields.length} producing field${fields.length === 1 ? "" : "s"}; ` +
          `${formatQty(refined, 1)} m³ refined; ${formatQty(leaked, 1)} kg C atmospheric CH4.`,
        metrics: [
          { label: "Active fields", value: String(fields.length) },
          { label: "Refined crude", value: `${formatQty(refined, 1)} m³` },
          { label: "Oil remaining", value: `${formatQty(remOil, 0)} m³` },
          { label: "Gas remaining", value: `${formatQty(remGas, 0)} GJ` },
          { label: "Refinery store", value: `${formatQty(storedT, 1)} t` },
          { label: "Atmospheric CH4", value: `${formatQty(leaked, 1)} kg C` },
        ],
      };
    }
  } else {
    petroleumInspector = {
      id: "petroleum",
      title: "Petroleum",
      available: false,
      status: "unavailable",
      summary: "Petroleum chain data is not present in this projection.",
      metrics: [],
    };
  }

  // 3. Town
  let townInspector;
  if (town && typeof town.founded === "boolean") {
    if (!town.founded) {
      townInspector = {
        id: "town",
        title: "Town",
        available: true,
        status: "inactive",
        summary: "No town has been founded on this island yet.",
        metrics: [{ label: "Status", value: "Not founded" }],
      };
    } else {
      const cell =
        Array.isArray(town.cell) && town.cell.length === 2
          ? `${town.cell[0]}, ${town.cell[1]}`
          : "Unknown";
      const residents = finiteNumber(town.residents) ?? 0;
      const present = finiteNumber(town.present) ?? 0;
      const enterprises = Array.isArray(town.enterprises) ? town.enterprises : [];
      const staff = enterprises.reduce((s, e) => s + (finiteNumber(e?.staff) ?? 0), 0);
      const unpaidHours = enterprises.reduce((s, e) => s + (finiteNumber(e?.unpaid_hours) ?? 0), 0);
      townInspector = {
        id: "town",
        title: "Town",
        available: true,
        status: "active",
        summary:
          `Founded at cell ${cell}: ${residents} living resident${residents === 1 ? "" : "s"} ` +
          `(${present} present), ${enterprises.length} civic enterprise${enterprises.length === 1 ? "" : "s"}.`,
        metrics: [
          { label: "Cell", value: cell },
          { label: "Living residents", value: String(residents) },
          { label: "Present in town", value: String(present) },
          { label: "Enterprises", value: String(enterprises.length) },
          { label: "Employed staff", value: String(staff) },
          { label: "Accrued unpaid hours", value: `${formatQty(unpaidHours, 1)} h` },
        ],
      };
    }
  } else {
    townInspector = {
      id: "town",
      title: "Town",
      available: false,
      status: "unavailable",
      summary: "Town projection is not present in this projection.",
      metrics: [],
    };
  }

  // 4. Food
  let foodInspector;
  if (food) {
    const plant = finiteNumber(food.plant_food_kg);
    const meat = finiteNumber(food.meat_kg);
    const tankStored = finiteNumber(food.tank_stored_kg);
    const tankCap = finiteNumber(food.tank_capacity_kg);
    const foodShort = finiteNumber(food.food_shortfalls) ?? 0;
    const waterShort = finiteNumber(food.water_shortfalls) ?? 0;
    const foraging = Array.isArray(food.foraging) ? food.foraging.length : 0;
    const fetching = Array.isArray(food.fetching_water) ? food.fetching_water.length : 0;
    const metrics = [
      { label: "Plant food", value: `${formatQty(plant, 1)} kg` },
      { label: "Other vegetables", value: `${formatQty(finiteNumber(food.vegetables_kg), 1)} kg` },
      { label: "Meat", value: `${formatQty(meat, 1)} kg` },
      { label: "Milk", value: `${formatQty(finiteNumber(food.milk_kg), 1)} kg` },
    ];
    if (tankCap !== null) {
      metrics.push({
        label: "Rainwater tank",
        value: `${formatQty(tankStored, 1)} / ${formatQty(tankCap, 1)} kg`,
      });
    }
    metrics.push(
      { label: "Food shortfalls", value: String(foodShort) },
      { label: "Water shortfalls", value: String(waterShort) },
      { label: "Active gatherers", value: `${foraging} food · ${fetching} water` },
    );
    foodInspector = {
      id: "food",
      title: "Food & Water",
      available: true,
      status: foodShort + waterShort > 0 ? "strained" : "active",
      summary:
        `${formatQty(plant, 1)} kg plant food, ${formatQty(meat, 1)} kg meat; ` +
        `${foodShort} food and ${waterShort} water shortfalls.`,
      metrics,
    };
  } else if (
    stocks &&
    (finiteNumber(stocks.food_shortfalls) !== null || finiteNumber(stocks.water_shortfalls) !== null)
  ) {
    const foodShort = finiteNumber(stocks.food_shortfalls) ?? 0;
    const waterShort = finiteNumber(stocks.water_shortfalls) ?? 0;
    foodInspector = {
      id: "food",
      title: "Food & Water",
      available: true,
      status: "summary",
      summary: `${foodShort} food shortfalls and ${waterShort} water shortfalls recorded.`,
      metrics: [
        { label: "Food shortfalls", value: String(foodShort) },
        { label: "Water shortfalls", value: String(waterShort) },
      ],
    };
  } else {
    foodInspector = {
      id: "food",
      title: "Food & Water",
      available: false,
      status: "unavailable",
      summary: "Food and water telemetry is not present in this projection.",
      metrics: [],
    };
  }

  // 5. Timber
  let timberInspector;
  if (timber) {
    const trees = finiteNumber(timber.standing_trees) ?? 0;
    const seasoned = finiteNumber(timber.seasoned_wood_kg);
    const groundCount = finiteNumber(timber.ground?.count) ?? 0;
    const vehicleCount = finiteNumber(timber.on_vehicles?.count) ?? 0;
    const storedCount = finiteNumber(timber.stored?.count) ?? 0;
    const storedDry = finiteNumber(timber.stored?.dry_kg);
    timberInspector = {
      id: "timber",
      title: "Timber",
      available: true,
      status: "active",
      summary:
        `${trees.toLocaleString("en-US")} standing trees; ${formatQty(seasoned, 1)} kg seasoned wood; ` +
        `${storedCount} stored log${storedCount === 1 ? "" : "s"}.`,
      metrics: [
        { label: "Standing trees", value: trees.toLocaleString("en-US") },
        { label: "Seasoned wood", value: `${formatQty(seasoned, 1)} kg` },
        { label: "Logs on ground", value: String(groundCount) },
        { label: "Logs on vehicles", value: String(vehicleCount) },
        { label: "Logs in store", value: `${storedCount} (${formatQty(storedDry, 1)} kg dry)` },
      ],
    };
  } else if (land && finiteNumber(land.trees) !== null) {
    const trees = finiteNumber(land.trees) ?? 0;
    timberInspector = {
      id: "timber",
      title: "Timber",
      available: true,
      status: "summary",
      summary: `${trees.toLocaleString("en-US")} standing trees on the estate patch.`,
      metrics: [{ label: "Standing trees", value: trees.toLocaleString("en-US") }],
    };
  } else {
    timberInspector = {
      id: "timber",
      title: "Timber",
      available: false,
      status: "unavailable",
      summary: "Timber telemetry is not present in this projection.",
      metrics: [],
    };
  }

  // 6. Payroll
  const industryPayslips = Array.isArray(industry?.payslips) ? industry.payslips : null;
  const townEnterprises = Array.isArray(town?.enterprises) ? town.enterprises : null;
  if (industryPayslips || townEnterprises) {
    const slips = industryPayslips ?? [];
    const totalGross = slips.reduce((s, p) => s + (finiteNumber(p?.gross) ?? 0), 0);
    const totalPaid = slips.reduce((s, p) => s + (finiteNumber(p?.paid) ?? 0), 0);
    const totalKiwi = slips.reduce((s, p) => s + (finiteNumber(p?.kiwisaver_paid) ?? 0), 0);
    const totalOwed = slips.reduce((s, p) => s + (finiteNumber(p?.owed) ?? 0), 0);
    const townUnpaidHours = (townEnterprises ?? []).reduce(
      (s, e) => s + (finiteNumber(e?.unpaid_hours) ?? 0),
      0,
    );
    const townWagesOwed = (townEnterprises ?? []).reduce(
      (s, e) =>
        s +
        (Array.isArray(e?.workers)
          ? e.workers.reduce((ws, w) => ws + (finiteNumber(w?.wages_owed_cents) ?? 0), 0)
          : 0),
      0,
    );
    var payrollInspector = {
      id: "payroll",
      title: "Payroll",
      available: true,
      status: slips.length > 0 || townUnpaidHours > 0 ? "active" : "idle",
      summary:
        `${slips.length} recent payslip${slips.length === 1 ? "" : "s"} ` +
        `(${formatDollars(totalPaid)} paid, ${formatDollars(totalOwed)} owed); ` +
        `${formatQty(townUnpaidHours, 1)} h accrued in town.`,
      metrics: [
        { label: "Recent payslips", value: String(slips.length) },
        { label: "Gross pay", value: formatDollars(totalGross) },
        { label: "Net paid", value: formatDollars(totalPaid) },
        { label: "KiwiSaver paid", value: formatDollars(totalKiwi) },
        { label: "Payslip arrears", value: formatDollars(totalOwed) },
        { label: "Town unpaid hours", value: `${formatQty(townUnpaidHours, 1)} h` },
        { label: "Town wages owed", value: formatDollars(townWagesOwed) },
      ],
    };
  } else {
    var payrollInspector = {
      id: "payroll",
      title: "Payroll",
      available: false,
      status: "unavailable",
      summary: "Payroll ledger data is not present in this projection.",
      metrics: [],
    };
  }

  // 7. Finance
  let financeInspector;
  if (industry && typeof industry.money === "boolean") {
    if (!industry.money) {
      financeInspector = {
        id: "finance",
        title: "Finance",
        available: true,
        status: "inactive",
        summary: "The money ledger has not opened yet.",
        metrics: [{ label: "Books", value: "Unopened" }],
      };
    } else {
      const accounts = Array.isArray(industry.accounts) ? industry.accounts : [];
      const loans = Array.isArray(industry.loans) ? industry.loans : [];
      const enterprises = Array.isArray(industry.enterprises) ? industry.enterprises : [];
      const issued = finiteNumber(industry.issued_cents);
      const held = finiteNumber(industry.held_cents);
      const closes = industry.money_closes === true;
      const loanTotal = loans.reduce((s, l) => s + (finiteNumber(l?.cents) ?? 0), 0);
      financeInspector = {
        id: "finance",
        title: "Finance",
        available: true,
        status: closes ? "active" : "warning",
        summary:
          `Issued ${formatDollars(issued)}, held ${formatDollars(held)} across ${accounts.length} ` +
          `account${accounts.length === 1 ? "" : "s"} (${closes ? "books close" : "books do not close"}).`,
        metrics: [
          { label: "Books close", value: closes ? "Yes" : "No" },
          { label: "Issued & lent", value: formatDollars(issued) },
          { label: "Total held", value: formatDollars(held) },
          { label: "Accounts", value: String(accounts.length) },
          { label: "Loans outstanding", value: `${loans.length} (${formatDollars(loanTotal)})` },
          { label: "Enterprises", value: String(enterprises.length) },
        ],
      };
    }
  } else {
    financeInspector = {
      id: "finance",
      title: "Finance",
      available: false,
      status: "unavailable",
      summary: "Financial ledger data is not present in this projection.",
      metrics: [],
    };
  }

  return {
    power: powerInspector,
    petroleum: petroleumInspector,
    town: townInspector,
    food: foodInspector,
    timber: timberInspector,
    payroll: payrollInspector,
    finance: financeInspector,
  };
}
