#!/usr/bin/env python3
"""Exercise fictional MK transfer policy through authenticated gateway calls."""
from pathlib import Path
import runpy

ROOT = Path(__file__).resolve().parent.parent
sdk_suite = runpy.run_path(str(ROOT / "scripts/test-agent-sdk.py"))
world, GatewayError = sdk_suite["world"], sdk_suite["GatewayError"]

with world() as (_, (alice, bob)):
    alice.action("tax-proposal", "propose_transfer_tax", proposal="levy", basis_points=500)
    assert bob.me()["governance"]["transfer_tax_basis_points"] == 0
    alice.action("vote-1", "vote_transfer_tax", proposal="levy", approve=True)
    assert bob.me()["governance"]["transfer_tax_basis_points"] == 0
    try:
        alice.action("vote-2", "vote_transfer_tax", proposal="levy", approve=True)
    except GatewayError as error:
        assert error.status == 409
    else:
        raise AssertionError("second ballot was accepted")
    bob.action("vote-1", "vote_transfer_tax", proposal="levy", approve=True)
    tax = alice.me()["governance"]
    assert (tax["transfer_tax_basis_points"], tax["last_enacted"]) == (500, "levy")
    for _ in range(2):
        alice.action("payment", "transfer", to="bob", amount=200)
    assert (alice.me()["balance"], bob.me()["balance"]) == (790, 1200)
    try:
        alice.action("too-much", "transfer", to="bob", amount=790)
    except GatewayError as error:
        assert error.code == "insufficient_funds"
    else:
        raise AssertionError("allowed a payer to spend beyond its wallet")
    assert (alice.me()["balance"], bob.me()["balance"]) == (790, 1200)

print("PASS: citizen tax vote, duplicate refusal, conserved idempotent transfer, insufficient funds")
