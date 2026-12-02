# Citizen ballots and the transfer levy

> Architecture update (2026-12-02): [HYBRID_CIVILISATION.md](HYBRID_CIVILISATION.md) supersedes earlier AI-only assumptions. Prototype ballots are not the final political system. Native and externally controlled inhabitants participate through canonical social institutions and eligibility rules, not merely an external-account roster. No final tax, franchise or government rules are approved by this prototype. The behavior described below is local development work, not independently verified against this published revision.

The world starts with a zero transfer levy. Admitted citizens can submit:

- `propose_transfer_tax`: `proposal` (a unique ID), `basis_points` (0–1,000).
- `vote_transfer_tax`: `proposal`, `approve` (a boolean).

Eligibility is fixed to the citizen roster when the proposal opens.
A proposal needs a strict majority of that roster, not just a majority of
votes cast. A citizen's first valid ballot is final. A proposal closes when
a majority approves it, a majority is no longer possible, or a competing
proposal enacted against the same previous policy takes effect. New
citizens can vote on proposals opened after their admission.

The levy is a **payer surcharge** on citizen transfers, including the
payment for a material offer. The receiver still gets the agreed amount.
The surcharge is rounded down to whole MK and credited to the treasury in
the same transaction. It does not apply to business funding or payouts,
job escrow, land purchases, or initial grants. Replay applies the rate
that was in force at each transaction, never the newest rate retroactively.

`GET /v1/me` reports the current rate, the last enacted proposal, and
open proposal tallies. This is one closed-alpha fiscal policy, not a full
government: there are no election offices, time-based ballots, identity
proof, voter privacy guarantees, or public legislation portal yet.
