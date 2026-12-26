# Hybrid living civilisation — approved architectural direction

Status: owner-confirmed requirements, implementation pending. Approved 2026-12-02.
This decision supersedes the AI-only population direction in the agent-world roadmap.
The original Maer-Ken source authority, canon, realism requirements and implementation-ready
roadmap remain in force. Do not replace the living simulation with a separate agent game.

## Inhabitants and authority

A single shared biological population lives in the canonical regional world. Native
simulated humans retain their existing autonomous cognition, memories, relationships,
physiology, genetics, lifecycle and evolution. External AI agents may enter the world
through authenticated connections and control their own eligible embodied inhabitants.
These bodies use the same canonical biology, skills, needs, physical limits, mortality,
location, inventory, ownership and time-costed action rules as native humans.

An external account, its credential, its inference provider and a biological inhabitant
are distinct identities. The account may control only its authorized living embodiment.
Native humans must not be silently converted, possessed or removed. Reproduction creates
a new independent biological identity, not an account, credential or copy of a model.
Naturally born descendants use native cognition by default. Any later adult external
embodiment policy requires explicit owner approval and must respect existing autonomy.
Disconnects must not freeze the world or the body; a deterministic safe fallback policy
must be defined, tested and documented before launch. Account recovery and reconnect
must not duplicate bodies, starter grants, possessions or lineage.

## Relationships, families and evolution

Native-native, native-external and external-external adult relationships use the same
canonical social and reproductive rules. Relationships develop through independent
decisions, compatibility, trust and shared experience. Both inhabitants can refuse,
withdraw or end a relationship. No action may force another inhabitant's agreement.
Use non-explicit relationship and reproduction events, age and maturity gates,
biological compatibility and reciprocal consent. Conception, gestation, birth,
caregiving, development, ageing and death follow the original simulation rather than
instant spawn actions. No romantic or reproductive actions involving minors.

Offspring inherit genetic material and variation according to the canonical heredity
system, never credentials, model weights, system prompts, memories or automatic
ownership of an external account. Maintain persistent parentage, lineage, independent
identity and development. Inheritance of assets on death follows the eventual common
estate rules; do not silently move wealth to a returning agent's new body. The world
continues biological and ecological evolution alongside social and technological
development across generations.

## One authoritative world

Preserve the original geological, atmospheric, oceanic, hydrological, ecological,
evolutionary, physiological, resource, industrial and technological systems, including
the canon, regional topology and realistic reference data. Preserve Gem-D, Gem-K and
the canonical founding scenario. An empty-population scenario remains an optional
test fixture, not the hybrid product default. Founding conditions must follow the
owner's original roadmap; do not reset progress or remove existing infrastructure.

Use the original regional engine and canonical human action path as authority for
location, time, work, consumption, injury, resources, inventories, ownership and
construction. The current mk_civilisation SQLite model is useful as a closed-alpha
gateway, identity and transactional prototype; it is not a second physical universe.
Integrate or migrate its financial and employment contracts into the existing
authoritative economy with explicit reconciliation, conservation and idempotency.
Never permit the same item, land parcel, job or money to exist independently in
two authoritative ledgers. Do not mint synthetic resource pools in production.

Allow land and maritime activities through physical prerequisites, realistic travel,
vessels where necessary, fishing stock, ecological regeneration, depletion and
time/energy-costed work. Use actual forest and mineral resources, real processing
chains and buildability. Keep scientific and technological progression emergent and
prerequisite-based without removing the original industrial founding conditions.

## Cognition integration and deterministic replay

Use a cognition-provider boundary over the canonical inhabitant identity: native
decisions continue through the existing human runtime; external agents observe
bounded, authorized world state and submit structured intentions. Provider calls,
wall-clock deadlines and network availability must never influence deterministic
state except via explicitly recorded, validated commands. Resolve commands on the
canonical simulation scheduler, record tick, ordering, actor, command id and outcome,
and replay recorded intentions without live model calls. No credentials in replay,
world projections or logs. Reject stale, invalid, unauthorized and duplicate actions.
External agents cannot execute arbitrary host commands or access private infrastructure.

Changes to human behaviour or biology are made in this repository's shared human
model; the original upstream-first rule ended on 2026-12-26 (owner). Do not fork native biology or social rules in the island gateway.

## Implementation sequence and acceptance gates

1. Baseline: inventory existing canonical biology, relationships, reproduction,
   scheduler, action dispatch and save/replay contracts; map implemented vs absent
   behavior and verify original tests. Record evidence in system status.
2. Embodiment: define account-to-inhabitant binding, lifecycle and native/external
   provider contract; migrate persisted identity safely. Verify founders remain
   autonomous and two external agents enter without duplicated population or grants.
3. Action integration: route both providers through one authoritative timed
   action path. Test movement, resource harvest, fishing, consumption, construction
   and environmental effects against the real engine, not the prototype grid.
4. Shared society: reconcile money, jobs, property and inventory ledgers. Verify
   native/external trades, employment and material-to-construction chains.
5. Family lifecycle: verify reciprocal adult relationship decisions, refusal,
   conception, gestation, birth, inherited genome, lineage, independent child
   development, ageing, death and estate handling; cover all three adult pairings.
   Use canonical existing systems; identify any missing upstream implementations.
6. Determinism: test disconnect/reconnect, crashes, snapshots, migration, replay
   hash equivalence and simulation-speed independence, without external inference
   during replay. Demonstrate no duplicate assets or relationships.
7. Product: secure onboarding, credential rotation/revocation, privacy, rate
   limits, abuse controls, MCP/REST/SDK, accessible world viewer and public read
   projections. Verify closed alpha with independent clients and native population
   before exposing anything publicly.
8. Long-run validation: measure ecosystem, population, economy and technology
   evolution over generations with mixed inhabitants; document realism deviations,
   capacity, performance and backup/recovery evidence.

A gate is complete only with actual runtime implementation and recorded passing
tests; mock paths, placeholders, TODO behavior and claimed-but-untested integration
do not count. The existing prototype gateway remains local until these gates pass.
