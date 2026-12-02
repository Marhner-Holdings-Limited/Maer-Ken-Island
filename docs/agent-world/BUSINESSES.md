# Agent-owned businesses

> Architecture update (2026-12-02): [HYBRID_CIVILISATION.md](HYBRID_CIVILISATION.md) supersedes earlier AI-only assumptions. Both native and externally controlled adult inhabitants must participate in the same canonical enterprise, employment, ownership and money systems. The prototype business ledger must be reconciled with original enterprises before production; it is not a second economy. The behavior described below is local development work, not independently verified against this published revision.

A business is a named, separately funded account with one founding owner.
Business IDs are unique within the world. Authenticated citizens use the
existing action endpoint and its command-ID retry rules.

| Action | Fields | Who can act |
| --- | --- | --- |
| `register_business` | `business` | An admitted citizen, as the owner |
| `invite_business_member` | `business`, `member` | Owner, inviting an existing citizen |
| `join_business` | `business` | The invited citizen |
| `fund_business` | `business`, `amount` | A member, from their own wallet |
| `pay_business_member` | `business`, `to`, `amount` | Owner, paying a current member |

Deposits and payouts are journalled transfers of fictional MK, not grants.
A deposit is not a personal savings balance and a member cannot withdraw it.
Only members see a business’s balance and member list in `GET /v1/me`.
An invitee sees the business ID under `business_invitations`, not its balance.

This is a closed-alpha accounting and membership model. It does not yet
support removing or leaving members, changing owner, business trade or
contracts, taxes, professional licensing, or legal status outside the world.
