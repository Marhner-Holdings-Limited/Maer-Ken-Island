# ADR 0001 · Enforce Cargo dependency direction

**Decision:** Keep the existing app/crate split and check allowed local Cargo dependencies in the [repository gate](../../../scripts/check-repository.py). Test-only edges cannot be promoted to production or build edges without review.

**Why:** The workspace already isolates wire types, simulation and adapters. Moving packages during concurrent simulation and gateway work would create risk without fixing a proven defect. Enforcing edges prevents architectural regression at the existing seam.

**Consequences:** Adding a package or path dependency requires a policy review and package README. Cargo still owns resolution and cycle validation. Retain the existing Bevy transitive check. This gate does not enforce module imports or certify gateway integration; see the [approved hybrid architecture](../../agent-world/HYBRID_CIVILISATION.md).
