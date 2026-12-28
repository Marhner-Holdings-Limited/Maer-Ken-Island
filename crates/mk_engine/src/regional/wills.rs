//! Wills, and who inherits (owner, 2026-12-28; D71).
//!
//! Nobody writes a will for anybody. Whoever has something to leave sits down
//! to it in their own time and leaves it to the people they are close to. Who
//! dies without one leaves it as New Zealand's Administration Act 1969, s 77,
//! says. Either way somebody looks after the estate for six months, and then
//! it is shared out ([`IslandLife::settle_estates_that_are_due`]).
//!
//! The figures are in `fixtures/reference/industry/estates.json`.

use mk_core::human::HumanStatus;
use serde::{Deserialize, Serialize};

use super::economy::island::FOUNDERS;
use super::economy::money::{split, Cents, Holder, CENTS_PER_DOLLAR};
use super::embodiment::CognitionProvider;
use super::life::{IslandLife, IslandLifeError};
use crate::humans::bonds::CLOSE_FRIEND_H;
use crate::humans::character::CONSCIENTIOUSNESS;

/// What a partner gets before the rest is divided, where there is no will and
/// there are children or parents.
pub const PARTNERS_FIRST_CENTS: Cents = 155_000 * CENTS_PER_DOLLAR;
/// A partner's share of the rest beside children, and beside parents.
pub const PARTNERS_SHARE_BESIDE_CHILDREN: f64 = 1.0 / 3.0;
pub const PARTNERS_SHARE_BESIDE_PARENTS: f64 = 2.0 / 3.0;
/// How long an estate is looked after before it is shared out: six months.
pub const SHARED_OUT_AFTER_S: u64 = 6 * 365 * 86_400 / 12;
/// Money below which people do not bother with a will: the estate that need
/// not go to the High Court. That it is where people start to is a choice.
pub const SOMETHING_TO_LEAVE_CENTS: Cents = 40_000 * CENTS_PER_DOLLAR;

/// Making a will takes an hour, somebody of usual conscientiousness who needs
/// one gets round to it in about a month, twice as fast for each standard
/// deviation above that, and looks at it again after a year. All choices.
pub const WRITING_S: f64 = 3_600.0;
const GETS_ROUND_TO_IT_A_DAY: f64 = 1.0 / 30.0;
/// Hours a day somebody is awake and not seeing to their body or out on an
/// errand: Gem-D over a fortnight on a small island (2026-12-28), 46 of 336.
const FREE_HOURS_A_DAY: f64 = 3.3;
const LOOKED_AT_AGAIN_AFTER_S: u64 = 365 * 86_400;
const WILL_EPOCH: u32 = 0x5749_4C4C;

/// What somebody wants done with what they have when they die.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Wishes {
    /// Who looks after the estate and shares it out.
    pub executor: String,
    /// Who gets it, and how much of the whole each.
    pub shares: Vec<(String, f64)>,
}

/// Wishes, signed before two adults who get nothing by them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Will {
    pub made_s: u64,
    pub wishes: Wishes,
    pub witnesses: [String; 2],
}

/// Who gets what of an estate.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Inheritance {
    /// Money off the top, and whose it is.
    pub first_cents: Cents,
    pub first_to: Vec<(String, f64)>,
    /// How everything else is divided. Partners come first.
    pub shares: Vec<(String, f64)>,
}

impl Inheritance {
    pub fn heirs(&self) -> Vec<String> {
        self.shares.iter().map(|(id, _)| id.clone()).collect()
    }

    /// How `cents` is divided.
    pub fn money(&self, cents: Cents) -> Vec<(String, Cents)> {
        let first = if self.first_to.is_empty() {
            0
        } else {
            self.first_cents.min(cents)
        };
        let mut parts = split(first, &self.first_to);
        parts.extend(split(cents - first, &self.shares));
        parts.retain(|(_, part)| *part > 0);
        parts
    }
}

/// The people closest to somebody by blood or partnership, still living.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Family {
    pub partners: Vec<String>,
    pub children: Vec<String>,
    pub parents: Vec<String>,
    pub siblings: Vec<String>,
}

fn equally(ids: &[String], of: f64) -> Vec<(String, f64)> {
    let each = of / ids.len() as f64;
    ids.iter().map(|id| (id.clone(), each)).collect()
}

/// Who inherits where there is no will. Nobody, if there is no family.
pub(super) fn without_a_will(family: &Family) -> Inheritance {
    let Family {
        partners,
        children,
        parents,
        siblings,
    } = family;
    let beside = if children.is_empty() {
        (parents, PARTNERS_SHARE_BESIDE_PARENTS)
    } else {
        (children, PARTNERS_SHARE_BESIDE_CHILDREN)
    };
    if partners.is_empty() {
        let next = [children, parents, siblings]
            .into_iter()
            .find(|ids| !ids.is_empty());
        return Inheritance {
            shares: next.map_or_else(Vec::new, |ids| equally(ids, 1.0)),
            ..Default::default()
        };
    }
    if beside.0.is_empty() {
        return Inheritance {
            shares: equally(partners, 1.0),
            ..Default::default()
        };
    }
    let mut shares = equally(partners, beside.1);
    shares.extend(equally(beside.0, 1.0 - beside.1));
    Inheritance {
        first_cents: PARTNERS_FIRST_CENTS,
        first_to: equally(partners, 1.0),
        shares,
    }
}

impl IslandLife {
    fn lives(&self, id: &str) -> bool {
        self.humans
            .registry
            .get_human(id)
            .is_some_and(|h| matches!(h.profile.status, HumanStatus::Alive))
    }

    fn is_native(&self, id: &str) -> bool {
        matches!(
            self.embodiments.cognition_provider(id),
            CognitionProvider::Native
        )
    }

    /// `id`'s living family, of those `may` lets in.
    pub(super) fn family_of(&self, id: &str, may: impl Fn(&str) -> bool) -> Family {
        let mut family = Family::default();
        let Some(human) = self.humans.registry.get_human(id) else {
            return family;
        };
        let may = |other: &str| other != id && self.lives(other) && may(other);
        // The founders came as a couple.
        let [d, k] = FOUNDERS;
        let came_with = if id == d {
            Some(k)
        } else if id == k {
            Some(d)
        } else {
            None
        };
        let promised = self.social_lifecycle.partners_of(id);
        let bonded = human.pair_bond.as_deref();
        for partner in promised.into_iter().chain(bonded).chain(came_with) {
            if may(partner) && !family.partners.iter().any(|p| p == partner) {
                family.partners.push(partner.to_string());
            }
        }
        let parents = human.parent_agent_ids().map(|(f, m)| [f, m]);
        for parent in parents.iter().flatten() {
            if may(parent) && !family.parents.contains(parent) {
                family.parents.push(parent.clone());
            }
        }
        for other in self.humans.registry.iter() {
            let Some((father, mother)) = other.parent_agent_ids() else {
                continue;
            };
            let other = other.agent_id();
            if !may(other) {
                continue;
            }
            if father == id || mother == id {
                family.children.push(other.to_string());
            } else if parents
                .iter()
                .flatten()
                .any(|p| *p == father || *p == mother)
            {
                family.siblings.push(other.to_string());
            }
        }
        family.partners.sort();
        family.children.sort();
        family.siblings.sort();
        family
    }

    /// Who inherits from `id`: whoever their will names who is still alive, or
    /// their family by law where there is no will or nobody in it lives. An
    /// outside agent that comes back in a new body never inherits from its
    /// old one.
    pub fn who_inherits(&self, id: &str) -> Inheritance {
        let account = self
            .embodiments
            .binding_by_inhabitant(id)
            .map(|b| b.account_id.clone());
        let may = |heir: &str| self.is_eligible_living_heir(heir, id, account.as_deref());
        if let Some(will) = self.society.wills.get(id) {
            let mut shares = will.wishes.shares.clone();
            shares.retain(|(heir, _)| may(heir));
            let whole: f64 = shares.iter().map(|(_, share)| share).sum();
            if whole > 0.0 {
                for (_, share) in &mut shares {
                    *share /= whole;
                }
                return Inheritance {
                    shares,
                    ..Default::default()
                };
            }
        }
        without_a_will(&self.family_of(id, may))
    }

    /// Who acts for `id` in business: themselves; a living parent of a child;
    /// and for the dead, until the estate is shared out, the executor of
    /// their will, or else the first grown heir.
    pub fn acts_for(&self, id: &str) -> Option<String> {
        if self.is_a_living_adult(id) {
            return Some(id.to_string());
        }
        let human = self.humans.registry.get_human(id)?;
        if self.lives(id) {
            let (father, mother) = human.parent_agent_ids()?;
            return [father, mother]
                .into_iter()
                .find(|p| self.is_a_living_adult(p));
        }
        if self.social_lifecycle.settled_estates.contains_key(id) {
            return None;
        }
        let executor = self
            .society
            .wills
            .get(id)
            .map(|w| w.wishes.executor.clone());
        executor
            .into_iter()
            .chain(self.who_inherits(id).heirs())
            .find(|heir| self.is_a_living_adult(heir))
    }

    /// What `id` would want, going by who they are close to: their partner
    /// and children always, the children alike, and close friends besides,
    /// the more so the more they feel for other people. Everybody by the time
    /// they have had together. `None` if there is no grown-up among them to
    /// see to it.
    pub fn own_wishes(&self, id: &str) -> Option<Wishes> {
        let human = self.humans.registry.get_human(id)?;
        let hours = |other: &str| human.time_together.get(other).copied().unwrap_or(0.0);
        let family = self.family_of(id, |_| true);
        let mut dear: Vec<(String, f64)> = Vec::new();
        for partner in &family.partners {
            dear.push((partner.clone(), hours(partner).max(CLOSE_FRIEND_H)));
        }
        let each = family.children.iter().map(|c| hours(c));
        let each = each.fold(CLOSE_FRIEND_H, f64::max);
        dear.extend(family.children.iter().map(|c| (c.clone(), each)));
        let feeling = f64::from(human.profile.temperament_matrix.empathy).clamp(0.0, 1.0);
        for (other, hours) in &human.time_together {
            let known = dear.iter().any(|(named, _)| named == other);
            let weight = hours * feeling;
            if *hours >= CLOSE_FRIEND_H && weight > 0.0 && !known && self.lives(other) {
                dear.push((other.clone(), weight));
            }
        }
        // The closest grown-up sees to it.
        let mut executor: Option<&(String, f64)> = None;
        for one in &dear {
            if self.is_a_living_adult(&one.0) && executor.is_none_or(|best| one.1 > best.1) {
                executor = Some(one);
            }
        }
        let executor = executor?.0.clone();
        let whole: f64 = dear.iter().map(|(_, weight)| weight).sum();
        for (_, weight) in &mut dear {
            *weight /= whole;
        }
        Some(Wishes {
            executor,
            shares: dear,
        })
    }

    fn has_something_to_leave(&self, id: &str) -> bool {
        let holder = Holder::Person(id.to_string());
        self.society.parcels.values().any(|p| p.owner_id == id)
            || self.money.as_ref().is_some_and(|m| {
                m.owns_a_business(&holder) || m.ledger.balance(&holder) >= SOMETHING_TO_LEAVE_CENTS
            })
    }

    /// Whether `id`'s will no longer fits: somebody in it has died, a partner
    /// or child is not in it, or it is a year old.
    fn will_is_out_of_date(&self, id: &str, will: &Will) -> bool {
        let named = |other: &String| will.wishes.shares.iter().any(|(who, _)| who == other);
        let family = self.family_of(id, |_| true);
        self.sim_time_s >= will.made_s + LOOKED_AT_AGAIN_AFTER_S
            || !self.lives(&will.wishes.executor)
            || will.wishes.shares.iter().any(|(who, _)| !self.lives(who))
            || !family.partners.iter().chain(&family.children).all(named)
    }

    /// Whoever has something to leave and no will that fits gets round to it
    /// sooner or later. Asked once an hour.
    pub(super) fn take_up_wills(&mut self) -> Result<(), IslandLifeError> {
        let mut ready = Vec::new();
        for human in self.humans.registry.iter() {
            let id = human.agent_id();
            if !self.is_a_living_adult(id)
                || !self.has_something_to_leave(id)
                || !self.is_free_for_a_duty(id)
            {
                continue;
            }
            let will = self.society.wills.get(id);
            if will.is_some_and(|will| !self.will_is_out_of_date(id, will)) {
                continue;
            }
            let careful = CONSCIENTIOUSNESS.deviations(f64::from(
                human.profile.temperament_matrix.conscientiousness,
            ));
            let draw = self.rng.gen_f64_01(mk_core::rng::RngKey::new(
                mk_core::rng::SubsystemId::Humans,
                human.profile.human_id.0 as u32,
                WILL_EPOCH,
                self.tick,
            ));
            if draw < GETS_ROUND_TO_IT_A_DAY * careful.exp2() / FREE_HOURS_A_DAY {
                if let Some(wishes) = self.own_wishes(id) {
                    ready.push((id.to_string(), wishes));
                }
            }
        }
        for (inhabitant_id, wishes) in ready {
            self.submit_native_timed_action(super::actions::NativeTimedActionCommand {
                inhabitant_id,
                request: super::actions::TimedActionRequest::MakeWill { wishes },
            })
            .map_err(|e| IslandLifeError::Audit(e.to_string()))?;
        }
        Ok(())
    }

    /// What is wrong with `wishes` as `id`'s will, if anything.
    pub(super) fn wrong_with_the_wishes(&self, id: &str, wishes: &Wishes) -> Option<&'static str> {
        let whole: f64 = wishes.shares.iter().map(|(_, share)| share).sum();
        let mut named: Vec<&String> = wishes.shares.iter().map(|(who, _)| who).collect();
        named.sort();
        named.dedup();
        if named.len() != wishes.shares.len() || named.iter().any(|who| *who == id) {
            Some("names somebody twice, or whoever makes it")
        } else if wishes.shares.iter().any(|(who, share)| {
            !share.is_finite() || *share <= 0.0 || self.humans.registry.get_human(who).is_none()
        }) || (whole - 1.0).abs() > 1e-9
        {
            Some("does not share out the whole among people of the island")
        } else if wishes.executor == id || !self.is_a_living_adult(&wishes.executor) {
            Some("needs a living adult as executor")
        } else {
            None
        }
    }

    /// `id` signs before the two people they know best of those who are awake,
    /// grown and get nothing by it, nor does their partner. False, and no
    /// will, if there are not two.
    pub(super) fn sign_will(&mut self, id: &str, wishes: Wishes) -> bool {
        if self.wrong_with_the_wishes(id, &wishes).is_some() {
            return false;
        }
        let gets = |who: &str| wishes.shares.iter().any(|(named, _)| named == who);
        let Some(maker) = self.humans.registry.get_human(id) else {
            return false;
        };
        let mut witnesses: Vec<(f64, String)> = self
            .humans
            .registry
            .iter()
            .filter(|h| {
                let who = h.agent_id();
                who != id
                    && !h.circadian.asleep
                    && self.is_a_living_adult(who)
                    && self.is_native(who)
                    && !gets(who)
                    && !self
                        .family_of(who, |_| true)
                        .partners
                        .iter()
                        .any(|p| gets(p))
            })
            .map(|h| {
                let known = maker.time_together.get(h.agent_id()).copied();
                (known.unwrap_or(0.0), h.agent_id().to_string())
            })
            .collect();
        witnesses.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        let mut witnesses = witnesses.into_iter().map(|(_, who)| who);
        let (Some(first), Some(second)) = (witnesses.next(), witnesses.next()) else {
            return false;
        };
        self.society.wills.insert(
            id.to_string(),
            Will {
                made_s: self.sim_time_s,
                wishes,
                witnesses: [first, second],
            },
        );
        true
    }

    /// Share out every estate that has been looked after for six months.
    pub fn settle_estates_that_are_due(&mut self) -> Result<(), IslandLifeError> {
        let due: Vec<String> = self
            .society
            .estates
            .values()
            .filter(|e| self.sim_time_s >= e.died_s + SHARED_OUT_AFTER_S)
            .map(|e| e.deceased_id.clone())
            .filter(|id| !self.social_lifecycle.settled_estates.contains_key(id))
            .collect();
        for id in due {
            self.settle_deceased_estate(&id)
                .map_err(|e| IslandLifeError::Audit(e.to_string()))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::validation::{default_reference_dir, ReferenceDomain, ReferenceLibrary};

    fn ids(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    #[test]
    fn the_figures_are_the_reference_packs() {
        let library = ReferenceLibrary::load(&default_reference_dir()).unwrap();
        let point = |key: &str| {
            let item = library.item(ReferenceDomain::Industry, key);
            item.and_then(|i| i.point()).unwrap()
        };
        let dollars = |cents: Cents| (cents / CENTS_PER_DOLLAR) as f64;
        assert_eq!(
            dollars(PARTNERS_FIRST_CENTS),
            point("partners_first_dollars")
        );
        assert_eq!(
            PARTNERS_SHARE_BESIDE_CHILDREN,
            point("partners_share_beside_children")
        );
        assert_eq!(
            PARTNERS_SHARE_BESIDE_PARENTS,
            point("partners_share_beside_parents")
        );
        assert_eq!(
            SHARED_OUT_AFTER_S as f64 / (365.0 * 86_400.0 / 12.0),
            point("months_before_sharing_out")
        );
        assert_eq!(dollars(SOMETHING_TO_LEAVE_CENTS), point("small_estate"));
    }

    #[test]
    fn the_law_divides_an_estate_without_a_will() {
        let mut family = Family {
            partners: ids(&["p"]),
            children: ids(&["a", "b"]),
            parents: ids(&["m"]),
            siblings: ids(&["s"]),
        };
        // $455,000: $155,000 and a third of $300,000, and $100,000 a child.
        let money = |family: &Family| {
            let mut got = std::collections::BTreeMap::new();
            for (id, cents) in without_a_will(family).money(45_500_000) {
                *got.entry(id).or_insert(0) += cents;
            }
            got.into_iter().collect::<Vec<_>>()
        };
        let whole = |parts: &[(String, Cents)]| parts.iter().map(|p| p.1).sum::<Cents>();
        let near = |parts: &[(String, Cents)], want: &[(&str, Cents)]| {
            assert_eq!(whole(parts), 45_500_000);
            assert_eq!(parts.len(), want.len(), "{parts:?}");
            for (got, want) in parts.iter().zip(want) {
                assert!(got.0 == want.0 && (got.1 - want.1).abs() <= 2, "{parts:?}");
            }
        };
        let thirds = [("a", 10_000_000), ("b", 10_000_000), ("p", 25_500_000)];
        near(&money(&family), &thirds);
        family.children.clear();
        near(&money(&family), &[("m", 10_000_000), ("p", 35_500_000)]);
        family.parents.clear();
        near(&money(&family), &[("p", 45_500_000)]);
        family.partners.clear();
        near(&money(&family), &[("s", 45_500_000)]);
        family.siblings.clear();
        assert!(without_a_will(&family).heirs().is_empty());
        // A small estate is all the partner's.
        family.partners = ids(&["p"]);
        family.children = ids(&["a"]);
        let small = without_a_will(&family).money(9_000_000);
        assert_eq!(small, [("p".to_string(), 9_000_000)]);
    }
}
