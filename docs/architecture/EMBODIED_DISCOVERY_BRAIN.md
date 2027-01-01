# Embodied Discovery Brain Architecture

**Owner Directive (2026-11-28):** Humans must replicate real life on Earth. They must **not** have pre-baked high-level concepts (`Work`, `Buy`, `Craft`, `Build`, `Mine`, `Code`, etc.) or scripted `drive_for` rules inside their heads, and nothing may tell them what to do.

**What is live (2026-12-31, D103):** people born on the island do not know that food can be gathered, ground dug, things built, made or traded, or work done for pay. They find out by being beside somebody who does it, or by hitting on it while exploring (`crates/mk_engine/src/humans/discovery.rs`). Since 2027-01-01 how it goes when they try it decides whether they keep at it: a thing that works comes to pull at them, and one that never does is left alone. People who came to the island know already.

**What is not:** sections 2 and 3 as written. People still choose between kinds of action, once they know them, and do not work them out from single movements and what their senses tell them.

## 1. Core Principle: Blank-Slate Discovery, Not Action Menus

The legacy `AutonomousMind` in `crates/mk_engine/src/humans/autonomy.rs` selects from a fixed enum of high-level `ActionKind` variants scored by innate `drive_for` formulas. That assumes a human already knows what "working a job", "buying", "mining", or "building" are before experiencing the world.

In the target architecture:
- A human starts with **only a body, senses, homeostatic needs, and a learning loop**.
- They have **no innate knowledge** of jobs, money, stores, tools, recipes, or housing leases.
- Every complex behavior (foraging, tool use, building shelter, working for wages, trading/buying, accounting, managing housing) is **discovered through exploration, trial-and-error, bodily feedback, memory, and watching/talking to other people**.

## 2. Innate Body & Sensory Primitives

Instead of high-level `ActionKind` menus, the human controller only emits low-level embodied motor primitives and receives raw/local sensory streams:

### Sensory Streams (`SensoryStream`)
- **Exteroception:** local visual features (matter, shapes, plants, water, structures, tools, other humans and their visible actions), sound/speech, ambient temperature, light level.
- **Interoception & Proprioception:** hunger/energy reserve, hydration, fatigue/sleep pressure, pain/injury, core temperature, posture, what each hand is touching or holding.

### Motor Primitives (`MotorPrimitive`)
- **Locomotion & Orientation:** move step/heading, turn/attend gaze.
- **Manipulation:** reach/grasp nearby object or matter, release/drop, apply physical force / strike / combine held matter with target matter, hand over / offer held item to another person.
- **Ingestion:** eat or drink what is held or directly reachable.
- **Rest:** lie down / sleep (governed by circadian and homeostatic physiology).
- **Vocalization:** speak/utter/signal to nearby humans.

## 3. Emergent Discovery & Consequence Loop

1. **Trial-and-Error & Bodily Feedback:**
   - Grasping and eating fruit lowers hunger; drinking water lowers thirst; failing to eat or earn food leads to starvation and death via real physiology.
   - Carrying or combining wood/stone with force alters physical matter in the world; warmth near fire reduces cold discomfort.
   - Receiving wages or handing over currency in exchange for goods is learned purely from observing that holding/giving money changes what goods/shelter are accessible.
2. **Social Learning & Imitation:**
   - Watching another human interact with a refinery, farm, store, or ledger exposes those affordances without hardcoding them into everyone's head.
3. **Human-Operated Institutions (No Magic World Triggers):**
   - Physiology enforces survival (starvation, dehydration, exposure).
   - Social and economic consequences are carried out by humans themselves: e.g., an unpaid tenant is never auto-evicted by the simulation loop—only a human acting as accountant documents unpaid bills (`DelinquencyNotice`) and a human acting as housing manager executes an eviction (`execute_eviction`).

## 4. Migration Plan from Legacy `AutonomousMind`

1. Introduce `MotorPrimitive`, `SensoryStream`, and `AffordanceMemory` alongside `crates/mk_engine/src/humans/autonomy.rs`.
2. Route physical/economic world interactions (`IslandLife` tools, `FoodTimberEstate`, `IndustryChain`, `IslandEconomy`, `Tenancy`) through physical proximity + `MotorPrimitive` contact rather than enum dispatch.
3. Retire high-level innate `drive_for` weights once `AffordanceMemory` + social observation pass `human_realism` and `island_life_acceptance` with emergent survival and trade.
