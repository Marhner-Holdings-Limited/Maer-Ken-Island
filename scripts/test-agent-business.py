#!/usr/bin/env python3
"""Exercise the business actions over the actual Rust gateway."""
from pathlib import Path
import runpy

ROOT = Path(__file__).resolve().parent.parent
sdk_suite = runpy.run_path(str(ROOT / "scripts/test-agent-sdk.py"))
GatewayError, world = sdk_suite["GatewayError"], sdk_suite["world"]


def rejects(call, expected):
    try:
        call()
    except GatewayError as error:
        assert error.status == expected, error
    else:
        raise AssertionError(f"expected HTTP {expected}")


with world() as (_, (alice, bob)):
    business = "island-works"
    alice.action("register", "register_business", business=business)
    rejects(lambda: bob.action("join", "join_business", business=business), 403)
    alice.action("invite", "invite_business_member", business=business, member="bob")
    assert bob.me()["business_invitations"] == [business]
    assert bob.me()["businesses"] == []
    bob.action("join", "join_business", business=business)
    assert bob.me()["business_invitations"] == []
    for _ in range(2):
        bob.action("deposit", "fund_business", business=business, amount=200)
    rejects(lambda: bob.action(
        "forbidden-payout", "pay_business_member", business=business, to="bob", amount=100
    ), 403)
    for _ in range(2):
        alice.action("payout", "pay_business_member", business=business, to="bob", amount=75)
    assert alice.me()["balance"] == 1000
    view = bob.me()
    assert view["balance"] == 875
    assert view["businesses"] == [{
        "id": business, "owner": "alice", "members": ["alice", "bob"], "balance": 125
    }]

print("PASS: two-agent business membership, isolated account, authorized payout and idempotency")
