//! Pure, adapter-independent inspector helpers for hybrid living-civilisation
//! visibility (`VIEW-03`, `VIEW-05`):
//! - Non-sensitive `Native` vs `External` provider badge classification.
//! - Deterministic family & lineage tree extraction from wire state and person records.
//! - Phase 4b/5 industry & town summaries (Power, Petroleum, Town, Food, Timber,
//!   Payroll, Finance) over one-way `mk_island_api` projections.
//!
//! Zero Bevy or GPU dependencies; safe to unit-test headlessly.

use std::collections::{BTreeMap, BTreeSet};

use mk_island_api::{Conversation, Economy, Person, Property, World};

use crate::human_inspector;

/// Non-sensitive cognition-provider classification shown on people badges.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ProviderBadgeKind {
    Native,
    External,
}

impl ProviderBadgeKind {
    /// Short, non-sensitive display label.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Native => "Native",
            Self::External => "External",
        }
    }
}

/// Display badge for one inhabitant, scrubbed of any secret or prompt fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderBadge {
    pub kind: ProviderBadgeKind,
    pub label: &'static str,
    pub detail: String,
}

/// Scrubs credentials, storage keys, or prompt fragments from display text.
pub fn sanitize_inspector_text(text: &str) -> String {
    let mut out = text.replace(['\r', '\n'], " ");
    for marker in [
        "Bearer ",
        "bearer ",
        "token_hash",
        "MK_STORAGE_KEY",
        ".secret_storage_key",
        "secret_storage_key",
        "ISLAND_CONTROL_TOKEN",
        "ISLAND_READ_TOKEN",
        "COMPUTER_SERVICE_TOKEN",
        "COMPUTER_SERVICE_URL",
        "system_prompt",
        "prompt=",
    ] {
        if let Some(idx) = out.find(marker) {
            out.truncate(idx);
            out.push_str("[REDACTED]");
        }
    }
    out.trim().to_string()
}

fn is_founder_id(agent_id: &str) -> bool {
    matches!(agent_id.trim(), "Gem-D" | "Gem-K")
}

/// Classifies an inhabitant's non-sensitive `Native` vs `External` badge.
///
/// Prefers the explicit `mk_island_api::Person::cognition_provider` wire field
/// when present, then inspects `human_detail` readings, and defaults cleanly
/// to `Native` on older projections without exposing credentials or prompts.
pub fn classify_provider_badge(
    person: &Person,
    human_detail: Option<&human_inspector::Person>,
) -> ProviderBadge {
    if is_founder_id(&person.agent_id) {
        return ProviderBadge {
            kind: ProviderBadgeKind::Native,
            label: ProviderBadgeKind::Native.label(),
            detail: "Canonical founder (Native autonomous)".to_string(),
        };
    }
    if let Some(provider) = person.cognition_provider.as_deref() {
        let lower = provider.trim().to_ascii_lowercase();
        if lower == "external" {
            return ProviderBadge {
                kind: ProviderBadgeKind::External,
                label: ProviderBadgeKind::External.label(),
                detail: "External AI-controlled inhabitant".to_string(),
            };
        }
        if lower == "native" {
            return ProviderBadge {
                kind: ProviderBadgeKind::Native,
                label: ProviderBadgeKind::Native.label(),
                detail: "Native autonomous inhabitant".to_string(),
            };
        }
    }
    if let Some(detail) = human_detail {
        for section in &detail.sections {
            for reading in &section.readings {
                let label_lower = reading.label.to_ascii_lowercase();
                if label_lower.contains("provider") || label_lower.contains("cognition") {
                    let val_lower = reading.value.to_ascii_lowercase();
                    if val_lower.contains("external") {
                        return ProviderBadge {
                            kind: ProviderBadgeKind::External,
                            label: ProviderBadgeKind::External.label(),
                            detail: sanitize_inspector_text(&reading.value),
                        };
                    }
                    if val_lower.contains("native") {
                        return ProviderBadge {
                            kind: ProviderBadgeKind::Native,
                            label: ProviderBadgeKind::Native.label(),
                            detail: sanitize_inspector_text(&reading.value),
                        };
                    }
                }
            }
        }
    }
    ProviderBadge {
        kind: ProviderBadgeKind::Native,
        label: ProviderBadgeKind::Native.label(),
        detail: "Native autonomous (default; no external provider flagged)".to_string(),
    }
}

/// One node in the interactive family and lineage tree inspector.
#[derive(Debug, Clone, PartialEq)]
pub struct LineageNode {
    pub agent_id: String,
    pub badge: ProviderBadgeKind,
    pub alive: bool,
    pub age_years: f64,
    pub parents: Vec<String>,
    pub children: Vec<String>,
    pub siblings: Vec<String>,
    pub relationship_notes: Vec<String>,
}

/// Builds a deterministic family/lineage view across the current population.
pub fn build_lineage_tree(
    people: &[Person],
    selected_detail: Option<(&str, &human_inspector::Person)>,
    conversations: &[Conversation],
) -> Vec<LineageNode> {
    let known_ids: BTreeSet<String> = people.iter().map(|p| p.agent_id.clone()).collect();
    let mut parents: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut children: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut siblings: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut notes: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut badges: BTreeMap<String, ProviderBadgeKind> = BTreeMap::new();

    for person in people {
        let detail_for_person = selected_detail
            .filter(|(id, _)| *id == person.agent_id)
            .map(|(_, detail)| detail);
        badges.insert(
            person.agent_id.clone(),
            classify_provider_badge(person, detail_for_person).kind,
        );
        if is_founder_id(&person.agent_id) {
            notes
                .entry(person.agent_id.clone())
                .or_default()
                .insert("Founding inhabitant".to_string());
        }
        for raw_pid in &person.parent_ids {
            let pid = sanitize_inspector_text(raw_pid);
            if pid.is_empty() || pid == person.agent_id {
                continue;
            }
            parents
                .entry(person.agent_id.clone())
                .or_default()
                .insert(pid.clone());
            if known_ids.contains(&pid) {
                children
                    .entry(pid)
                    .or_default()
                    .insert(person.agent_id.clone());
            }
        }
    }

    if let Some((subject_id, detail)) = selected_detail {
        if known_ids.contains(subject_id) {
            for section in &detail.sections {
                let sec_id = section.id.to_ascii_lowercase();
                let sec_title = section.title.to_ascii_lowercase();
                if !(sec_id.contains("family")
                    || sec_id.contains("lineage")
                    || sec_title.contains("family")
                    || sec_title.contains("lineage"))
                {
                    continue;
                }
                for reading in &section.readings {
                    let lbl = reading.label.to_ascii_lowercase();
                    let matched: Vec<String> = known_ids
                        .iter()
                        .filter(|id| *id != subject_id && reading.value.contains(id.as_str()))
                        .cloned()
                        .collect();
                    if lbl.contains("parent") || lbl.contains("mother") || lbl.contains("father") {
                        for pid in matched {
                            parents
                                .entry(subject_id.to_string())
                                .or_default()
                                .insert(pid.clone());
                            children
                                .entry(pid)
                                .or_default()
                                .insert(subject_id.to_string());
                        }
                    } else if lbl.contains("child") || lbl.contains("offspring") {
                        for cid in matched {
                            children
                                .entry(subject_id.to_string())
                                .or_default()
                                .insert(cid.clone());
                            parents
                                .entry(cid)
                                .or_default()
                                .insert(subject_id.to_string());
                        }
                    } else if lbl.contains("sibling") {
                        for sid in matched {
                            siblings
                                .entry(subject_id.to_string())
                                .or_default()
                                .insert(sid.clone());
                            siblings
                                .entry(sid)
                                .or_default()
                                .insert(subject_id.to_string());
                        }
                    } else if !reading.value.trim().is_empty() {
                        notes.entry(subject_id.to_string()).or_default().insert(
                            sanitize_inspector_text(&format!(
                                "{}: {}",
                                reading.label, reading.value
                            )),
                        );
                    }
                }
            }
        }
    }

    for conv in conversations {
        let speakers: Vec<String> = conv
            .lines
            .iter()
            .map(|line| line.speaker_id.clone())
            .filter(|id| known_ids.contains(id))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        if speakers.len() < 2 {
            continue;
        }
        let rel = conv.relationship.to_ascii_lowercase();
        if rel == "siblings" {
            for (i, a) in speakers.iter().enumerate() {
                for b in speakers.iter().skip(i + 1) {
                    siblings.entry(a.clone()).or_default().insert(b.clone());
                    siblings.entry(b.clone()).or_default().insert(a.clone());
                }
            }
        } else if rel == "parent and child" || rel == "founders" {
            let label = if rel == "founders" {
                "Founder pair"
            } else {
                "Parent-child bond observed"
            };
            for id in &speakers {
                notes
                    .entry(id.clone())
                    .or_default()
                    .insert(label.to_string());
            }
        }
    }

    let parent_ids: Vec<String> = parents.keys().cloned().collect();
    for (i, a) in parent_ids.iter().enumerate() {
        let Some(a_parents) = parents.get(a) else {
            continue;
        };
        for b in parent_ids.iter().skip(i + 1) {
            let Some(b_parents) = parents.get(b) else {
                continue;
            };
            if a_parents.intersection(b_parents).next().is_some() {
                siblings.entry(a.clone()).or_default().insert(b.clone());
                siblings.entry(b.clone()).or_default().insert(a.clone());
            }
        }
    }

    let mut sorted_people: Vec<&Person> = people.iter().collect();
    sorted_people.sort_by(|a, b| {
        is_founder_id(&b.agent_id)
            .cmp(&is_founder_id(&a.agent_id))
            .then_with(|| a.agent_id.cmp(&b.agent_id))
    });

    sorted_people
        .into_iter()
        .map(|person| LineageNode {
            agent_id: person.agent_id.clone(),
            badge: *badges
                .get(&person.agent_id)
                .unwrap_or(&ProviderBadgeKind::Native),
            alive: person.alive,
            age_years: person.age_years,
            parents: parents
                .get(&person.agent_id)
                .map(|s| s.iter().cloned().collect())
                .unwrap_or_default(),
            children: children
                .get(&person.agent_id)
                .map(|s| s.iter().cloned().collect())
                .unwrap_or_default(),
            siblings: siblings
                .get(&person.agent_id)
                .map(|s| s.iter().cloned().collect())
                .unwrap_or_default(),
            relationship_notes: notes
                .get(&person.agent_id)
                .map(|s| s.iter().cloned().collect())
                .unwrap_or_default(),
        })
        .collect()
}

/// One Phase 4b/5 industry or town summary card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndustryCategorySummary {
    pub title: &'static str,
    pub status: &'static str,
    pub lines: Vec<String>,
}

fn matching_events(economy: &Economy, keywords: &[&str]) -> usize {
    economy
        .events
        .iter()
        .filter(|entry| {
            let hay = format!("{} {}", entry.kind, entry.subject).to_ascii_lowercase();
            keywords.iter().any(|kw| hay.contains(kw))
        })
        .count()
}

fn matching_structures(economy: &Economy, keywords: &[&str]) -> usize {
    economy
        .structures
        .iter()
        .filter(|st| {
            let hay = st.recipe.to_ascii_lowercase();
            keywords.iter().any(|kw| hay.contains(kw))
        })
        .count()
}

/// Builds read-only summaries for Power, Petroleum, Town, Food, Timber, Payroll,
/// and Finance from `mk_island_api` projection types.
pub fn summarize_industry_and_town(
    world: &World,
    economy: &Economy,
    properties: &[Property],
) -> Vec<IndustryCategorySummary> {
    let alive_count = world.people.iter().filter(|p| p.alive).count();
    let asleep_count = world.people.iter().filter(|p| p.alive && p.asleep).count();
    let island_props = properties.iter().filter(|p| p.on_this_island).count();

    let power_events = matching_events(economy, &["power", "hydro", "solar", "electric", "grid"]);
    let petroleum_events = matching_events(
        economy,
        &["petroleum", "refinery", "diesel", "gas", "lpg", "crude"],
    );
    let petroleum_structures =
        matching_structures(economy, &["refinery", "petroleum", "gas", "well"]);
    let town_events = matching_events(economy, &["town", "enterprise", "job", "contract", "rent"]);
    let food_events = matching_events(
        economy,
        &[
            "food", "fish", "grain", "milk", "meat", "crop", "meal", "forage",
        ],
    );
    let timber_events = matching_events(
        economy,
        &["timber", "wood", "sawmill", "charcoal", "forest", "lumber"],
    );
    let timber_structures = matching_structures(economy, &["sawmill", "shed", "cabin", "house"]);
    let payroll_events = matching_events(economy, &["payroll", "wage", "salary", "dividend"]);
    let finance_events = matching_events(
        economy,
        &[
            "transfer", "sale", "mortgage", "tax", "loan", "bank", "utility",
        ],
    );

    vec![
        IndustryCategorySummary {
            title: "Power",
            status: if world.estate.battery_capacity_kwh > 0.0 {
                "Active"
            } else {
                "Projection partial"
            },
            lines: vec![
                format!(
                    "Estate battery: {:.2} / {:.2} kWh",
                    world.estate.battery_charge_kwh, world.estate.battery_capacity_kwh
                ),
                format!("Power ledger events: {power_events}"),
            ],
        },
        IndustryCategorySummary {
            title: "Petroleum",
            status: if petroleum_events > 0 || petroleum_structures > 0 {
                "Active"
            } else {
                "Projection partial"
            },
            lines: vec![
                format!("Estate fuel reserve: {:.2} L", world.estate.fuel_litres),
                format!(
                    "Refinery/field structures: {petroleum_structures}, events: {petroleum_events}"
                ),
            ],
        },
        IndustryCategorySummary {
            title: "Town",
            status: "Active",
            lines: vec![
                format!(
                    "Inhabitants: {} total ({alive_count} alive, {asleep_count} asleep)",
                    world.people.len()
                ),
                format!(
                    "Island properties: {island_props}, structures: {}, town events: {town_events}",
                    economy.structures.len()
                ),
            ],
        },
        IndustryCategorySummary {
            title: "Food",
            status: if world.stocks.food_shortfalls == 0 {
                "Nominal"
            } else {
                "Shortfall alert"
            },
            lines: vec![
                format!("Food shortfalls: {}", world.stocks.food_shortfalls),
                format!(
                    "Material carbon stock: {:.2} kg C, food events: {food_events}",
                    world.stocks.material_carbon_kg
                ),
            ],
        },
        IndustryCategorySummary {
            title: "Timber",
            status: "Active",
            lines: vec![
                format!(
                    "Estate stems: {} ({:.1} kg C patch, {:.1} kg C island biomass)",
                    world.land.trees, world.land.patch_carbon_kgc, world.land.island_biomass_kgc
                ),
                format!("Timber/build structures: {timber_structures}, events: {timber_events}"),
            ],
        },
        IndustryCategorySummary {
            title: "Payroll",
            status: if payroll_events > 0 {
                "Active"
            } else {
                "Awaiting wire projection"
            },
            lines: vec![
                format!("Payroll/dividend events recorded: {payroll_events}"),
                "Run cadence: fortnightly when town enterprises are active".to_string(),
            ],
        },
        IndustryCategorySummary {
            title: "Finance",
            status: "Active",
            lines: vec![
                format!(
                    "Conservation audits closed: {}, material water: {:.2} kg (shortfalls: {})",
                    world.stocks.audits_closed,
                    world.stocks.material_water_kg,
                    world.stocks.water_shortfalls
                ),
                format!(
                    "Economy events: {} (finance: {finance_events}, snapshot tick {})",
                    economy.events.len(),
                    world.economy_at_tick
                ),
            ],
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use mk_island_api::{ConversationLine, EconomyEntry, Estate, Land, Stocks, Structure};

    fn sample_person(agent_id: &str, age_years: f64) -> Person {
        Person {
            agent_id: agent_id.to_string(),
            alive: true,
            asleep: false,
            age_years,
            space: None,
            position_m: None,
            cell: Some((10, 12)),
            body_carbon_kg: Some(12.0),
            height_m: 1.70,
            physique: None,
            vocation: None,
            cognition_provider: None,
            parent_ids: Vec::new(),
        }
    }

    #[test]
    fn native_and_external_badge_classification_and_secret_scrubbing() {
        let gem_d = sample_person("Gem-D", 25.0);
        let badge_founder = classify_provider_badge(&gem_d, None);
        assert_eq!(badge_founder.kind, ProviderBadgeKind::Native);
        assert_eq!(badge_founder.label, "Native");

        let mut wired_external = sample_person("Ext-Agent", 24.0);
        wired_external.cognition_provider = Some("External".to_string());
        let badge_wired = classify_provider_badge(&wired_external, None);
        assert_eq!(badge_wired.kind, ProviderBadgeKind::External);
        assert_eq!(badge_wired.label, "External");

        let guest = sample_person("Piko", 5.0);
        let ext_detail = human_inspector::Person {
            sections: vec![human_inspector::Section {
                id: "identity".to_string(),
                title: "Identity".to_string(),
                blurb: String::new(),
                readings: vec![human_inspector::Reading {
                    label: "Cognition provider".to_string(),
                    value: "External (acct-baby) Bearer super-secret-token".to_string(),
                    detail: None,
                    meter: None,
                }],
            }],
            whereabouts: None,
            records_at_tick: Some(10),
            tick: Some(10),
        };
        let badge_ext = classify_provider_badge(&guest, Some(&ext_detail));
        assert_eq!(badge_ext.kind, ProviderBadgeKind::External);
        assert_eq!(badge_ext.label, "External");
        assert!(!badge_ext.detail.contains("super-secret-token"));
        assert!(badge_ext.detail.contains("[REDACTED]"));

        let fallback = classify_provider_badge(&guest, None);
        assert_eq!(fallback.kind, ProviderBadgeKind::Native);

        let scrubbed = sanitize_inspector_text("ok\nMK_STORAGE_KEY=deadbeef");
        assert!(!scrubbed.contains("deadbeef"));
        assert!(!scrubbed.contains('\n'));
    }

    #[test]
    fn lineage_tree_extracts_founders_family_and_conversation_edges_deterministically() {
        let people = vec![
            sample_person("Piko", 3.0),
            sample_person("Gem-K", 25.0),
            sample_person("Tama", 6.0),
            sample_person("Gem-D", 25.0),
        ];
        let piko_detail = human_inspector::Person {
            sections: vec![human_inspector::Section {
                id: "family".to_string(),
                title: "Family".to_string(),
                blurb: String::new(),
                readings: vec![
                    human_inspector::Reading {
                        label: "Parents".to_string(),
                        value: "Gem-D, Gem-K".to_string(),
                        detail: None,
                        meter: None,
                    },
                    human_inspector::Reading {
                        label: "Siblings".to_string(),
                        value: "Tama".to_string(),
                        detail: None,
                        meter: None,
                    },
                ],
            }],
            whereabouts: None,
            records_at_tick: None,
            tick: None,
        };
        let conversations = vec![Conversation {
            tick: 5,
            last_tick: 6,
            relationship: "parent and child".to_string(),
            lines: vec![
                ConversationLine {
                    speaker_id: "Gem-D".to_string(),
                    speaker_name: "Gem-D".to_string(),
                    text: "Good morning".to_string(),
                },
                ConversationLine {
                    speaker_id: "Piko".to_string(),
                    speaker_name: "Piko".to_string(),
                    text: "Morning".to_string(),
                },
            ],
            lines_said: 2,
        }];

        let tree = build_lineage_tree(&people, Some(("Piko", &piko_detail)), &conversations);
        let ids: Vec<&str> = tree.iter().map(|n| n.agent_id.as_str()).collect();
        assert_eq!(ids, vec!["Gem-D", "Gem-K", "Piko", "Tama"]);

        let piko = tree.iter().find(|n| n.agent_id == "Piko").unwrap();
        assert_eq!(piko.parents, vec!["Gem-D".to_string(), "Gem-K".to_string()]);
        assert_eq!(piko.siblings, vec!["Tama".to_string()]);
        assert!(piko
            .relationship_notes
            .contains(&"Parent-child bond observed".to_string()));

        let gem_d = tree.iter().find(|n| n.agent_id == "Gem-D").unwrap();
        assert_eq!(gem_d.children, vec!["Piko".to_string()]);
    }

    #[test]
    fn industry_and_town_summaries_cover_all_seven_categories_with_fallbacks() {
        let world = World {
            running: true,
            people: vec![sample_person("Gem-D", 25.0), sample_person("Piko", 3.0)],
            estate: Estate {
                battery_charge_kwh: 12.5,
                battery_capacity_kwh: 20.0,
                fuel_litres: 150.0,
                ..Default::default()
            },
            land: Land {
                trees: 120,
                patch_carbon_kgc: 4_200.0,
                island_biomass_kgc: 98_000.0,
                ..Default::default()
            },
            stocks: Stocks {
                human_carbon_kg: 24.0,
                material_carbon_kg: 310.0,
                material_water_kg: 95.0,
                audits_closed: 42,
                food_shortfalls: 0,
                water_shortfalls: 0,
            },
            economy_at_tick: 120,
            ..Default::default()
        };
        let economy = Economy {
            resource_nodes: 0,
            structures: vec![Structure {
                id: 1,
                cell: (5, 5),
                recipe: "Sawmill".to_string(),
                material_cost: 100,
            }],
            events: vec![
                EconomyEntry {
                    tick: 10,
                    by: "Gem-D".to_string(),
                    kind: "RefineryDiesel".to_string(),
                    subject: "Diesel".to_string(),
                    quantity: 20,
                },
                EconomyEntry {
                    tick: 11,
                    by: "Gem-K".to_string(),
                    kind: "Payroll".to_string(),
                    subject: "Foundry".to_string(),
                    quantity: 1,
                },
            ],
        };

        let summaries = summarize_industry_and_town(&world, &economy, &[]);
        let titles: Vec<&str> = summaries.iter().map(|s| s.title).collect();
        assert_eq!(
            titles,
            vec![
                "Power",
                "Petroleum",
                "Town",
                "Food",
                "Timber",
                "Payroll",
                "Finance"
            ]
        );
        assert_eq!(summaries[0].status, "Active");
        assert_eq!(summaries[1].status, "Active");
        assert_eq!(summaries[5].status, "Active");
    }
}
