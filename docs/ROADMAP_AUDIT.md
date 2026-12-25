# Maer-Ken Island feature audit

## Remediation since the baseline

**Public release remains on hold.** The local [participant adapter](agent-world/REGIONAL_PARTICIPANTS.md)
now passes the [two-client integration test](../scripts/test-participant-island.py).
The three 404s below were reproduced on the baseline and corrected in the working tree.
VIEW-01 now has live evidence for SDK timed work, consent, money transfer, MCP
disconnect and SDK reconnect. The test also demonstrated cross-account rejection,
a frozen ledger transfer into the region, independent account throttling, credential
rotation and restoration against the still-running region. These extend evidence
for ECON-01, PORT-02, PORT-04 and VALD-03. They do not cover every client path
or the full product gate. Baseline counts below are historical.

The release island and debug gateway also passed signed outcome polling through
REST and MCP. Another participant could not use the same receipt. VALD-02 now
has a [three-client burst measurement](../benchmarks/participant-read-burst.json)
with [method and limits](../benchmarks/README.md). The [mixed traffic run](../benchmarks/participant-mixed-traffic.json)
completed 270 reads and 30 applied transfers in 178 seconds on loopback.
The three read paths each stayed under 9 ms at p95. Transfer latency includes
the half-second receipt poll. Capacity at higher population or concurrency,
with TLS, or on the intended host remains unverified.

PORT-02 and PORT-06 now have a real outage drill. With the island link down,
self-service revocation denied the token immediately. Restarting the gateway
restored delivery. A second operator connection revoked the remaining account
while serving. Both island bindings reached Revoked with no pending intentions,
and both original inhabitants remained alive. Island delivery is asynchronous.
Family continuity still needs proof.

PORT-04 now has an engine regression and a live retry drill. After restoring
the gateway and reconnecting, reusing the previous MCP disconnect ID for
disconnect or revoke produced a refusal and preserved the connection.
The engine test checked the same behavior across island snapshot restore,
replayed to an identical state digest and confirmed the two accepted lifecycle
events carried account, inhabitant and command IDs. Deduplication covers the
last 1,024 accepted external IDs per account. For DETR-04, the [offline replay export](agent-world/REGIONAL_PARTICIPANTS.md#verify-an-offline-session)
now resolves actors and outcomes from applied commands. The release test checked
two-way transfers, land travel, courtship, refusal and disconnect against the
admitted identities. Only one accepted disconnect appeared despite retries.
Redaction and an over-budget replay with empty stdout passed. The mixed harvest
test reproduced the missing actor in the metadata-only export, then verified
the actor, work duration and matching state digest through audited replay.
Use the matching scenario and log for this evidence. The metadata-only
export remains available for inspecting logs without executing them.

The gateway compares its configured digest to the running island's canonical
scenario digest on the control-only operator route. The release integration
test rejected issuance with a different digest and verified the field was
absent from the public projection. This check cannot distinguish separate
worlds started from the same scenario.

The three-generation validation passed on commit `43a6690` in a
release-profile run and now runs in the standard engine test suite. It checks mixed parentage, native offspring, harvest,
inheritance, ledger conservation and snapshot restore. It accelerates pregnancy,
adulthood and mortality, so natural population and resource trends remain open.

The two-client drill stops participant intake and saves the island before
copying both the snapshot and the credential database. It confirmed
both account-to-inhabitant bindings, rotated credential validity, rejection of
old credentials and duplicate lifecycle IDs, and subsequent revocation. A
30-second shutdown timeout killed the first save before it finished. The passing
run used a 180-second limit. The planned backup covers the two primary stores
and uses the existing human record directory.

The release drill also killed both processes after credential revocation, then
resumed the previous island snapshot against the newer credential database.
Both tokens remained invalid and the gateway reconciled both restored island
bindings to Revoked.

Recovery of world changes after the checkpoint is now implemented: `--resume`
with `--log` replays the commands logged since the save. The live drill kills
the island and finds every logged command and both revocations back with no
gateway running. The command log no longer stops at 64 MiB: it is added to, one
line for each command.

Rolling the island back while keeping the newer gateway database is now
implemented and drilled (`scripts/test-island-rollback.py`). Before, accounts
admitted after the save could never act again, a lost ledger cutover could not
be sent again to people whose IDs had changed, and moving the command log away,
as the guide advised, left one that replayed to a different island.

The week acceptance digest was not portable: on one commit it was `ce484bbe…`
on glibc 2.39, `d0940c28…` on GitHub's Ubuntu 26.04 image, and a third value
with FMA and AVX2 disabled, because the engine called the system maths library.
The engine now links its own functions (`mk_core::portable_math`). The new pin
`62ecd2b8…` is the same with those processor features on and off, and CI checks
it on a different image. Portability holds between Linux systems on x86-64;
ARM and other operating systems are untested.

The spectator watchlist now uses native buttons and preserves the focused
inhabitant across refreshes. A local Chromium run confirmed that the skip link
moves focus to the main landmark and that Space selects a resident after
refresh. The web suite passed all 92 tests. Screen reader and full WCAG
verification remain open.

The economy, town and hybrid industry suites passed on this checkout.
The two year-length ledger fixtures cover conservation and distributions,
and the town fixture covers staffing and housing. The annual run through
the full simulation with all these systems active remains open.

Food and timber, rent and utility bills, home and business sales, staff
cottages, hydro wear and soil nutrients are switched on only by tests. No
code path on the running island reaches them, so gate 4b needs them wired in
before that annual run can be written. Paydays now come by
themselves, and somebody processes the pay. Staff choose whether to work and
are paid only for the time they worked, and people live on food they really ate.

The food and timber chain made food from nothing and without workers. Since
2026-12-23 `FoodTimberEstate::step_and_settle` goes only as far as the hours
booked with `record_work` take it (Defra 2024 labour requirements), and what it
yields leaves its land's living biomass. Since 2026-12-25 a potato garden runs
on new islands this way, with a paid grower and a stall that sells what they
grow (`regional/stall.rs`). Still to do before the rest of the chain does: nobody is employed to work it, animals do not eat, the opening herd is
two of each rather than a cited minimum, felling needs no labour and comes from
a plantation rather than the island's own forest, and only potatoes are sold.

## Baseline findings

**Decision — hold public release.** The simulation, dashboard, packaged backend and recovery paths have substantial working coverage. A participant using the supplied gateway SDK cannot complete three advertised actions. The long-run claims also exceed what the tests measure.

Reviewed `work` at `b66fe5f`. Remote `main` was `4020107`. This is an audit of the release candidate. It does not certify a hosted deployment. The scope combines the [regional plan](IMPLEMENTATION_READY_ROADMAP.md), [approved hybrid contract](agent-world/HYBRID_CIVILISATION.md), [nine delivery gates](agent-world/ROADMAP.md) and [35 v1 requirements](../.planning/REQUIREMENTS.md). The [previous milestone report](../.planning/v1.0-MILESTONE-AUDIT.md) marked all 35 verified. Its checkboxes are historical claims. This review uses source inspection, earlier local test results recorded in [HANDOFF.md](../HANDOFF.md), checked-in benchmark artifacts and a new gateway smoke test. The full suite was not repeated for this audit.

**Supported** means the named behavior has implementation and relevant test evidence at the stated scope. **Partial** means only part of the contract is demonstrated. **Failed** means an observed result contradicts the contract. **Unverified** means evidence is insufficient to decide. Counts are not a percent of engineering work.

| Supported | Partial | Failed | Unverified | Total |
|---:|---:|---:|---:|---:|
| 10 | 23 | 1 | 1 | 35 |

## Hybrid delivery gates

| Gate | Finding |
|---|---|
| 1 Regional baseline | Local regression evidence is strong. Upstream and remaining realism exceptions need release-specific review. |
| 2 Embodiment | Engine-level identity, autonomy and fallback have coverage. Participant control across gateway and server remains open. |
| 3 Physical work | Timed actions affect regional resources. Verify autonomous and independent client paths converge on the same scheduler. |
| 4 Shared economy | Freeze and reconciliation are tested in parts. Verify a recoverable end-to-end cutover. |
| 5 Family | Consent and lineage transitions are covered. Full-duration life histories across all pairings remain unverified. |
| 6 Determinism | Snapshot, recovery and replay tests passed. Gaps remain in cross-service recovery and causal attribution. |
| 7 Closed alpha | Blocked by the observed participant API failure. |
| 8 Public portal | Hold for identity-bound authorization, account throttling, accessibility and operational evidence. |
| 9 Evolution | Accelerated transitions and simulation benchmarks do not establish long-run mixed-world stability. |

## Decisions that affect release

1. **Hold independent-client alpha acceptance (hybrid gate 7).** I started the built debug gateway on loopback with a fresh SQLite store, an 8×8 terrain fixture bound by maer-terrain-overlay, and a newly provisioned account. Using the same Python Client and token, me() returned a populated result. timed_action(), social_action() and embodiment_lifecycle() each returned HTTP 404. The fixture establishes route availability only. It cannot demonstrate regional integration.
2. **Hold public onboarding (gate 8).** The gateway exposes participant credentials. The regional command routes use shared ControlAuth. Sharing operator credentials with participants would violate the authority boundary. Require a participant-authenticated adapter that resolves the controlled body server-side. Demonstrate two independent clients acting in the same world, denied cross-account commands, token rotation, suspension, reconnect and no duplicate grants.
3. **Hold multigeneration and capacity sign-off (gate 9).** The lineage tests exercise transitions by changing biological state. Require a separate longitudinal run with measured outcomes, population denominators, reference ranges and technology progression. Benchmark simultaneous REST, MCP and spectator traffic with tick latency, request error rates, throughput, peak memory and snapshot overhead.
4. **Require integrated operating evidence (regional gate 4b and hybrid gates 3–6).** Demonstrate the town's supply and workforce chain on one canonical timeline and repeat a backup drill across a credential rotation. Keep current subsystem tests as regression coverage.

### Why the client checks missed the failure

[SDK](../sdk/python/maer_world.py#L80) posts to `/v1/embodiment/lifecycle`, `/v1/timed-actions` and `/v1/social`. The [gateway router](../crates/mk_civilisation/src/bin/maer-gateway.rs#L289) registers me, rotation, revocation, audit, actions and reconciliation routes but lacks those three POST paths. [IslandWorldClient](../sdk/python/maer_world.py#L167) separately targets [regional routes](../apps/island/src/serve/server.rs#L1889) under `/api/world` with different payloads and authority. [The SDK test](../scripts/tests/test_phase7_closed_alpha_sdk.py#L30) captures requests in a test HTTP handler. [The stdio entrypoint](../sdk/python/maer_mcp.py#L165) calls server_for(client) with the extra tools disabled by default. Add a real process-to-process test from the shipped CLI through to a changed projection and replayed world hash.

## Regional phase gates

| Gate | Assessment | Evidence and outstanding acceptance |
|---|---|---|
| 0 Baseline | Partial | Formatting, split Clippy, workspace tests with targeted fixes, desktop and 19 slow cases passed across local runs. Hosted CI on the exact commit and a single full post-fix run remain unverified. |
| 0b Creator | Partial | apps/island/tests/serve.rs and creator.rs demonstrate API creation and reopening. Retain evidence of one browser-created identity, creation event, folder and roster after restart. |
| 0c Canon | Partial | Reference week and weather year passed. Verify every required human realism result or owner acceptance against the deviation register. |
| 1 Domain | Supported | Deterministic generation, topology_hash_baseline and island_allocation_bounds cover regional isolation. The allocation counter requires its feature flag. |
| 2 Physical world | Partial | regional_physical_coupling passed the weather year. System status records pending review. Check the calibration exceptions in docs/island/DEVIATIONS.md. |
| 3 Living world | Supported | Regional water, fauna, human store, materials and property tests exercise coupled state. Hourly water windows start with an opening sample. |
| 4 Runtime | Supported | Snapshot, replay, scheduler and folder tests, plus isolated backup and restart. Browser acceptance is tracked in 0b. |
| 4b Industry | Partial | island_industry_acceptance checks annual replay, ledgers, audits and refining. island_economy and hybrid_industry_town exercise payroll, food and dividends separately. No single annual result found covering staffed plants, housing, local feeding, power and both founders' profit shares together. |
| 5 Product | Partial | Desktop rendering and interactions passed on Mesa. Web tests and resolution benchmarks exist. Hardware frame cost, full inspector coverage and final sign-off remain open. |

## V1 traceability

Paths below use E for crates/mk_engine/tests, G for crates/mk_civilisation/tests and A for apps/island/tests. Rust test names omit the .rs suffix. The phase numbering in .planning differs from the nine delivery gates. IDs below follow the requirement file.

| ID | Assessment | Evidence and limits |
|---|---|---|
| EMBD-01 | Supported | E/hybrid_embodiment, hybrid_actions, topology_hash_baseline and verified current week digest. Historical digest changes are recorded separately. |
| EMBD-02 | Partial | G/credential_rotation and embodiment_migration separate identities. No single live gateway rotation through a regional body established. |
| EMBD-03 | Supported | E/hybrid_embodiment:95,559 covers founders, name collisions and takeover rejection. |
| EMBD-04 | Supported | E/hybrid_child_entry:84,231 checks guardian consent, care, growth, snapshots and replay. |
| EMBD-05 | Supported | E/minor_protection:61,94 and hybrid_social_lineage:477 cover consent and contract restrictions. |
| EMBD-06 | Supported | E/hybrid_embodiment:247,631 covers fallback, identity and reconnect at engine level. |
| ECON-01 | Partial | G/ledger_reconciliation:80,250 and E/hybrid_society:501 cover export, freeze and import. Show operational cutover and recovery between freeze and import with no parallel writes. |
| ECON-02 | Partial | E/hybrid_actions:243–1018 covers shared timed work. Prove autonomous native selection and both participant clients completing the entire resource-to-build chain. |
| ECON-03 | Supported | E/hybrid_industry_town:185 tests gas and energy with a synthetic field. Annual regional test also checks refining when fields exist. |
| ECON-04 | Partial | E/hybrid_industry_town:290 covers yields, depleted soil and settlement. Trace one harvested lot through processing, transport and occupied housing. |
| ECON-05 | Partial | E/hybrid_industry_town:445 and island_economy:183,346 test finances and employment. Annual integrated town evidence remains open. |
| SOCL-01 | Partial | E/hybrid_social_lineage:228 exercises all three courtship pairings. Demonstrate dialogue, trust and compatibility progression across all three. |
| SOCL-02 | Supported | E/hybrid_social_lineage:228 covers mutual consent, refusal and withdrawal for the three pairings. |
| SOCL-03 | Partial | E/hybrid_social_lineage:749 and hybrid_multigen_validation:252 set gestation near term. Require continuous gestation and caregiving evidence across pairings. |
| SOCL-04 | Supported | E/hybrid_embodiment:379 and hybrid_multigen_validation:311,532 verify independent native offspring. |
| SOCL-05 | Partial | E/hybrid_social_lineage:843 covers estate handling. E/hybrid_multigen_validation:543 forces age beyond the maximum. Natural mixed-cohort mortality and succession need evidence. |
| DETR-01 | Partial | E/hybrid_determinism_recovery:97 compares batched and single-step replay. Record matching CLI hashes at multiple speeds with inference unavailable. |
| DETR-02 | Partial | Same test file at 222 exercises conservation and disconnect. Lines 286–312 check advancing audit counts, money and society. Require per-ledger mixed-population evidence for the full list. |
| DETR-03 | Supported | E/hybrid_determinism_recovery:315, E/hybrid_disaster_recovery and G/bounded_replay:63,141,268 cover atomic recovery, replay cap and checkpoint equivalence. |
| DETR-04 | Partial | regional/provenance.rs:87,564 records command metadata but sets inhabitant_id to None for external timed work. Demonstrate a historical account-to-body trace and actual result for each command. |
| VIEW-01 | Failed | Three gateway SDK POSTs returned 404. The alternate regional client and request-capture tests do not establish participant MCP-to-world execution. |
| VIEW-02 | Partial | A dashboard tests and regional projections cover major views. No recorded browser walk through every required page with live mixed inhabitants was found. |
| VIEW-03 | Partial | 107 desktop tests, island and estate renders, and five interactions passed. Verify the remaining inspector matrix and disabled features together on the release configuration. |
| VIEW-04 | Partial | benchmarks/README.md:32–33 records 12 km / 2 km measurements. Regional allocation coverage exists. Reconfirm current upstream sync and benchmark targets on the release revision. |
| VIEW-05 | Supported | apps/island/static/lineage-tree.mjs and apps/island_ui/src/main.rs:2300,2589 implement provider display and lineage inspection. See desktop civilisation_inspector tests and web tests. |
| PORT-01 | Partial | A/portal_security:359,835 covers bind protection and operator commands. Participant-authenticated canonical admission and deployed TLS remain unverified. |
| PORT-02 | Partial | G/gateway_self_service_auth:111 and credential_rotation:65,108 cover rotation, revocation and races. Confirm immediate effect on active canonical control. |
| PORT-03 | Partial | A/portal_security:61,583,1228 tests redaction and spectator isolation. Verify end-to-end separation across gateway, MCP, stored artifacts and the optional host bridge. |
| PORT-04 | Partial | apps/island/src/serve/rate_limit.rs:381–389 calls check_ip only. Account buckets exist but no server call to check_account or check_request was found. Verify per-account 429s, bounded idempotency and proxy-aware client identity. |
| PORT-05 | Partial | A/spectator-mode.test.mjs:15 checks landmarks and A/portal_security:1228 checks projection privacy. Require keyboard, screen-reader and latency evidence. |
| PORT-06 | Partial | A/portal_security:427 verifies suspension and body survival. Verify gateway access stops immediately and relationships persist through moderation. |
| VALD-01 | Partial | E/hybrid_multigen_validation:252,509–510,543 accelerates gestation, adulthood and death. It proves transition logic. Mixed-generation ecology, fertility, solvency and technology trends remain unmeasured together. |
| VALD-02 | Partial | The 214-person benchmark records 54.24 ms/tick and a 55,974,404-byte snapshot. No concurrent REST/MCP/spectator throughput results found in benchmarks. |
| VALD-03 | Partial | E/hybrid_disaster_recovery:111,257 verifies recovery and corrupt-primary handling. Credential tests are separate. Restore after rotation and prove old credentials stay revoked. |
| VALD-04 | Unverified | Status and handoff files exist. docs/ISLAND_SYSTEM_STATUS.md:68 still describes integration as ongoing. Reconcile historical reports and obtain final sign-off after closing the release gaps. |

## Release evidence to collect next

Start with the participant API and authority boundary. Run the real gateway, regional server, SDK and stdio MCP in isolation with two separate accounts. Verify canonical changes, denial of unauthorized operations, moderation and replay. Then run integrated town, family, recovery and capacity trials and publish the measured results against a single revision. Keep the public portal closed until the approved gates are met. Do not infer production capacity from simulation-only benchmarks.
