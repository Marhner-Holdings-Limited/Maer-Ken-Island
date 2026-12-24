// Pure payload builders and outcome formatters for God's UI.
// Zero DOM coupling so Node tests can verify every command contract directly.
"use strict";

export const CLIMATE_PARAMETERS = [
  {
    value: "Temperature",
    label: "Surface temperature (K)",
    defaultValue: 288,
    unitHint: "Absolute Kelvin (288 K ≈ 15 °C; 273.15 K = 0 °C). Heat changes book into the physical ledger.",
  },
  {
    value: "Precipitation",
    label: "Precipitation (mm/hr)",
    defaultValue: 2,
    unitHint: "Target precipitation rate (mm/hr, >= 0).",
  },
  {
    value: "Humidity",
    label: "Atmospheric moisture (kg/kg)",
    defaultValue: 0.01,
    unitHint: "Atmospheric specific moisture (kg/kg, >= 0).",
  },
  {
    value: "WindSpeed",
    label: "Wind speed (m/s)",
    defaultValue: 6,
    unitHint: "Wind speed magnitude (m/s, >= 0); preserves existing wind direction.",
  },
];

export function getClimateParameter(value) {
  return CLIMATE_PARAMETERS.find((p) => p.value === value) || CLIMATE_PARAMETERS[0];
}

export const STRUCTURE_KINDS = [
  { value: "WoodenShelter", label: "Wooden Shelter" },
  { value: "Workshop", label: "Workshop" },
  { value: "Storage", label: "Storage" },
  { value: "StoneHouse", label: "Stone House" },
];

export const FISHERY_RESILIENCE = [
  { value: "High", label: "High" },
  { value: "Medium", label: "Medium" },
  { value: "Low", label: "Low" },
  { value: "VeryLow", label: "Very Low" },
];

const VALID_ID_RE = /^[A-Za-z0-9_-]{1,128}$/;
const VALID_PROVIDER_RE = /^[A-Za-z0-9._-]{1,64}$/;

export function buildInterventionPayload({
  action,
  place,
  climateParameter = "Temperature",
  wholeIsland = false,
  amount = 0,
  radiusKm = 5,
  structure = "WoodenShelter",
  humanId = "",
}) {
  const numericAmount = Number(amount);
  const numericRadius = Number(radiusKm);

  const requireLocation = () => {
    if (
      !place ||
      !Number.isFinite(Number(place.latitude)) ||
      !Number.isFinite(Number(place.longitude))
    ) {
      return { ok: false, error: "Select the estate or click a cell on the map first." };
    }
    return {
      ok: true,
      location: {
        latitude: Number(place.latitude),
        longitude: Number(place.longitude),
        altitude: null,
      },
    };
  };

  switch (action) {
    case "InjectResource": {
      const loc = requireLocation();
      if (!loc.ok) return loc;
      if (!Number.isFinite(numericAmount) || numericAmount < 0) {
        return { ok: false, error: "Water amount must be a finite non-negative number." };
      }
      return {
        ok: true,
        body: {
          InjectResource: {
            resource_type: "Water",
            amount: numericAmount,
            location: loc.location,
          },
        },
      };
    }
    case "InjectBiomass": {
      const loc = requireLocation();
      if (!loc.ok) return loc;
      if (!Number.isFinite(numericAmount) || numericAmount < 0) {
        return { ok: false, error: "Producer carbon amount must be a finite non-negative number." };
      }
      if (!Number.isFinite(numericRadius) || numericRadius <= 0) {
        return { ok: false, error: "Radius (km) must be positive." };
      }
      return {
        ok: true,
        body: {
          InjectBiomass: {
            biomass_type: "Producers",
            amount: numericAmount,
            region: { center: loc.location, radius_km: numericRadius },
          },
        },
      };
    }
    case "ModifyClimate": {
      if (!CLIMATE_PARAMETERS.some((p) => p.value === climateParameter)) {
        return { ok: false, error: `Unsupported climate parameter: ${climateParameter}.` };
      }
      if (!Number.isFinite(numericAmount) || numericAmount < 0) {
        return {
          ok: false,
          error: "Climate target value must be a finite non-negative number (Temperature is in Kelvin, e.g. 288 K ≈ 15 °C).",
        };
      }
      let region = null;
      if (!wholeIsland) {
        const loc = requireLocation();
        if (!loc.ok) return loc;
        if (!Number.isFinite(numericRadius) || numericRadius <= 0) {
          return { ok: false, error: "Radius (km) must be positive." };
        }
        region = { center: loc.location, radius_km: numericRadius };
      }
      return {
        ok: true,
        body: {
          ModifyClimate: {
            parameter: climateParameter,
            value: numericAmount,
            region,
          },
        },
      };
    }
    case "ConstructStructure": {
      const loc = requireLocation();
      if (!loc.ok) return loc;
      if (!STRUCTURE_KINDS.some((s) => s.value === structure)) {
        return { ok: false, error: `Unknown structure kind: ${structure}.` };
      }
      return {
        ok: true,
        body: {
          ConstructStructure: {
            structure,
            location: loc.location,
          },
        },
      };
    }
    case "RemoveHuman": {
      const trimmed = String(humanId || "").trim();
      if (!trimmed) {
        return { ok: false, error: "Choose an inhabitant to remove." };
      }
      return {
        ok: true,
        body: {
          RemoveHuman: {
            human_id: trimmed,
          },
        },
      };
    }
    case "SculptTerrain": {
      const loc = requireLocation();
      if (!loc.ok) return loc;
      if (!Number.isFinite(numericAmount)) {
        return { ok: false, error: "Elevation delta must be finite." };
      }
      if (!Number.isFinite(numericRadius) || numericRadius <= 0) {
        return { ok: false, error: "Radius (km) must be positive." };
      }
      return {
        ok: true,
        body: {
          SculptTerrain: {
            elevation_delta_m: numericAmount,
            region: { center: loc.location, radius_km: numericRadius },
          },
        },
      };
    }
    default:
      return { ok: false, error: `Unsupported intervention action: ${action}.` };
  }
}

export function buildFisheryPayload({ resilience, carryingCapacityT }) {
  if (!FISHERY_RESILIENCE.some((r) => r.value === resilience)) {
    return { ok: false, error: `Unsupported fishery resilience: ${resilience}.` };
  }
  const cap = Number(carryingCapacityT);
  if (!Number.isFinite(cap) || cap <= 0) {
    return { ok: false, error: "Carrying capacity (tonnes) must be a finite positive number." };
  }
  return {
    ok: true,
    body: {
      resilience,
      carrying_capacity_t: cap,
    },
  };
}

export function buildFundingPayload({ enterprise, dollars }) {
  const name = String(enterprise || "").trim();
  if (!name) {
    return { ok: false, error: "Enter the business to fund, as the Industry page names it." };
  }
  const cents = Math.round(Number(dollars) * 100);
  if (!Number.isSafeInteger(cents) || cents <= 0) {
    return { ok: false, error: "The amount must be more than zero dollars." };
  }
  return { ok: true, body: { enterprise: name, cents } };
}

export function buildAdminPayload({ enterprise }) {
  const name = String(enterprise || "").trim();
  if (!name) {
    return { ok: false, error: "Enter the business that needs an administrator, as the Industry page names it." };
  }
  return { ok: true, body: { enterprise: name } };
}

export function buildModerationPayload({ accountId, operatorId, reason, revoke, nowMs = Date.now() }) {
  const acct = String(accountId || "").trim();
  const oper = String(operatorId || "").trim();
  const why = String(reason || "").trim();
  if (!VALID_ID_RE.test(acct)) {
    return { ok: false, error: "Invalid external account_id." };
  }
  if (!oper) {
    return { ok: false, error: "Enter an operator_id for the moderation audit log." };
  }
  if (!why) {
    return { ok: false, error: "Enter a moderation reason." };
  }
  const safeStamp = Math.max(0, Math.floor(Number(nowMs) || 0));
  return {
    ok: true,
    body: {
      audit_id: `god-${safeStamp}-${acct}`,
      operator_id: oper,
      account_id: acct,
      reason: why,
      revoke: Boolean(revoke),
    },
  };
}

export function buildAdmitEmbodimentPayload({
  accountId,
  providerKind,
  name,
  biologicalSex,
  ageYears,
  birthTimestamp,
  latitude = -41.3,
  longitude = 174.8,
  heightCm = 170,
  build = "Average",
  hairColor = "Brown",
  eyeColor = "Brown",
  skinTone = "Medium",
  placementMode = "estate",
  spaceId,
  row,
  col,
}) {
  const acct = String(accountId || "").trim();
  const provider = String(providerKind || "").trim();
  const fullName = String(name || "").trim();
  const age = Number(ageYears);
  const height = Number(heightCm);
  const lat = Number(latitude);
  const lon = Number(longitude);

  if (!VALID_ID_RE.test(acct)) {
    return { ok: false, error: "Account ID must be 1–128 ASCII letters, digits, '-' or '_'." };
  }
  if (!VALID_PROVIDER_RE.test(provider)) {
    return { ok: false, error: "Provider kind must be 1–64 ASCII letters, digits, '.', '-' or '_'." };
  }
  if (!fullName) {
    return { ok: false, error: "Inhabitant name is required." };
  }
  if (!Number.isFinite(age) || age < 18 || age > 122.45) {
    return { ok: false, error: "External embodiment age must be between 18 and 122.45 years." };
  }
  if (!Number.isFinite(height) || height < 50 || height > 250) {
    return { ok: false, error: "Height (cm) must be between 50 and 250." };
  }

  let location;
  if (placementMode === "cell") {
    const r = Number(row);
    const c = Number(col);
    if (!Number.isSafeInteger(r) || r < 0 || !Number.isSafeInteger(c) || c < 0) {
      return { ok: false, error: "Choose a valid non-negative island cell (row, col)." };
    }
    location = { IslandCell: { row: r, col: c } };
  } else {
    const sid = Number(spaceId);
    if (!Number.isSafeInteger(sid) || sid < 0) {
      return { ok: false, error: "Choose an estate space outside the founders' house." };
    }
    location = { EstateSpace: sid };
  }

  const sexNorm = String(biologicalSex || "").trim().toLowerCase();
  const canonicalSex = sexNorm === "male" ? "Male" : sexNorm === "female" ? "Female" : null;
  if (!canonicalSex) {
    return { ok: false, error: "Biological sex must be Female or Male." };
  }

  return {
    ok: true,
    body: {
      account_id: acct,
      provider_kind: provider,
      fallback_policy: "SafeSurvival",
      minor_parent_placement: null,
      human: {
        name: fullName,
        biological_sex: canonicalSex,
        birth_timestamp: String(birthTimestamp || "1998-01-01T00:00:00Z").trim(),
        age_years: age,
        height_cm: height,
        build: String(build || "Average"),
        hair_color: String(hairColor || "Brown"),
        eye_color: String(eyeColor || "Brown"),
        skin_tone: String(skinTone || "Medium"),
        location,
        birthplace_here: true,
        birth_latitude: Number.isFinite(lat) ? lat : -41.3,
        birth_longitude: Number.isFinite(lon) ? lon : 174.8,
      },
    },
  };
}

export function buildQuickSpawnPayload({
  name,
  biologicalSex,
  ageYears,
  birthTimestamp,
  latitude = -41.3,
  longitude = 174.8,
  heightCm = 170,
  build = "Average",
  hairColor = "Brown",
  eyeColor = "Brown",
  skinTone = "Medium",
  placementMode = "estate",
  spaceId,
  row,
  col,
}) {
  const fullName = String(name || "").trim();
  const age = Number(ageYears);
  const height = Number(heightCm);
  const lat = Number(latitude);
  const lon = Number(longitude);

  if (!fullName) {
    return { ok: false, error: "Full name is required." };
  }
  if (!Number.isFinite(age) || age < 0 || age > 122.45) {
    return { ok: false, error: "Age must be between 0 and 122.45 years." };
  }
  if (!Number.isFinite(height) || height < 30 || height > 250) {
    return { ok: false, error: "Height (cm) must be between 30 and 250." };
  }

  const sexNorm = String(biologicalSex || "").trim().toLowerCase();
  if (sexNorm !== "female" && sexNorm !== "male") {
    return { ok: false, error: "Biological sex must be female or male." };
  }

  const payload = {
    name: fullName,
    biological_sex: sexNorm,
    birth_timestamp: String(birthTimestamp || "2000-01-01T00:00:00Z").trim(),
    age_years: age,
    height_cm: height,
    build: String(build || "Average"),
    hair_color: String(hairColor || "Brown"),
    eye_color: String(eyeColor || "Brown"),
    skin_tone: String(skinTone || "Medium"),
    birthplace_here: true,
    birth_latitude: Number.isFinite(lat) ? lat : -41.3,
    birth_longitude: Number.isFinite(lon) ? lon : 174.8,
  };

  if (placementMode === "cell") {
    const r = Number(row);
    const c = Number(col);
    if (!Number.isSafeInteger(r) || r < 0 || !Number.isSafeInteger(c) || c < 0) {
      return { ok: false, error: "Choose a valid non-negative island cell (row, col)." };
    }
    payload.row = r;
    payload.col = c;
  } else {
    const sid = Number(spaceId);
    if (!Number.isSafeInteger(sid) || sid < 0) {
      return { ok: false, error: "Choose an estate space." };
    }
    payload.space = sid;
  }

  return { ok: true, body: payload };
}

export function formatCommandOutcome(outcome) {
  if (!outcome || typeof outcome !== "object") {
    return { severity: "is-error", text: "Command returned an empty response." };
  }
  switch (outcome.state) {
    case "intervened":
      return {
        severity: "is-ok",
        text: `${outcome.summary} (tick ${outcome.tick})`,
      };
    case "created":
      return {
        severity: outcome.storage_error ? "is-warn" : "is-ok",
        text:
          `Created ${outcome.agent_id} at cell ${outcome.cell?.[0]}, ${outcome.cell?.[1]}` +
          (outcome.space ? ` (${outcome.space})` : "") +
          ` on tick ${outcome.tick}.` +
          (outcome.storage_error ? ` Disk note: ${outcome.storage_error}` : ""),
      };
    case "saved":
      return {
        severity: "is-ok",
        text: `Snapshot saved (${outcome.bytes} bytes in ${outcome.took_ms} ms) at tick ${outcome.tick}.`,
      };
    case "noted":
      return { severity: "is-ok", text: "Command recorded." };
    case "refused":
      return {
        severity: "is-warn",
        text: Array.isArray(outcome.problems) && outcome.problems.length
          ? outcome.problems.join(" ")
          : "The island refused that command.",
      };
    default:
      return {
        severity: "is-error",
        text: "The island did not settle the command in time.",
      };
  }
}
