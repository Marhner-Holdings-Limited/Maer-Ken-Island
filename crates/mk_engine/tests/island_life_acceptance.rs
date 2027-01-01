//! Phase 3 Task 9: the integrated life, property and human acceptance on
//! the owner's island.
//!
//! Fast tier: one simulated day. Slow tier (`--ignored slow_`): one week at
//! 60 s human steps (hourly physics, 6-hourly ecology) with realism checks
//! against the reference packs, printing the canonical state digest so two
//! processes can be compared.

use std::path::PathBuf;
use std::sync::Arc;

use mk_core::canon::CanonLocked;
use mk_core::human::HumanStatus;
use mk_engine::regional::life::IslandLife;
use mk_island::IslandScenario;

const DAY: u64 = 86_400;

/// The canonical state digest after one simulated week from the default
/// scenario (`fixtures/island/default_scenario.json`), identical across
/// processes. Any change to state represented in IslandLife's digest changes it: update it
/// deliberately, in the commit that changes the behaviour.
///
/// Last changed by giving a spoken sentence a capital letter: most of
/// D36's phrasings are written as clauses, because that is how they read
/// mid-sentence, and whichever is drawn first has to open one. The
/// People page was showing `... "I want to be close to someone right
/// now." come here a minute`, which no test saw and no reader could
/// miss. Capitalising changes the text, so it changes the hash.
///
/// Before that, by D36 itself: speech was given its own phrasings instead of
/// being the speaker's internal monologue verbatim, so the words in a
/// week of conversation differ and the relationship memory built from
/// them differs with it. Audited the same way as every other change to
/// this constant, by deferring the assertion and running the rest:
/// audits closed 196 against a required 196, food and water shortfalls
/// both zero, Gem-D at 13.0 kg of body carbon against an expected 13.0
/// and Gem-K at 10.4 against 10.4, temperate-forest NPP at 707 g
/// C/m2/yr inside the pack's 400-900. Nothing physical moved; only the
/// hash did.
///
/// Before that, by the other half of D35: a pair who speak again on the
/// next tick now carry the same exchange on rather than opening a new
/// one, so `ConversationEvent` gained a `last_tick`, and the logs that
/// hold those exchanges are bounded by lines rather than by an entry
/// count that stopped meaning anything once an entry became a whole
/// conversation. A week of island life therefore holds different
/// conversation records and different relationship memory. (The half
/// before it was the sleep gate on `humans::step_dialogue`, which
/// stopped family pairs being matched on `alive` alone and so talking
/// through every night.)
///
/// It was changed only after checking that everything this test measures
/// about the week still holds, because a pinned digest is the easiest
/// thing in the repository to update for the wrong reason. Deferring this
/// assertion to the end of the test and running the rest gave: audits
/// closed 196 against a required 196, food and water shortfalls both zero,
/// Gem-D at 13.0 kg of body carbon against an expected 13.0 and Gem-K at
/// 10.4 against 10.4 — inside the 0.98-1.02 band that a fixed portion
/// (1.05x) and an action-gated harvest (0.90x) both failed — and the
/// temperate-forest NPP at 707 g C/m2/yr inside the ecology pack's
/// 400-900. Nothing physical moved; only the hash did.
///
/// D34's fix -- a parent and child now need the same adjacency as
/// everyone else -- did *not* move this digest, which is worth recording
/// because it is evidence rather than an argument: on the reference
/// island no parent/child pair is matched at a distance in a week, so
/// giving them a distance rule costs the reference island nothing and
/// only silences the conversations that were never audible.
///
/// Re-pinned for D32, D30 and D23 together: biomes by Köppen-Geiger on
/// monthly bins, residence times from Whittaker & Likens, and a house
/// with lamps, windows and curtains. The deferred audit gave audits 196 of
/// 196, food and water shortfalls zero, Gem-D 13.0 kg of body carbon
/// against 13.0 and Gem-K 10.4 against 10.4. Temperate-forest NPP fell
/// from 707 to 350 g C/m2/yr -- inside this test's 0.5x tolerance but
/// under the pack's 400-900 -- because Köppen now puts hemiboreal forest
/// on cold continental cells (annual mean ~2 C) that the old rule called
/// tundra; that is the too-continental year of D37 showing through, not
/// a production error.
///
/// Re-pinned again for D37, maritime air carried over the land: the same
/// audit gave 196 of 196, shortfalls zero, 13.0 and 10.4 kg against 13.0
/// and 10.4, and temperate-forest NPP back inside the pack at 595 g
/// C/m2/yr, the forests now standing in a maritime year.
///
/// And for D38: the sea's humidity carried over the land, rain from a
/// vapour budget, and a river taking its channel and esplanade reserve
/// rather than its whole 2 km cell (without which a watered island had no
/// buildable estate site). Audited: 196 of 196, no shortfalls, 13.0 and
/// 10.4 kg against 13.0 and 10.4, temperate-forest NPP 567 g C/m2/yr.
///
/// And for the founders' behaviour: desire with satiety (they had chosen
/// intimacy in most of every minute), seeking food where it is plentiful
/// costed as eating rather than walking (it had been a death spiral), and
/// a founder who walks out let back into the house. The founders now walk
/// up to 4 km from home by day and sleep at home most nights, so the test
/// checks that rather than where they stand at the week's last instant.
/// Audited: 196 of 196, no shortfalls, 13.0 and 10.4 kg against 13.0 and
/// 10.4, Gem-D asleep 56 of 168 hours (48 at home), Gem-K 54 (46),
/// temperate-forest NPP 567.
///
/// And for the 2026-10-13 merge of a parallel local line into `main`:
/// meals and drinks taken where each person stands (water dug from damp
/// soil as a last resort), a grazer pool per land cell (D41), the dead
/// buried through the audit, newborns adopted into the books and
/// under-fives kept with their mother, and the humans fed to the digest
/// one at a time (`HumanSystem::canonical_chunks`), which changes the
/// hashed bytes on its own. Audited the same way: 433 audits closed (the
/// meal audit now runs in every substep somebody eats), no food or water
/// shortfalls, Gem-D 13.0 kg of body carbon against 13.0 and Gem-K 10.4
/// against 10.4, Gem-D asleep at home 41 of 57 hours and Gem-K 41 of 56,
/// temperate-forest NPP 567 g C/m2/yr. Nothing physical moved that the
/// test measures; the hash did.
///
/// And for soil carbon by RothC (realism R0, D43) on top of the
/// rainwater tank and fetching water by hand (R1, R1b): litter, grazer
/// faeces and carcasses feed the soil instead of leaving the books.
/// Audited 2026-10-14: 10,514 audits closed (the household water and meal
/// audits run each substep), no food or water shortfalls, Gem-D 13.0 kg of
/// body carbon against 13.0 and Gem-K 10.4 against 10.4, eating 47 and 43
/// minutes a day, drinking 1.81 and 1.43 L a day, temperate-forest NPP
/// 567 g C/m2/yr, intimacy 65 a year. (The pin first written for R0,
/// `c46b2028...9f16`, was R0 on top of R1 alone; it went stale when R0 was
/// rebased onto R1b and was never re-run.)
///
/// And for the deep-time spin-up (Phase 4 Task 2b, 2026-10-14): the
/// scenario now runs 1,000 local years of plants, grazers and soil before
/// the founders arrive, so the island's plants stand 5% lower (grazed),
/// its soil 2.3% lower, and the estate's 200,000 stems are seeded from that
/// biomass. Audited the same way: 10,514 audits closed, no food or water
/// shortfalls, Gem-D 13.0 kg of body carbon against 13.0 and Gem-K 10.4
/// against 10.4, eating 47 and 43 minutes a day, drinking 1.81 and 1.43 L
/// a day, temperate-forest NPP 567 g C/m2/yr, intimacy 65 a year.
///
/// And for D38 (2026-10-14): the wind carries the sea air's specific
/// humidity inland rather than its relative humidity, so air over colder
/// ground keeps its vapour; the median land cell's rain rose from 533 to
/// 657 mm a year and the forest's NPP, which follows the air's dryness,
/// fell. Audited the same way: 10,514 audits closed, no food or water
/// shortfalls, body carbon 13.0 of 13.0 and 10.4 of 10.4 kg, eating 47 and
/// 43 minutes a day, drinking 1.81 and 1.43 L a day, temperate-forest NPP
/// 471 g C/m2/yr (reference 400-900), intimacy 39 a year.
///
/// And for D9's mining (2026-10-14): the island keeps #31's surveyed
/// resource sites and the founders' mining jobs, both hashed, so the digest
/// moves although nobody chose to mine in the week. Read from CI's slow
/// tier (run 38501193896) on top of R3's edible food: 10,514 audits closed,
/// no food or water shortfalls, body carbon 13.0 of 13.0 and 10.4 of 10.4
/// kg, eating 47 and 43 minutes a day, drinking 1.81 and 1.43 L a day,
/// temperate-forest NPP 471 g C/m2/yr (reference 400-900).
/// And for the kitchen's gas stove (R4 in part, D59, 2026-10-14): the house
/// burns HEEP's cooking energy from its two LPG bottles while anyone is
/// home, booking the carbon from the crust to the air in an audit of its
/// own each substep. Read from CI's slow tier (run 38543088969) on top of
/// D9's mining: 20,594 audits closed, no food or water shortfalls,
/// body carbon 13.0 of 13.0 and 10.4 of 10.4 kg, eating 47 and 43 minutes
/// a day, drinking 1.81 and 1.43 L a day, temperate-forest NPP 471 g
/// C/m2/yr (reference 400-900).
///
/// And for the kitchen's wood fire (R4, D59, 2026-10-14): the stove's spec
/// and counters gain the fire's rate and tallies, hashed, though the gas
/// outlasts the week and no fire burns in it. Read from CI's slow tier (run
/// 38548515120) on top of the gas stove: unchanged otherwise, 20,594
/// audits closed, no shortfalls, body carbon 13.0 of 13.0 and 10.4 of 10.4
/// kg, eating 47 and 43 minutes a day, drinking 1.81 and 1.43 L a day, NPP
/// 471 g C/m2/yr.
///
/// And for the firewood shed (D9, R5, D60, 2026-10-14): the shed's build
/// state is kept and hashed, though no wood seasons in the week and nobody
/// can start it. Read from CI's slow tier (run 38552662905) on top of the
/// wood fire: unchanged otherwise, 20,594 audits closed, no shortfalls,
/// body carbon 13.0 of 13.0 and 10.4 of 10.4 kg, eating 47 and 43 minutes
/// a day, drinking 1.81 and 1.43 L a day, NPP 471 g C/m2/yr.
///
/// And for R3's foraging time (2026-10-14): a meal is gathered before it is
/// eaten, at Kelly's (2013) acorn return rate and the Compendium's foraging
/// MET, and eaten when the trip ends. Read from CI's slow tier (run
/// 38559521692) on top of the firewood shed: 20,580 audits closed (meals
/// now land when the gathering ends), no food or water shortfalls, body
/// carbon 13.0 of 13.0 and 10.4 of 10.4 kg, eating 48 and 43 minutes a
/// day, drinking 2.37 and 1.75 L a day (gathering costs water),
/// temperate-forest NPP 471 g C/m2/yr (reference 400-900).
///
/// And for formal predictive processing steering decisions (the owner's
/// call, 2026-10-15, `UPSTREAM.md` production item 6): what its critic has
/// learned each action is worth is added to the mind's choice while awake,
/// and the critic learns from the action actually taken. Read from a local
/// release run (which matches CI's) on top of R3's foraging search, with the
/// oil chain and depot in the hourly step (Task 4, D58) and the founders'
/// books, monthly closes and diesel sales (Task 7, 2026-10-22): 30,649 audits
/// closed (the chain's hourly audits added), no food or water shortfalls,
/// body carbon 12.9 of 13.0 and 10.4 of 10.4 kg, eating 48 and 44 minutes a
/// day, asleep at home 40 of 56 and 40 of 55 hours.
/// Re-pinned on 2026-11-05 after the town/economy state was integrated into
/// IslandLife (PR #66) and the 2026-10-29 fitness, genome and free-will
/// integration changed the founders' complete state. Exact-head release
/// acceptance run #41861164760 produced this digest after every assertion
/// before the final digest comparison passed: 27,597 ledger audits (167
/// hourly water audits), zero food or water shortfalls, 112 economy events,
/// 200,000 estate-patch trees, Gem-D body carbon 13.0/13.0 kg, Gem-K 10.4/10.4
/// kg, and temperate-forest NPP 471 g C/m2/yr against the pack's 400-900.
/// The independent year-weather reference-pack test passed in the same run.
/// The previous pin predates D40's sub-nanogram meal-balance
/// canonicalisation in PR #134. After a completed meal, a residual owed
/// carbon balance at or below 1e-12 kg C is now stored as exactly zero rather
/// than preserving a positive binary64 subtraction remainder that cannot
/// produce a representable transfer. Exact-head workflow #42523987454
/// produced this digest after all physical acceptance assertions passed:
/// 27,651 ledger audits (167 hourly water audits), zero food and water
/// shortfalls, 111 economy events, 200,000 estate-patch trees, Gem-D body
/// carbon 13.0/13.0 kg, Gem-K 10.4/10.4 kg, and temperate-forest NPP
/// 471 g C/m2/yr within the ecology pack's 400-900. Gem-D slept at home
/// 40 of 56 hours and Gem-K 30 of 52; their daily drinks were 2.47 L and
/// 1.73 L, both inside the existing 0.5-1.5 adequate-intake band. The
/// independent year-weather reference-pack test passed. The only failed
/// assertion was the old digest pin; this re-pin records the intentional
/// canonical state change without changing a scientific constant or
/// relaxing a physical acceptance bound.
///
/// Re-pinned on 2026-12-03 (owner-approved) after the Nov 28 Phase 4b
/// economy/town/human commits (`5509060` reformer/full-tank pause/founder
/// capital/town payroll, `fbde695` fortnightly payroll/utility billing/town
/// work, `207fbe9` `ActionKind::Work`/`Buy` in `autonomy.rs`); all hybrid
/// civilisation additions (`1f77fa2..HEAD`) remain conditionally hashed and
/// no-op on native-only islands. Audited on `48c1798` (`--release`): 28,563
/// ledger audits (167 hourly water audits), 0 food shortfalls, 0 water
/// shortfalls, 108 economy events, 200,000 estate-patch trees, Gem-D body
/// carbon 13.0/13.0 kg (2.62 L/day, asleep at home 48/56 h), Gem-K body
/// carbon 10.4/10.4 kg (1.74 L/day, asleep at home 39/54 h), temperate
/// broadleaf forest NPP 471 g C/m2/yr (reference 400-900), and the
/// independent year-weather reference-pack test passed (`62.78s`).
///
/// Re-pinned on 2026-12-22 (owner-approved) when the engine stopped using the
/// system's maths library (`mk_core::portable_math`). The old pin `ce484bbe`
/// held only on glibc 2.39 with FMA: Ubuntu 26.04 gave `d0940c28`. This one
/// is the same with glibc's FMA and AVX2 paths on and off. Every figure this
/// test prints is unchanged from the previous pin, and the independent
/// year-weather reference-pack test passed (81.95 s).
///
/// Re-pinned on 2026-12-23 when paydays began to run by themselves (Phase 4b
/// Task 7): the books now carry the time of the next payday, 14 days on, so
/// nobody is paid within this week. Clearing that one field at the end of the
/// week gives the previous pin `62ecd2b8` again, and every figure printed is
/// unchanged.
///
/// Re-pinned on 2026-12-25 when the founders began to live on food they
/// gather and eat (owner, 2026-12-24): meals and gathering take their time,
/// foragers eat as they pick and rest at night, a meal is finished once
/// begun, hunger wakes a sleeper, and people walk home to bed. The rest of
/// the test passed first, on two machines with this same digest: 59,267
/// ledger audits (167 hourly water audits), 0 food and water shortfalls,
/// Gem-D body carbon 12.9/13.0 kg, 91 minutes a day eating, asleep at home
/// 53/54 h; Gem-K 10.4/10.4 kg, 75 minutes, 52/52 h; glycogen never below
/// 0.33 for either; NPP 471 g C/m2/yr; and the year-weather test passed.
///
/// Re-pinned again on 2026-12-25 when new towns got a potato garden, its
/// grower and a stall the founders can shop at too. The rest of the test
/// passed first: 65,525 ledger audits (167 hourly water audits), 0 food and
/// water shortfalls, Gem-D body carbon 12.9/13.0 kg, 89 minutes a day eating,
/// asleep at home 52/52 h; Gem-K 10.4/10.4 kg, 74 minutes, 53/54 h; glycogen
/// never below 0.30 for either; NPP 471 g C/m2/yr.
///
/// Re-pinned on 2026-12-28 when people came to feel what happens to them and
/// to drink with their meals (D78 to D82). The rest of the test passed first,
/// in CI: 62,390 ledger audits (167 hourly water audits), 0 food and water
/// shortfalls, Gem-D body carbon 13.0/13.0 kg, 75 minutes a day eating, asleep
/// at home 51/51 h; Gem-K 10.4/10.4 kg, 76 minutes, 52/53 h; glycogen never
/// below 0.33 for either; NPP 471 g C/m2/yr.
///
/// Re-pinned on 2026-12-29 when wherever somebody had walked to stopped
/// becoming their home. With that change alone taken out, the week still
/// gives 716c4a01..., so boats, tides and swimming do not touch it. The rest
/// of the test passed first, in CI and locally with this same digest: 62,382
/// ledger audits (167 hourly water audits), 0 food and water shortfalls,
/// Gem-D body carbon 12.9/13.0 kg, 72 minutes a day eating, asleep at home
/// 54/54 h; Gem-K 10.4/10.4 kg, 74 minutes, 53/53 h; glycogen never below
/// 0.33 for either.
///
/// Re-pinned on 2026-12-29, from d7dcc501..., when small children came to be
/// nursed and fed out of real food (D85), and the town's first children to
/// have parents. Seeing to them changes what the town picks and says, which
/// reaches the founders. The rest of the test passed first: 54,583 ledger
/// audits (167 hourly water audits), 0 food and water shortfalls, Gem-D body
/// carbon 12.9/13.0 kg, 73 minutes a day eating, asleep at home 54/54 h;
/// Gem-K 10.4/10.4 kg, 76 minutes, 53/53 h; glycogen never below 0.33 for
/// either.
///
/// Re-pinned on 2026-12-29, from c02bdd46..., when bodies came to follow age
/// and the week's hunger (D65), and people to learn only the ground they
/// stand on in the dark (D86). Both are saved, so both are in the digest. The
/// rest of the test passed first, with every figure above unchanged.
///
/// Re-pinned on 2026-12-29, from ed1a4697..., when the island came to record
/// who has had chickenpox (D88). With that record alone left out of the
/// digest, the week still gives ed1a4697..., so nobody's week changed. The
/// rest of the test passed first, in CI and locally with this same digest.
///
/// Re-pinned on 2026-12-29, from 58487c09..., when people came to have to be
/// together to talk or touch (D89): the founders used to talk at any distance,
/// and everyone from one 2 km cell to the next. The rest of the test passed
/// first: 54,467 ledger audits (167 hourly water audits), 0 food and water
/// shortfalls, Gem-D body carbon 12.9/13.0 kg, Gem-K 10.4/10.4 kg and
/// 75 minutes a day eating; glycogen never below 0.36 for Gem-K.
///
/// Re-pinned on 2026-12-30, from 92d7b96f..., when people came to dress for the
/// weather and feel the cold, and the log burner to heat the lounge only when
/// somebody there is cold (D52, D59). The rest of the test passed first: 54,530
/// ledger audits (167 hourly water audits), 0 food and water shortfalls, Gem-D
/// body carbon 12.9/13.0 kg, Gem-K 10.4/10.4 kg, 72 and 75 minutes a day
/// eating; 14.1 to 18.8 °C outside, no fire, cold for 14 and 21 minutes.
///
/// Re-pinned again on 2026-12-30, from 6aa72e5f..., when people came to sweat
/// and warm up at work, and to get water from their food (D52, D80). The rest
/// of the test passed first: 55,219 ledger audits (167 hourly water audits),
/// 0 food and water shortfalls, Gem-D body carbon 13.0/13.0 kg, Gem-K
/// 10.4/10.4 kg, 73 and 75 minutes a day eating, 2.52 and 2.24 L a day drunk,
/// 7.4 and 8.2 kg sweated in the week.
///
/// Re-pinned again on 2026-12-30, from 6b4c197f..., when sleep came to have
/// stages (D53). The rest of the test passed first: 55,227 ledger audits (167
/// hourly water audits), 0 food and water shortfalls, Gem-D body carbon
/// 12.9/13.0 kg, Gem-K 10.4/10.4 kg, 73 and 75 minutes a day eating, 2.51 and
/// 2.24 L a day drunk, asleep at home 54 of 54 and 53 of 53 hours.
///
/// Re-pinned again on 2026-12-30, from 0c3e0053..., when temperament came to
/// be inherited and to change with age (D54). The rest of the test passed
/// first, with every figure as it was: the founders did the same things, and
/// only the townspeople's traits had moved.
///
/// Re-pinned again on 2026-12-30, from 56cff7c6..., when the sun came to warm
/// people out of doors (D52). The rest of the test passed first: 55,228 ledger
/// audits (167 hourly water audits), 0 food and water shortfalls, Gem-D body
/// carbon 12.9/13.0 kg, Gem-K 10.4/10.4 kg, 73 and 75 minutes a day eating,
/// 2.51 and 2.24 L a day drunk, asleep at home 54 of 54 and 53 of 53 hours,
/// 7.4 and 8.2 kg sweated in the week.
///
/// Re-pinned again on 2026-12-30, from 655f369f..., when children came to
/// take their looks from their parents (D66) and babies to learn to move and
/// speak (D50). The rest of the test passed first: 55,051 ledger audits (167
/// of them of the water), no shortfall of food or water, body carbon 12.9 of
/// 13.0 and 10.4 of 10.4 kg, eating 73 and 75 minutes a day, asleep at home
/// 54 of 54 and 53 of 53 hours, and 623 trades.
///
/// Re-pinned again on 2026-12-30, from 4c7f1909..., when dinner came to be
/// cooked for however many are at home before it is eaten (D59), by people
/// who learn how (D64), whoever is attacked to shout (D53) and cuts to go bad
/// (D84). The rest of the test passed first: 55,051 audits closed, nobody
/// went short of food or water, and both founders slept at home, 107 of 107
/// hours.
///
/// Re-pinned again on 2026-12-30, from 47dcbc1d..., when people came to be
/// hurt at home as well as at work (D51), and what somebody wants to become
/// to turn them to one kind of work rather than another (R14, D47). The rest
/// of the test passed first: 55,043 audits closed, nobody went short of food
/// or water, and both founders slept at home, 106 of 106 hours.
///
/// Re-pinned again on 2026-12-30, from cbfb6c07..., when some of the town came
/// to spend their time learning to doctor, nurse or teach (R14, D91). The
/// rest of the test passed first: 55,296 audits closed, nobody went short of
/// food or water, and both founders slept at home, 53 of 53 hours.
///
/// Re-pinned again on 2026-12-30, from 93af7bd9..., when children came to eat
/// what they grow by (D85) and people to see until the end of dusk (D86). The
/// rest of the test passed first: 55,559 audits closed, nobody went short of
/// food or water, and both founders slept at home, 53 of 53 hours.
///
/// Re-pinned again on 2026-12-31, from 7f7cc934..., when a new island came to
/// start with the light and warmth of its own time of day (D86). The rest of
/// the test passed first: 55,297 audits closed, nobody went short of food or
/// water, and both founders slept at home, 53 of 53 hours.
///
/// Re-pinned again on 2026-12-31, from cf4f1d80..., when the town's homes got
/// curtains and lamps (D86). The rest of the test passed first: 54,644 audits
/// closed, nobody went short of food or water, the town's adults slept seven
/// hours in 24, and both founders slept at home, 53 of 53 and 52 of 52 hours.
///
/// Re-pinned again on 2026-12-31, from c5baad84..., when curiosity began to
/// wear off with use (D94) and being turned down to put people off (D95). The
/// rest of the test passed first: 54,679 audits closed, nobody went short of
/// food or water, and both founders slept at home, 51 of 51 and 52 of 52
/// hours. The founders now work with their hands for hours a day and drink
/// more for it, so that band allows for what miners drink.
///
/// Re-pinned again on 2026-12-31, from 37494f87..., when stored food began to
/// go bad (D69). The rest of the test passed first: 54,845 audits closed and
/// nobody went short of food or water.
///
/// Re-pinned again on 2026-12-31, from 3e6eaaf9..., when people began to have
/// migraine and women cystitis (D97). The rest of the test passed first:
/// 54,845 audits closed and nobody went short of food or water.
///
/// Re-pinned again on 2027-01-01, from f4a9975f..., when the estate got its
/// staff, cottages and herds and a farm that feeds everybody through the
/// seasons, and the town people to run its utilities and water in its pipes
/// (D69, D99 to D103), and for the fish, vegetables and smaller power plant
/// (D70, D104, D105). The rest of the test passed first: 203,983 audits
/// closed and nobody went short of food or water.
///
/// Re-pinned again on 2027-01-01, from c07209b0..., when the town came to be
/// founded with brothers and sisters a pregnancy apart and mothers to make
/// milk for each of their babies (D85). The rest of the test passed first:
/// 195,565 audits closed and nobody went short of food or water.
///
/// Re-pinned again on 2027-01-01, from 21f54115..., when everything came to be
/// Gem-D's, with $20 million to start, and every home to have a log burner and
/// its own firewood (D61, D106). The rest of the test passed first: 199,046
/// audits closed and nobody went short of food or water. Time at the table with
/// dinner still on the stove is now counted apart from eating: Gem-D ate for 69
/// minutes a day and Gem-K for 68.
///
/// Re-pinned again on 2027-01-01, from 94f79364..., when school became free
/// (D71): homes no longer keep an account with the school. Nothing else the
/// week reports moved: 199,046 audits, no shortfalls, the same meals.
const WEEK_DIGEST: &str = "fd3379e37d2e55108e47e7bb46b579324b572a132b5e7583ef902e4111be2e28";

fn repo(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}

fn bootstrap_life() -> IslandLife {
    let scenario = IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap();
    let canon = Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).unwrap());
    IslandLife::bootstrap(scenario, canon).expect("the island bootstraps")
}

/// Every test here starts from the same island, and bootstrapping spins its
/// climate up for two orbits -- about half a minute in a debug build. So it
/// is bootstrapped once and each test gets its own copy restored from the
/// snapshot, which brings an island back exactly (`island_snapshot.rs`).
fn life() -> IslandLife {
    static BOOTSTRAPPED: std::sync::OnceLock<mk_engine::regional::life::IslandLifeSnapshot> =
        std::sync::OnceLock::new();
    let snapshot = BOOTSTRAPPED
        .get_or_init(|| bootstrap_life().snapshot())
        .clone();
    let canon = std::sync::Arc::new(
        mk_core::canon::CanonLocked::load(&repo("fixtures/island/canon.json")).expect("canon"),
    );
    IslandLife::restore(canon, snapshot).expect("the island restores")
}

fn hex(d: [u8; 32]) -> String {
    d.iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn a_day_on_the_island_keeps_everything_alive_inside_closed_books() {
    let mut w = life();
    let items_at_start = w.placed.layout.items.len();
    let estate_items = w
        .placed
        .property
        .properties
        .iter()
        .find(|p| p.owner_agent_ids.iter().any(|i| i == "Gem-D"))
        .unwrap()
        .items
        .len();
    assert_eq!(
        items_at_start, estate_items,
        "the estate inventory is laid out whole"
    );
    let (land_before, patch_before) = (
        w.ecology.total_biomass_kgc(&w.domain),
        w.vegetation.total_carbon_kgc(),
    );
    assert!(
        land_before > 0.0 && patch_before > 0.0,
        "the island and its patch have vegetation"
    );
    assert!(w.vegetation.trees.len() as f64 >= 0.0);

    w.advance(DAY).unwrap();

    // Both founders are alive and living at the estate.
    for id in ["Gem-D", "Gem-K"] {
        let h = w.humans.registry.get_human(id).unwrap();
        assert!(matches!(h.profile.status, HumanStatus::Alive), "{id} died");
        // Out on a walk is not leaving: within a day's foraging radius of
        // home -- about 10 km on foot (Kelly 1995, *The Foraging Spectrum*),
        // five of the island's 2 km cells. The week test watches where they
        // sleep.
        let estate = w.placed.location;
        let away = (h.position.row - estate.0 as i32)
            .abs()
            .max((h.position.col - estate.1 as i32).abs());
        assert!(away <= 5, "{id} is {away} cells from home after a day");
    }
    // The founders, and the townsfolk if the island has a town (Task 8).
    assert_eq!(w.humans.registry.iter().count(), 2 + w.townsfolk.len());
    // The estate's inventory is intact.
    assert_eq!(w.placed.layout.items.len(), items_at_start);
    // Physical, ecological and household steps all ran, and every audit closed.
    assert_eq!(w.sim_time_s, DAY);
    assert!(w.audits_closed >= 24 + 4, "{} audits", w.audits_closed);
    // Life goes on: vegetation persists on the island and the patch.
    assert!(w.ecology.total_biomass_kgc(&w.domain) > 0.0);
    assert!(w.vegetation.total_carbon_kgc() > 0.0);
    // The founders breathed: carbon left their bodies for the air.
    assert!(w.materials.stock_of(mk_core::flux::Reservoir::HumanCarbon) > 0.0);
}

#[test]
fn the_same_day_twice_gives_the_same_state() {
    // One fresh bootstrap against the shared one restored from its
    // snapshot: the bootstrap repeats, and a restored island is the island.
    let (mut a, mut b) = (life(), bootstrap_life());
    assert_eq!(
        hex(a.state_digest()),
        hex(b.state_digest()),
        "bootstrap differs"
    );
    a.advance(6 * 3_600).unwrap();
    b.advance(6 * 3_600).unwrap();
    assert_eq!(hex(a.state_digest()), hex(b.state_digest()));
    assert_ne!(
        hex(a.state_digest()),
        hex(life().state_digest()),
        "six hours changed nothing"
    );
}

/// One week with the realism checks. Slow tier.
#[test]
#[ignore = "slow: one simulated week"]
fn slow_a_week_on_the_island_matches_the_reference_packs() {
    use mk_engine::validation::{default_reference_dir, ReferenceDomain, ReferenceLibrary};
    let lib = ReferenceLibrary::load(&default_reference_dir()).unwrap();
    let mut w = life();
    // A minute at a time, which steps the island exactly as one week-long
    // advance does (`island_scheduler.rs`), so where the founders are can
    // be watched each hour -- (asleep samples, asleep in the estate,
    // farthest cells) -- and what they eat each minute.
    let estate = w.placed.location;
    let mut watched: std::collections::BTreeMap<&str, (u32, u32, i32)> =
        std::collections::BTreeMap::new();
    // (minutes spent eating, lowest glycogen seen): food reaches them only
    // when they choose to eat, so both are theirs.
    let mut fed: std::collections::BTreeMap<&str, (u32, f64)> = std::collections::BTreeMap::new();
    // Minutes they were at the table with dinner still on the stove, cooking
    // it or waiting for it: nobody at home eats until it is done (D59).
    let mut dinner_on: std::collections::BTreeMap<&str, u32> = std::collections::BTreeMap::new();
    // (coldest and warmest it was outside the house, minutes the fire heated
    // the lounge); and for each founder (minutes felt cold, minutes
    // shivering, lowest core temperature).
    let (mut coldest, mut warmest, mut heated) = (f64::MAX, f64::MIN, 0);
    let mut chilled: std::collections::BTreeMap<&str, (u32, u32, f64)> =
        std::collections::BTreeMap::new();
    // (kg sweated, hottest they felt, highest core temperature).
    let mut sweated: std::collections::BTreeMap<&str, (f64, f64, f64)> =
        std::collections::BTreeMap::new();
    // Hours the town's adults slept.
    let mut town_slept: std::collections::BTreeMap<String, u32> = std::collections::BTreeMap::new();
    // Hours the founders spent breaking stone or ground, or building.
    let mut laboured: std::collections::BTreeMap<&str, f64> = std::collections::BTreeMap::new();
    for minute in 1..=(7 * 24 * 60) {
        w.advance(60).unwrap();
        coldest = coldest.min(w.outdoors_at_home_c());
        warmest = warmest.max(w.outdoors_at_home_c());
        heated += u32::from(w.wood_burner.as_ref().is_some_and(|b| b.heating));
        if minute % 60 == 0 {
            for id in &w.townsfolk {
                let Some(h) = w.humans.registry.get_human(id) else {
                    continue;
                };
                if h.development.age_years >= 18.0 {
                    *town_slept.entry(id.clone()).or_default() += u32::from(h.circadian.asleep);
                }
            }
        }
        for id in ["Gem-D", "Gem-K"] {
            let h = w.humans.registry.get_human(id).unwrap();
            let chill = chilled.entry(id).or_insert((0, 0, f64::MAX));
            chill.0 += u32::from(h.needs.cold > 0.0);
            chill.1 += u32::from(h.body.warmth.is_some_and(|b| b.shivering_met > 0.0));
            chill.2 = chill.2.min(h.body.body_temperature_c);
            let sweat = sweated.entry(id).or_insert((0.0, 0.0, 0.0));
            sweat.0 += h.body.heat.map_or(0.0, |b| b.lost_kg);
            sweat.1 = h.needs.hot.max(sweat.1);
            sweat.2 = h.body.body_temperature_c.max(sweat.2);
            let hard = matches!(
                h.economy_action.kind,
                mk_engine::humans::ActionKind::Mine | mk_engine::humans::ActionKind::Build
            ) && !h.circadian.asleep;
            *laboured.entry(id).or_default() += f64::from(hard) / 60.0;
            let meals = fed.entry(id).or_insert((0, 1.0));
            // Out gathering, they are eating only while they stop to eat:
            // the walk and the picking are work.
            let eating = w.foraging.get(id).map_or_else(
                || {
                    w.at_table.contains(id)
                        || mk_engine::humans::lifecycle::is_eating(h.economy_action.kind)
                },
                |trip| trip.eating,
            );
            let cooking = !w.foraging.contains_key(id)
                && w.at_table.contains(id)
                && w.wood_burner
                    .as_ref()
                    .is_some_and(|burner| burner.kitchen.on_the_stove.is_some());
            meals.0 += u32::from(eating && !cooking);
            *dinner_on.entry(id).or_default() += u32::from(cooking);
            meals.1 = meals.1.min(h.needs.glucose);
            if minute % 60 != 0 {
                continue;
            }
            let away = (h.position.row - estate.0 as i32)
                .abs()
                .max((h.position.col - estate.1 as i32).abs());
            let entry = watched.entry(id).or_insert((0, 0, 0));
            if h.circadian.asleep {
                entry.0 += 1;
                entry.1 += u32::from(w.in_estate(id));
            }
            entry.2 = entry.2.max(away);
        }
    }
    println!(
        "outside the house {coldest:.1} to {warmest:.1} °C, lounge heated {heated} minutes; \
         cold, shivering (minutes) and lowest core (°C): {chilled:?}"
    );
    println!("sweated (kg in the week), hottest felt, highest core (°C): {sweated:?}");
    println!("hours the town's adults slept in the week: {town_slept:?}");
    // Six hours is the least that may suit a healthy adult (Hirshkowitz et
    // al. 2015). In daylight the town got under five.
    let nightly_h =
        f64::from(town_slept.values().sum::<u32>()) / 7.0 / town_slept.len().max(1) as f64;
    assert!(nightly_h >= 6.0, "the town slept {nightly_h:.1} h in 24");
    println!("digest {}", hex(w.state_digest()));
    let deferred_digest = hex(w.state_digest());
    println!(
        "audits {} (water hourly {}), shortfalls food {} water {} (stall sold out {}), economy events {}, \
         patch trees {}",
        w.audits_closed,
        w.water_audits_closed,
        w.shortfalls.food,
        w.shortfalls.water,
        w.shortfalls.sold_out,
        w.economy.events.len(),
        w.vegetation.trees.len()
    );
    // What the founders' own choices to gather made of the patch: trees
    // felled with the shed's axe, their logs on the ground or in the store.
    let logs: Vec<_> = w.materials.logs().collect();
    println!(
        "wood felled {:.0} kg dry ({:.0} kg green), {} of {} pieces in the store",
        logs.iter().map(|l| l.dry_kg).sum::<f64>().abs(),
        logs.iter().map(|l| l.green_kg()).sum::<f64>().abs(),
        logs.iter()
            .filter(|l| l.place == mk_engine::regional::timber::LogPlace::Stored)
            .count(),
        logs.len()
    );
    assert!(w.audits_closed >= 7 * 24 + 7 * 4);
    // The island's soil and standing water closed against the ledger every
    // hour after the first (D29).
    assert!(
        w.water_audits_closed >= 7 * 24 - 1,
        "{} water audits",
        w.water_audits_closed
    );
    for id in ["Gem-D", "Gem-K"] {
        assert!(matches!(
            w.humans.registry.get_human(id).unwrap().profile.status,
            HumanStatus::Alive
        ));
        // They live there: asleep, they are mostly at home, and awake they
        // never go beyond a day's foraging radius of it -- about 10 km for
        // people on foot (Kelly 1995, *The Foraging Spectrum*), five of the
        // island's 2 km cells. Being out on a walk at the moment the week
        // ends is not leaving.
        let (asleep, at_home, farthest) = watched[id];
        println!("{id}: asleep at home {at_home} of {asleep} hours, farthest {farthest} cells");
        assert!(
            asleep > 0 && at_home * 2 >= asleep,
            "{id} slept at home {at_home} of {asleep} sleeping hours"
        );
        assert!(farthest <= 5, "{id} went {farthest} cells from home");
        // They feed themselves: with food at hand, choosing when to eat
        // never lets glycogen fall to the level only fasting reaches, and
        // takes about as long a day as people spend eating -- within a
        // factor of two of the 64.5 minutes the American Time Use Survey
        // measures. A sated mind that kept eating (a learned taste outbidding
        // a full stomach) spent fourteen hours a day at it.
        let (eating, lowest) = fed[id];
        let per_day = f64::from(eating) / 7.0;
        let stove_per_day = f64::from(dinner_on[id]) / 7.0;
        println!(
            "{id}: eating {per_day:.0} minutes a day and {stove_per_day:.0} cooking or waiting \
             for it, lowest glycogen {lowest:.2}"
        );
        assert!(
            lowest > mk_engine::humans::needs::FASTING_GLUCOSE_FLOOR,
            "{id} went hungry to {lowest:.2} with food at hand"
        );
        let atus = mk_engine::humans::needs::EATING_MINUTES_PER_DAY;
        assert!(
            (0.5 * atus..=2.0 * atus).contains(&per_day),
            "{id} ate {per_day:.0} minutes a day"
        );
        // Preparing food is another 39 minutes a person in the same survey
        // (ATUS 2023, `food_preparation`), and one of the two cooks for both.
        let preparing = 2.0 * 39.0;
        assert!(
            stove_per_day <= 2.0 * preparing,
            "{id} spent {stove_per_day:.0} minutes a day on dinner before eating it"
        );
        // Alive is the needs model's answer; this is the ledger's. A meal is
        // harvested only when its eater chooses to eat, so a week in which
        // nobody ever did would leave their body carbon drained. It must not
        // have.
        let carbon = w
            .materials
            .body_carbon_kg(id)
            .unwrap_or_else(|| panic!("{id} has no body in the ledger"));
        let expected = w.humans.registry.get_human(id).unwrap().body.weight_kg
            * mk_engine::regional::materials::WHOLE_BODY_CARBON_FRACTION;
        println!("{id}: body carbon {carbon:.1} kg of an expected {expected:.1} kg");
        // A meal replaces exactly the carbon its eater has burned since the
        // last one, so an adult's body carbon should not move at all over a
        // week. The band is tight on purpose: a fixed portion sat at 1.05x
        // and 1.10x, and gating the harvest on chosen actions while the
        // needs model still fed them regardless at 0.90x, and both would
        // pass anything looser.
        assert!(
            (0.98 * expected..=1.02 * expected).contains(&carbon),
            "{id} holds {carbon:.2} kg of carbon against an expected {expected:.2}: what they eat \
             and what they burn have come apart"
        );
    }

    // NPP by biome against the ecology pack (g C / m2 / yr).
    let pack = lib
        .item(ReferenceDomain::Ecology, "npp_by_biome")
        .unwrap()
        .table()
        .unwrap();
    let mean_npp = |biome: mk_core::biomes::BiomeType| {
        let (mut sum, mut n) = (0.0, 0.0);
        for (i, b) in w.ecology.biome_grid.data().iter().enumerate() {
            if *b == biome {
                sum += w.ecology.npp_kgc_m2_yr.data()[i] * 1000.0;
                n += 1.0;
            }
        }
        (n > 0.0).then(|| sum / n)
    };
    for (biome, row) in [(
        mk_core::biomes::BiomeType::TemperateForest,
        "temperate_broadleaf_forest",
    )] {
        if let Some(npp) = mean_npp(biome) {
            let (lo, hi) = (pack.get(row, "min").unwrap(), pack.get(row, "max").unwrap());
            println!("{row}: model {npp:.0} g C/m2/yr, reference {lo}-{hi}");
            assert!((0.5 * lo..=1.5 * hi).contains(&npp), "{row}: {npp}");
        }
    }

    // Tree mortality, diameter and carbon against the packs.
    let (mort_lo, mort_hi) = lib
        .item(ReferenceDomain::Ecology, "tree_mortality_rate")
        .unwrap()
        .range()
        .unwrap();
    let background = 1.0 / 150.0;
    assert!(
        (mort_lo..=mort_hi).contains(&background),
        "background mortality {background}"
    );
    for t in w.vegetation.trees.iter().take(2_000) {
        assert!(t.stem_diameter_m >= 0.10 - 1e-6);
        // Height-diameter: Chave et al. 2014 from the pack.
        let hd = lib
            .item(ReferenceDomain::Ecology, "chave_height_diameter")
            .unwrap()
            .table()
            .unwrap();
        let ln_d = (t.stem_diameter_m * 100.0).ln();
        let h = (hd.get("intercept", "value").unwrap()
            + hd.get("ln_d", "value").unwrap() * ln_d
            + hd.get("ln_d_squared", "value").unwrap() * ln_d * ln_d)
            .exp();
        assert!(
            (t.height_m - h).abs() < 1e-9,
            "height {} vs {h}",
            t.height_m
        );
    }

    // Founders' water use against the IOM's adequate intake. They drink when
    // they choose to, and each drink puts back what they lost at 1 mL per
    // kcal they burned, so this is their own expenditure and their own
    // choices meeting the survey: drinks are the pack's share of total water
    // not supplied by food, held to the half-to-one-and-a-half band the
    // other pack comparisons here use. The survey's people mostly sit; for
    // each hour of hard labour they may drink what miners did on top.
    let at_work = lib
        .item(ReferenceDomain::Humans, "drunk_at_hard_work")
        .unwrap()
        .central()
        .unwrap();
    let intake = lib
        .item(ReferenceDomain::Humans, "total_water_adequate_intake")
        .unwrap()
        .table()
        .unwrap();
    let food_share = lib
        .item(ReferenceDomain::Humans, "food_water_share")
        .unwrap()
        .central()
        .unwrap();
    for id in ["Gem-D", "Gem-K"] {
        let h = w.humans.registry.get_human(id).unwrap();
        let sex = match h.biological_sex() {
            mk_core::human::BiologicalSex::Male => "male",
            _ => "female",
        };
        let drinks = intake.get(sex, "value").unwrap() * (1.0 - food_share);
        let drunk = w.water_drunk_kg.get(id).copied().unwrap_or(0.0) / 7.0;
        let hours = laboured[id] / 7.0;
        println!(
            "{id}: drank {drunk:.2} L a day against the {sex} adequate {drinks:.2} L from drinks, \
             and {hours:.1} h of hard labour"
        );
        assert!(
            (0.5 * drinks..=1.5 * drinks + at_work * hours).contains(&drunk),
            "{id} drank {drunk:.2} L a day"
        );
    }
    assert_eq!(w.shortfalls.food, 0, "the founders found food every time");
    assert_eq!(w.shortfalls.water, 0, "the founders found water every time");
    assert_eq!(deferred_digest, WEEK_DIGEST);
}

/// The digest covers the state that decides what happens next.
///
/// Two islands that differ only in a pending meal balance, or in how much
/// of the current hour a founder has slept, will diverge at the next meal
/// and the next respiration charge. A digest that called them identical
/// would make replay and snapshot verification quietly wrong.
#[test]
fn the_digest_notices_state_that_only_matters_later() {
    let mut a = life();
    let mut b = life();
    assert_eq!(hex(a.state_digest()), hex(b.state_digest()), "same start");

    // Far enough for the founders to have respired and eaten at least once.
    a.advance(7 * 3_600).unwrap();
    b.advance(7 * 3_600).unwrap();
    assert_eq!(
        hex(a.state_digest()),
        hex(b.state_digest()),
        "the same island stepped the same way has to hash the same"
    );

    // One more hour on only one of them: the pending balances and the
    // sleep accounting now differ, and the digest has to say so.
    a.advance(3_600).unwrap();
    assert_ne!(
        hex(a.state_digest()),
        hex(b.state_digest()),
        "an extra hour left the digest unchanged"
    );
}

/// Four weeks of the founders' own choices: a willing couple is intimate
/// about as often as couples measured by the General Social Survey -- 55
/// times a year for married and cohabiting adults in 2014, 80 for adults
/// in their twenties (Twenge, Sherman & Wells 2017) -- not most of every
/// waking minute, which is what a drive with no satiety gave. Two people
/// over four weeks make a small sample, so the band is wide: 30-130 a
/// year, which a satiety-free drive (thousands) and no desire at all (zero)
/// both fail. Slow tier.
#[test]
#[ignore = "slow: four simulated weeks"]
fn slow_humans_choose_intimacy_about_as_often_as_couples_do() {
    let mut scenario =
        IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap();
    scenario.estate_patch.tree_cap = 200;
    let canon = Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).unwrap());
    let mut w = IslandLife::bootstrap(scenario, canon).expect("the island bootstraps");
    let count = |w: &IslandLife, id: &str| {
        w.humans
            .registry
            .get_human(id)
            .unwrap()
            .reproduction
            .sexual_activity_count
    };
    let before = count(&w, "Gem-D");
    let days = 28.0;
    w.advance((days * DAY as f64) as u64).unwrap();
    let acts = (count(&w, "Gem-D") - before) as f64;
    let per_year = acts * 365.25 / days;
    println!("{acts} acts in {days} days: {per_year:.0} a year");
    assert!(
        (30.0..=130.0).contains(&per_year),
        "{per_year:.0} acts a year against a measured 55-80"
    );
}
