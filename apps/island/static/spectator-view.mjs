// Pure read-only view-model helpers for the Public Spectator UI.
// Zero mutations, zero credentials, zero private operator fields.
"use strict";

import { formatIndustryInspectors, providerBadgeInfo } from "./lineage-tree.mjs";

const SECTOR_ORDER = ["power", "petroleum", "town", "food", "timber", "payroll", "finance"];

export function buildSectorInspectorCards({ world, industry, town, power, timber, food }) {
  const result = formatIndustryInspectors({
    ...(world && typeof world === "object" ? world : {}),
    industry,
    town,
    power,
    timber,
    food,
  });
  return SECTOR_ORDER.map((key) => result[key])
    .filter(Boolean)
    .map((card) => {
      const statusClass =
        card.status === "active"
          ? "is-active"
          : card.status === "warning" || card.status === "strained"
            ? "is-warning"
            : "";
      return {
        ...card,
        statusClass,
      };
    });
}

const SENSITIVE_FIELD_RE =
  /token|secret|password|credential|account_id|storage_key|computer_service|private_url/i;

export function dayPhaseInfo(clock) {
  const dayLength =
    typeof clock?.day_length_hours === "number" && clock.day_length_hours > 0
      ? clock.day_length_hours
      : 36;
  const rawHour = typeof clock?.hour_of_day === "number" && Number.isFinite(clock.hour_of_day)
    ? ((clock.hour_of_day % dayLength) + dayLength) % dayLength
    : 0;
  const hour = Math.floor(rawHour);
  const minute = Math.floor((rawHour - hour) * 60);
  const timeText = `${String(hour).padStart(2, "0")}:${String(minute).padStart(2, "0")}`;
  const days = typeof clock?.days === "number" && Number.isFinite(clock.days) ? clock.days : 0;
  const dayNumber = Math.floor(days) + 1;
  const yearLength =
    typeof clock?.year_length_days === "number" && clock.year_length_days > 0
      ? clock.year_length_days
      : 288;
  const yearNumber = Math.floor(days / yearLength) + 1;
  const dayOfYear = Math.floor(days % yearLength) + 1;

  const fraction = rawHour / dayLength;
  let phase = "Night";
  let cssClass = "is-night";
  if (fraction >= 0.22 && fraction < 0.34) {
    phase = "Dawn";
    cssClass = "is-dawn";
  } else if (fraction >= 0.34 && fraction < 0.72) {
    phase = "Daylight";
    cssClass = "is-day";
  } else if (fraction >= 0.72 && fraction < 0.84) {
    phase = "Dusk";
    cssClass = "is-dusk";
  }

  return {
    dayNumber,
    yearNumber,
    dayOfYear,
    dayLengthHours: dayLength,
    timeText,
    progressPct: Math.round(fraction * 100),
    phase,
    cssClass,
  };
}

export function summarizePublicPopulation(people) {
  const list = Array.isArray(people) ? people : [];
  let alive = 0;
  let deceased = 0;
  let awake = 0;
  let asleep = 0;
  let nativeAlive = 0;
  let externalAlive = 0;

  for (const person of list) {
    if (!person?.alive) {
      deceased += 1;
      continue;
    }
    alive += 1;
    if (person.asleep) asleep += 1;
    else awake += 1;
    if (providerBadgeInfo(person).label === "External") externalAlive += 1;
    else nativeAlive += 1;
  }

  return {
    total: list.length,
    alive,
    deceased,
    awake,
    asleep,
    nativeAlive,
    externalAlive,
  };
}

export function filterPublicPeople(people, { query = "", provider = "all", onlyAlive = false } = {}) {
  const list = Array.isArray(people) ? people : [];
  const needle = String(query || "").trim().toLowerCase();
  return list
    .filter((person) => {
      if (onlyAlive && !person?.alive) return false;
      const badge = providerBadgeInfo(person);
      if (provider !== "all" && badge.label !== provider) return false;
      if (!needle) return true;
      const hay = `${person?.agent_id || ""} ${person?.space || ""}`.toLowerCase();
      return hay.includes(needle);
    })
    .sort((a, b) => String(a.agent_id || "").localeCompare(String(b.agent_id || "")));
}

export function sanitizePublicPersonDetail(detail) {
  if (!detail || typeof detail !== "object") return null;
  const sections = Array.isArray(detail.sections)
    ? detail.sections
        .map((section) => {
          const fields = Array.isArray(section?.fields)
            ? section.fields.filter(
                (field) =>
                  field &&
                  typeof field.label === "string" &&
                  !SENSITIVE_FIELD_RE.test(field.label) &&
                  !SENSITIVE_FIELD_RE.test(String(field.value ?? "")),
              )
            : [];
          return {
            title: String(section?.title || "Record"),
            fields,
          };
        })
        .filter((section) => section.fields.length > 0)
    : [];

  return {
    agent_id: detail.human?.agent_id || detail.summary?.agent_id || "",
    summary: detail.summary || null,
    cognition_provider: providerBadgeInfo(detail).label,
    sections,
  };
}

export function buildSpectatorChronicle(provenancePayload, timelinePayload) {
  const entries = Array.isArray(provenancePayload?.entries)
    ? provenancePayload.entries
    : Array.isArray(timelinePayload?.entries)
      ? timelinePayload.entries
      : [];
  return [...entries]
    .sort((a, b) => (b.tick - a.tick) || (b.sequence - a.sequence))
    .map((entry) => ({
      tick: entry.tick,
      sequence: entry.sequence,
      what: String(entry.what || ""),
    }));
}

export function shouldAcceptWorldSnapshot(lastTick, nextWorld) {
  if (!nextWorld || nextWorld.running !== true) return true;
  const nextTick = Number(nextWorld.clock?.tick);
  if (!Number.isFinite(nextTick) || nextTick < 0) return false;
  return lastTick === null || nextTick >= lastTick;
}

export function createVisibilityAwarePoller(
  task,
  intervalMs,
  { doc = typeof document !== "undefined" ? document : null } = {},
) {
  let inFlight = false;
  let stopped = false;

  const runNow = async () => {
    if (stopped || inFlight) return;
    inFlight = true;
    try {
      await task();
    } finally {
      inFlight = false;
    }
  };

  const timerId = setInterval(() => {
    if (stopped || doc?.hidden === true) return;
    void runNow();
  }, intervalMs);

  const onVisibilityChange = () => {
    if (!stopped && doc?.hidden === false) {
      void runNow();
    }
  };
  if (doc && typeof doc.addEventListener === "function") {
    doc.addEventListener("visibilitychange", onVisibilityChange);
  }

  return {
    runNow,
    stop() {
      stopped = true;
      clearInterval(timerId);
      if (doc && typeof doc.removeEventListener === "function") {
        doc.removeEventListener("visibilitychange", onVisibilityChange);
      }
    },
  };
}
