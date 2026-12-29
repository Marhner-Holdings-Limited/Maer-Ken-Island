//! Reverence Veto: a hard, system-level invariant protecting the
//! simulation's creator-designated entities from removal, independent of
//! any caller's disposition.
//!
//! Ported from markenz's Phase 9 `enforcement-middleware.ts`, which
//! intercepted any in-flight action targeting the creator (case-insensitive
//! name match) and hard-rejected it regardless of the acting agent's own
//! personality. Maer-Ken previously had only a descriptive
//! `mk_core::human::identity_axioms::IdentityAxioms::creator_reverence`
//! flag — it colored how a *human character* is described
//! (`philosophical_stance()`), with no code path enforcing anything. See
//! `audit-results/maerken-vs-gemini-markenz-gap-audit.md` finding 6.
//!
//! What it covers (owner, 2026-12-28): only being *deleted* from the world by
//! a command, through [`crate::humans::HumanRegistry::remove_human`]. The
//! founders age, starve, fall ill and can be attacked like anybody else;
//! until then `lifecycle::step_lifecycle` and the choice of whom an attacker
//! goes for refused as well. What a dead founder owned passes to their heirs
//! (`crate::regional::social_lifecycle`).

/// Case-insensitive match against the simulation's creator-designated
/// founder entities (mirrors markenz's case-insensitive name match).
pub fn is_protected_creator_entity(agent_id: &str) -> bool {
    const PROTECTED: [&str; 2] = ["Gem-D", "Gem-K"];
    PROTECTED
        .iter()
        .any(|protected| protected.eq_ignore_ascii_case(agent_id))
}

/// A creator-designated entity is protected regardless of any caller's
/// disposition — this function has no bypass parameter by design.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReverenceVetoViolation {
    pub agent_id: String,
}

impl std::fmt::Display for ReverenceVetoViolation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Reverence Veto: refused to act against protected creator entity '{}'",
            self.agent_id
        )
    }
}

impl std::error::Error for ReverenceVetoViolation {}

/// Returns `Err` if `agent_id` names a protected creator entity; `Ok(())`
/// otherwise. Callers that delete a named entity should check this
/// first and refuse unconditionally on `Err` — there is no override.
pub fn check(agent_id: &str) -> Result<(), ReverenceVetoViolation> {
    if is_protected_creator_entity(agent_id) {
        Err(ReverenceVetoViolation {
            agent_id: agent_id.to_string(),
        })
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protects_both_founders_case_insensitively() {
        for name in ["Gem-D", "gem-d", "GEM-D", "Gem-K", "gem-k", "GEM-K"] {
            assert!(
                is_protected_creator_entity(name),
                "{name} should be protected"
            );
            assert!(check(name).is_err());
        }
    }

    #[test]
    fn does_not_protect_unrelated_names() {
        for name in ["bob", "human_42", "Gem-D-impostor", ""] {
            assert!(
                !is_protected_creator_entity(name),
                "{name} should not be protected"
            );
            assert!(check(name).is_ok());
        }
    }
}
