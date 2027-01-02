# Handoff

## What is built of wood rots — 2027-01-02

The code for wooden buildings to rot had been there since the material ledger was written, and nothing
ran it. Now everything built of wood on the island loses a day's share every day, at the rate that
halves sawn wood in use in 35 years (Pilli et al. 2015), its carbon going into the town's soil (D107).
It used to say 60 years, with no source. Nothing leaks or needs mending yet.

The hot-water cylinder model is gone: it was never switched on, and nobody drew water from it. Homes
still burn wood for hot water at the rate measured for a wetback.

## The farm plants what the store will be short of — 2027-01-02

The estate farm planted every hectare of potatoes each spring whatever it had left, so the shop went from 78 t to 107 t
in a simulated year and was never below 49 t. Now, when the last of the crop is in, it works out what will still be good
at the next harvest and leaves ground fallow to match, keeping the quarter to spare (`StallModels::fallow`,
`regional/stall.rs`; D69). Fallow ground takes no work, so the growers are paid for less.

Over a simulated year that cost the farm's hands pay. Those without children ended it with about half the savings they
had the year before the change, and three families with one wage and five to eight people owed for power. So Gem-D now
pays for the power and water of the estate's cottages, as well as the rent (`IslandLife::who_provides_the_cottages`,
`regional/housing.rs`; D102; a choice). People are still paid only for the hours they work.

## Everything is Gem-D's, and every home has a log burner — 2027-01-01

- Gem-D owns every business and every town home and starts with $20 million
  (owner, 2027-01-01; `economy/money.rs`). Gem-K has nothing of their own and
  buys food and sees the doctor from Gem-D's purse (`IslandLife::purse_of`).
  The founders' house and its contents are still recorded as both of theirs.
- Every town home and estate cottage starts with a log burner and wetback and a
  full woodstore (`regional/home_fires.rs`, D106; owner, 2026-10-23). Until now
  only the founders' house had one, and the rest cooked and kept warm on
  electricity. Gem Forestry keeps the stores filled. Gas is for a household
  that has run out of wood.
- Homes draw less than half the electricity they did, so the power plant the
  town starts with is smaller (D70).

## The estate, its farm and the people who run the town — 2026-12-31

- The estate's staff live on it, each in a cottage of their own: a supervisor
  and his wife, the growers, the stock hands, a maid and two kitchen staff
  (owner, 2026-10-13 and 2026-12-31). The town starts at the edge of the
  founders' land.
- The farm grows enough for everybody alive and a quarter more, and takes on
  another grower when there are more mouths (`regional/stall.rs`, D69). It keeps
  sheep, cattle and pigs, sells milk and meat, and grows the pigs' barley with
  the estate's tractor and diesel (D99).
- The town has a plant operator, a housing manager, an accountant and a
  forester who builds homes (D100, D101). The accountant does every business's
  pay runs and writes up arrears; only the housing manager can put a tenant out.
- Homes have metered water from the river (D102).
- People born on the island do not know what can be done until they have seen it
  or hit on it (D103).
- The first full year with everybody in it starved two of five babies born within
  weeks of each other. Siblings now come at least a pregnancy and its infertile
  months apart, a mother makes milk for each of her babies, and a baby the milk
  does not reach is given other food (D85).
- The second stopped on day 72: one fight of 18 blows killed somebody. An attack
  now injures as often as unarmed attacks were counted to, and a fight is one
  attack however many blows it has (D77). With nobody dying of it, one feud then
  came to 6,700 blows in six days and nine dead by day 72: whoever wanted to hit
  somebody settled it afresh every minute. It is now settled once an episode of
  anger, and comes to blows in one of ten. Nobody is kept from hitting anybody.
- The founders' wages bill took them from $529,000 each to $193,000 in a year,
  because nobody could buy a home at the national price. Homes now sell for three
  years of the middle household's pay (D76).
- `crates/mk_engine/tests/island_owner_decisions.rs` starts a fresh island and
  checks that what the owner decided is there. Add to it with every decision.
- The week's digest is
  `fd3379e37d2e55108e47e7bb46b579324b572a132b5e7583ef902e4111be2e28`.
- Potatoes are planted from August to December and dug up from December to
  March, by where the sun is. The ground is dug over by hand in between. The
  island starts late in March with a full harvest in store (D69).
- Whoever takes a job on the estate later moves into a cottage there, which the
  forester builds (D101). Only the founders' household works the founders' trees
  and woodpile, besides the staff paid to.
- The estate grows onions and pumpkins by season as well, and the town buys them
  (D105). The sea holds the fish of a surveyed New Zealand shelf (D104); nobody
  is paid to fish.
- The town's power plant is built for the homes there are and a quarter more:
  22 kW for 21 homes, where it was 2,000 kW. When the town outgrows it the
  operator puts in a bigger one (`town_works.rs`, D100).
- Cows without grass give no milk, and calves and pigs without feed do not grow
  (D99).

## The founders cover the farm's pay — 2026-12-31

- On payday Gem-D and Gem-K make up what the estate farm is short of, by share,
  as they do for the clinic and the school (owner, 2026-12-31;
  `town::OWNERS_COVER_PAY`, D82). The money goes into the farm's account and the
  farm pays its grower from there.
- Before it the farm lost its grower about every 28 days. Side by side over one
  year, it ended with no grower and an empty stall without the cover, and with a
  grower, 2,828 kg of potatoes and 483 kg of lamb with it. It cost the founders
  about $12,700 between them.
- `crates/mk_engine/tests/island_long_run.rs` runs several years and reports
  each month. It is run by hand: about an hour a year.

## Migraine, and cystitis — 2026-12-31

- A quarter of women and one man in thirteen between 20 and 65 have migraine:
  twelve attacks a year of a day and a half. One grown woman in nine gets
  cystitis in a year (`regional/aches.rs`, D97; figures in
  `fixtures/reference/humans/aches.json`).
- Both hurt and neither frightens: pain that will not kill is the body's new
  `ache`, apart from the infection that people feel themselves dying of.
- Women go to the doctor for cystitis. The clinic opened with one course of the
  medicine, the most a New Zealand supply order allows, and nothing on the
  island makes more.

## People fall when they are out walking — 2026-12-31

- An hour on foot now carries a chance of a fall (`Trade::OnFoot` in
  `regional/accidents.rs`, D51): on the way to food, water or the shop, on a
  timed walk, exploring, or going home. From one summer half year at Oslo's
  emergency clinic and how far people there walk
  (`fixtures/reference/humans/walking_falls.json`).
- Rough ground, ice, darkness and age do not change it: no figures were read.
- Nobody falls in the simulated week, so its digest does not move.

## People step in when somebody is attacked — 2026-12-31

- Grown people who see somebody hit may step in, by the odds filmed in 81
  street assaults: mostly those who know one of the two (`humans/stepping_in.rs`,
  D96). The blow lands all the same and the attacker may strike again. The one
  hit is grateful and holds less against whoever helped.
- How often helpers are hurt is left out: the paper that counted it could not
  be read (Liebst, Philpot, Levine and Lindegaard 2020, Psychology of
  Violence).
- Nobody is attacked in the simulated week, so its digest does not move.

## Stored food goes bad, and why the stall runs out — 2026-12-31

- Potatoes lose a tenth of themselves in four months on the stall, in larders
  and in the pantry, and their carbon goes to detritus
  (`regional/stall.rs`, `potatoes_gone_bad`). The figure is one sentence from
  FAO. Lamb still keeps for ever. D69.
- A 210-day trace shows why the stall runs down: not the size of the garden,
  but nobody in it 41% of the time. The farm cannot pay a full-time grower, so
  growers leave about every 28 days, and it takes 10 to 21 days to replace
  them. Stock rises about 20 kg a day with a grower through the first four and
  falls about 28 without. The founders have covered the farm's pay
  since the owner said so later that day (above).

## Curiosity and courtship wear off — 2026-12-31

- An adult's pull to explore is satisfied by 0.72 hours out and comes back
  over a day (`humans/needs.rs`, `outings`). It never wore off before, and the
  town wandered ten hours of a 36-hour day. People there now work about seven
  hours of it instead of three. D94.
- Whoever is turned down, or finds nobody to ask, leaves it for about a day
  (`humans/reproduction.rs`, `put_off`). One person had spent twelve hours a
  day asking. Whether somebody is willing does not depend on it. D95.
- Founders quarry for hours a day now and drink up to 4.8 litres. The week's
  test allows what miners drink for each hour of hard labour.
- Figures: `fixtures/reference/humans/hard_work_and_outings.json`.

## The town sleeps — 2026-12-31

- At rest, asleep or at the table at home, townspeople are indoors: curtains,
  and a lamp where the power is on (`regional/humans.rs`, `settled_at_home`).
  A hut as good as a house can be darkened too, without a lamp. Before, only
  the founders' house counted, the town slept under five hours in 24, and by
  midyear its adults worked an hour or so of a 36-hour day. D86.
- Over 200 days they now sleep 11 hours of 36 and work about three. The stall
  sold out 6 times instead of 30, and not before day 180.
- Open: the town's farm cannot pay a full-time grower. Fully worked, a local
  year's potatoes bring in about $31,000 against about $50,000 in pay; the lamb
  comes only after a worked year. The grower leaves unpaid every few weeks, the
  stall has nobody for ten days, and the founders then settle up (D82). Paying
  it as they pay the clinic and school is for the owner to decide.

## Staff before owners, and the first hour's light — 2026-12-30

- A business pays its owners a dividend only out of what it holds over the pay
  it owes (`Enterprise::close_month`). The farm paid one in a month its grower
  left unpaid. D61.
- A new island starts with the light and warmth of its own time of day
  (`RegionalPhysicalState::from_geophysics`). The spin-up is two whole years,
  which is not a whole number of days, so the first hour of the first night was
  sunny.

## Friends build, babies grow, dusk lasts — 2026-12-30

- Friends of 90 hours or more with a home and nothing pressing to do go out
  and help whoever is building their hut, and go home again
  (`regional/own_roof.rs`, `friends_lend_a_hand`). D92.
- A child eats what it grows by, and the ledger's body grows with it; before,
  it gained weight out of nothing (`IslandLife::grow`). D85.
- A baby whose mother had chickenpox before the birth cannot catch it for 3.4
  months (`regional/chickenpox.rs`, `guarded`). D88.
- It is dark once the sun is 6 degrees down, not as it sets
  (`regional/sight.rs`, `is_dark_at`). D86.
- Whoever is awake out in a wildfire gets out of it, and nobody walks into one
  for food (`regional/wildfire.rs`, `flee_the_fires`). It kills 3% of the wild animals where it burns. D90.
- Partners in the town set up home together, a grown child on a wage leaves an
  over-full home, and an empty home is let again (`regional/moving_house.rs`,
  `TownHousing::moved`). `town_household` is where somebody lives now, no longer
  only the household they came with. D93.
- The week's digest is
  `7f7cc9347979bc3fc0fa4466e32d1578e701a1d7b1a6438f1a85bf9dc957dc9c`: the
  town's children eat what they grow by, and people see at dusk.

## The town cooks, and takes its holidays — 2026-12-30

- A town household cooks before it eats, as the founders' house does
  (`regional/housing.rs`, `cook_or_serve_in_town`). The power or gas is in the
  home's steady draw; cut off and out of gas, they eat it as it is. Whoever
  feeds a small child cooks for it first. D59.
- Time spent cooking or at the table is not paid as work.
- Staff take the paid leave they earn: a fortnight off, one at a time, or a
  week for somebody with nobody to stand in (`regional/society.rs`,
  `take_a_holiday`). Whoever leaves or dies is paid for what they never took;
  before, it was lost. D62.
- An open post goes to whoever wants it most, and somebody with a job may leave
  it for that one (`keenest_for`). D91.
- Two can share a job of felling or building (`LendAHand`, for outside agents
  `lend_a_hand`), and a homeless household builds its hut together. D49.
- Somebody evicted who pays off what they owed, and is being paid again, rents
  their old home back. Until then a close friend may take them in
  (`regional/own_roof.rs`, `take_people_in`). D92.
- A pot with a millionth of a gram or less in it is empty (`EMPTY_POT_KG`).
  Rounding could leave a speck too small for the ledger to hand out, so whole
  households sat down to it for good and starved beside a full larder. The
  simulated year found it; the week is too short to. D59.
- Whoever would like to be the doctor, a nurse or the teacher, and has no job,
  learns it beside the person who is, for as many hours as the degree takes
  (`regional/apprentices.rs`; `fixtures/reference/humans/professions.json`),
  and can then follow them. D91.
- Not yet: sick leave, public holidays, and power that rises at dinner time.
- A business of the founders' that everybody has left unpaid is settled by them
  on payday, so it can hire again (`IslandLife::pay_staff`). The estate farm,
  the only shop with food, shut for good in its third week without it. D82.
- The week's digest is
  `93af7bd9479752aaddc55b9863e058fa2521353f119a1eaa34737aa3065bc7f3`: some of
  the town spend their time learning a profession. Nobody there cooked in it.

## Hurt at home, and drawn to a calling — 2026-12-30

- Anyone up and about at home can be hurt there, at the rate New Zealanders
  claim for (`regional/accidents.rs`, `up_at_home`;
  `fixtures/reference/humans/home_accidents.json`): about one injury in five
  years each. D51.
- What each of the founders' household wants to be turns them to gathering,
  mining or building over the others, and never to working more
  (`regional/choice.rs`, `work_pull`; `humans/autonomy.rs`, `calling_score`).
  Cooking, foraging, fishing, splitting wood and building now teach them what
  they like, one lesson a day each. D47.
- What somebody builds now shelters them and their household; on the island it
  never had. A townsperson with no home builds themselves a hut out of town in
  timed steps, when they choose to (`regional/own_roof.rs`). D92.
- Not yet: rates by age and by what they were doing, burns at the stove, and
  callings for the townspeople, whose work is their job.
- The week's digest is `cbfb6c072f72b27b78b7c9267dacfe897e36141f1f3812d1b36e9064ec30be06`.

## Dinner is cooked, and shouts are heard — 2026-12-30

- Whoever sits down first at the house cooks for everybody at home, then they
  eat (`regional/life.rs`, `cook_or_serve`). It takes 39 minutes for each
  person's food for a day, longer for somebody who has never cooked, and burns
  wood for what is cooked and no longer at one steady rate. With no split wood
  they eat it as it is. D59, D64.
- Somebody attacked at home shouts, and may wake those asleep there. D53.
- About one injury at work in 240 becomes a skin infection. D84.
- Somebody paid short may leave the job, still owed the wages, and the post is
  open to whoever wants it (`regional/society.rs`). The clinic's and school's
  posts wait for the person who left. The People page has a section on each
  person's work and what they want. D91.
- Figures: `fixtures/reference/industry/household_cooking.json`,
  `fixtures/reference/humans/voice.json` and `wounds.json`.
- Not yet: mealtimes other than when people are hungry, cooking in the town's
  homes, raw food being worse for them, and wounds from an attack going bad.
- The week's digest is now
  `47dcbc1d27e672adb8e584327e5aac024165a80a7a76b96ad6da5a9e357ae0f4`.
  Every other check of the week passed first.

## Babies are babies, and look like their parents — 2026-12-30

- `humans/milestones.rs`: a baby lies where it is put, sits, stands, crawls and
  walks at the ages the World Health Organization measured, some early and some
  late. It cries, babbles, says mama, then words, then two together, then
  sentences, as American parents reported. Before this a newborn held grown-up
  conversations. The People page shows how far each has got. D50.
- A baby who cannot crawl does not wander, and one who cannot walk does not
  fetch and carry. Whoever is its mother has its weight in her arms, and walking
  costs her more for it.
- `regional/looks.rs`: hair and eye colour come from genes carried on the
  chromosomes, one copy from each parent. Skin and build follow the parents
  too. People already on the island keep how they look. Figures in
  `fixtures/reference/humans/looks.json` and `milestones.json`. D66.
- Not yet: words learnt from being talked to, or a child who is carried by
  anyone but its mother, or whose weight tells while she works.
- The week's digest is now
  `4c7f190979e0cd1a5355e0141286377c0f0637cf4ae127bdab65dc6703fe438a`.
  Every other check of the week passed first.

## The sun warms people, and the hot sit in the shade — 2026-12-30

- `humans/sunshine.rs`: light straight from the sun, from the sky and off the
  ground warms whoever is out of doors, as ASHRAE Standard 55 counts it. Cloud
  and trees take it away and a roof stops it. In the cold it saves a jersey;
  in the heat it makes people sweat more. Whoever is hot and resting sits in the
  shade when a tree or a building is near. Held to the code the standard's
  figures come from; `fixtures/reference/humans/sunshine.json`. D52.
- Rain still stands in for cloud, as it does in the climate. Nobody walks off to
  find shade, and nobody burns.
- The world now sends the fires that are burning, and every map draws them.
  The public page's map no longer covers the list of inhabitants.
- The week's digest is now
  `655f369f9d87db0a46a69172fc325928088e9a4c7bee3b40d9570ddc8105c987`.
  Every other check of the week passed first. It was a cool week, so the
  founders sweated and drank as before.

## Fires in the wild — 2026-12-30

- `regional/wildfire.rs`: lightning and people light fires as often as in New
  Zealand. A fire needs fuel, runs downwind, slows on damp ground, stops at
  water and goes out by itself. What burns goes to the air and what dies goes
  to the soil, through the ledger. Figures in
  `fixtures/reference/ecology/wildfire.json`. D90.
- Lightning should light about four a year. Most burn next to nothing; the
  biggest of 12,000 tried burnt 208 km2.
- Not matched, and not tuned: the land burns about once in 52,000 years, where
  New Zealand's sites burnt every 1,000 to 2,000 before people.
- Not yet: fires that reach homes, people or animals, or anyone fighting one.
- The week's digest did not move: no fire started that week.

## Temperament is inherited, and people change as they age — 2026-12-30

- `humans/character.rs`: a child takes 40% of how far its parents stand from
  the average, and the rest is its own. People grow more conscientious and
  kinder into their twenties, steadier all their lives, and less outgoing and
  less curious later. They change places with each other, but only so far.
  Changes come at birthdays. Figures in
  `fixtures/reference/humans/character.json`. D54.
- Not fitted: a grown child resembles one parent within 0.03 of the measured
  correlation of 0.20.
- Tried and taken out: letting temperament steer what people choose. The
  founders, whose genome is blank, have never had their personality count in
  their choices. With today's weights, counting it cut the week's trades from
  626 to 71. It needs weights fitted to real behaviour first. D47.
- The week's digest is now
  `56cff7c66f22befc72dcfb3fbf20933079c2a55b34892e4b4fff1ab690e4ed2f`.
  Every other check of the week passed first, and the founders did exactly what
  they did before.

## Sleep has stages, and a crying child wakes people by the odds — 2026-12-30

- `humans/sleep.rs`: light, settled, deep and dreaming sleep in cycles of about
  an hour and a half, from measured shares, cycle lengths and moves between
  stages; figures in `fixtures/reference/humans/sleep.json`. D53. Not fitted:
  how often people come back to settled sleep in a night agrees within 15% with
  a study that counted it.
- A hungry small child used to wake its carer at once, every time. Now it cries,
  and each minute may wake any grown-up in the home. Those nearer, in lighter
  sleep, or who have had a quiet night wake sooner. Woken for nothing, they
  drop off again into light sleep.
- Being hit wakes a sleeper.
- No other noise wakes anybody yet.
- The week's digest is now
  `0c3e005348430b24b602dea26d0515413c9dda8029a653de9094f247bc16439c`.
  Every other check of the week passed first.

## People sweat, get thirsty at work and rest when too hot — 2026-12-30

- `humans/heat.rs`: ISO 7933's predicted heat strain. Work and hot weather warm
  people and make them sweat; they feel hot as they near 38 °C and put any job
  down there. Held to the standard's own examples and to the code they come
  from; figures in `fixtures/reference/humans/heat.json`. D52.
- The sweat has to be drunk back. The rest of what people lose is now 1 mL for
  each kcal they would burn at rest, and the water in what they eat counts
  (D80). Both founders now drink nearer to what the Institute of Medicine says:
  2.52 and 2.24 L a day (2.14 and 1.58 before), against 2.96 and 2.16.
- The standard covers one shift. Over days, sweat left over from each bout of
  work took the core down to 34 °C, so the core is held at what the work alone
  brings it to. Walkers meet the air at their own pace, as the standard says.
- People dress for the heat still in them: no jersey straight after work.
- Nobody seeks shade, and the sun warms nobody.
- The week's digest is now
  `6b4c197ffd8b2884f59aa12b211e61cbc2febed6191a52f41d5b766785fbaa31`.
  Every other check of the week passed first.

## People dress for the weather, feel the cold and light the fire — 2026-12-30

- `humans/warmth.rs`: people put on what the air, the wind and their work call
  for, up to the warmest clothes they have. Past that they feel cold, then
  shiver, which costs food, and past that they cool. The heat balance is ISO
  11079's; figures in `fixtures/reference/humans/cold.json`. D52.
- The cold go indoors, and to the fire. The founders' log burner now heats the
  lounge only when somebody awake at home would be cold there without it, and
  burns what the room loses. It used to burn 4,446 kWh a year of heating
  whatever the weather. D59.
- Homes in the town with power are warm; without it they are as cold as outdoors.
- Everybody has one full set of clothes. Nobody makes, buys or wears them out,
  and rain does not wet them. Heat still uses the inherited constants.
- The week's digest is now
  `6aa72e5f0e5f21d17ed839506de9bae6b1d532d8f650b607cf9432bc542d2ce2`.
  It was 14 to 19 °C, so nobody lit the fire. The founders sat out in the wind
  a little cold for 14 and 21 minutes. Every other check of the week passed
  first.

## People have to be together to talk or touch — 2026-12-29

- A map cell is 2 km wide. People could talk to, give to, make love to, hit
  and watch somebody in the next cell, and the founders could talk to each
  other from anywhere on the island. Now they have to be in the same cell, or
  both at home in the founders' house, which stands where four cells meet
  (`humans::Whereabouts`). D89.
- Somebody looking for company who has found it now stays with them.
- Shouted words were still understood three times in four at 90 m (Meyer et
  al. 2018, `fixtures/reference/humans/senses.json`); nothing carries 2 km.
- The week's digest is now
  `92d7b96fb6c6a5be3bd3032be5483953dfada5dfa42f08dad5a5d465afa3d698`:
  the founders no longer talk while apart. Every other check of the week
  passed first, with its figures all but the same.

## Chickenpox passes from the settlers to children born here — 2026-12-29

- `regional/chickenpox.rs`: most grown-ups carry chickenpox from before they
  came. Now and then it breaks out as shingles, more often with age, and gives
  chickenpox to people they live or talk with who never had it: mostly
  children born here. It brings fever and pain, is over in about a week, and
  very rarely kills. D88; figures in `fixtures/reference/humans/chickenpox.json`.
- Expect it to be rare. At New Zealand's rates the 17 people alive after the
  test year get shingles about once in 25 years between them, and one bout
  infects one child in seven at home.
- Older saves load: everybody is looked at for having had it in the first hour.
- The week's digest is now
  `58487c09d2196abc89293d0cf401e08aa39f9930269331439cb36be2dec45827`.
  Only the record of who has had chickenpox changed it: without that record
  the week still gives `ed1a4697…`.

## Stone houses are made of stone, by people who can build — 2026-12-29

- `TimedActionRequest::QuarryStone` (`quarry_stone` in the gateway and the
  Python SDK): break rubble out of hard rock where one stands. It takes real
  hours, is dangerous like mining, and goes to whoever did it. D87.
- A stone house used to be 150 kg of timber and no stone, open to anyone
  whose knowledge timer had run for decades. It now takes about 62 t of stone
  as well, some 300 hours, and somebody practised at building; lessons count
  (`Skills::is_practised`). D46.
- Only outside agents ask for either so far: nobody native quarries or builds
  in stone by choice.
- Stone is not hauled: like timber, it is used wherever its owner builds. D87.

## Bodies age and need food to grow, and people cannot see in the dark — 2026-12-29

- `regional/fitness.rs`: stamina now goes on falling after 50 (FRIEND, to
  70-79; it used to be held at the forties' value for life) and the lean share
  of the body follows age from 8 to 85 (Kelly et al. 2009; it used to be a
  25-year-old's at every age). Muscle is not built out of a shortfall: the gain
  shrinks with the week's energy deficit and stops at 500 kcal a day, and
  strength still rises (Murphy and Koehler 2022). D65.
- `regional/sight.rs`: once it is darker than the end of civil twilight
  (3.2 lux), people make out only the ground they stand on. They used to spot
  food and water kilometres off at midnight. They can still walk to places they
  know. D86.
  `tests/island_night_arrivals.rs`: eight people put ashore alone after dark,
  knowing nothing, are all alive and fed two weeks later. The full-year test
  says little about this: the town eats from its stores.
- Older saves load: the week's hunger starts empty.
- `WEEK_DIGEST` moved to
  `ed1a4697cd80c3f0a3b8e912e5dfd28102ab1936a63b08c4b869c84245406ac1`:
  what people know of the ground and what their bodies are is in it. No other
  figure of the week changed.

## People teach, share food, and take after their parents — 2026-12-29

- `regional/skills.rs`, `Skills::show`: when two people talk, whoever does a
  job at a practised hand's pace shows the other. Five minutes makes a beginner
  1.7 times as fast (Morgan et al. 2015); practice does the rest (D64).
- `regional/helping.rs`: somebody in the town who chooses to give, and has food,
  gives a meal to their closest friend there who is hungry, has none and cannot
  buy any. It comes out of their own household's food (D49).
- Fault found on the way: a child born on the island grew to a height drawn at
  random, with nothing of either parent in it. It now follows both parents'
  (`humans/growth.rs`, `inherited_height_cm`, D66). Children already born or
  on the way keep theirs.

## People get hurt at work — 2026-12-29

- `regional/accidents.rs`: every hour of work carries New Zealand's chance of
  an injury claim for that trade, and of its being serious or fatal
  (`fixtures/reference/humans/accidents.json`). Forestry and farming are the
  most dangerous, an office the least. Paid shifts, felling, panning,
  building, splitting wood, fishing and boat building all count.
- An injury goes into the body as a blow does: they feel it, slow down, lie up
  and heal over weeks, and a town household needs the doctor. A fatal one
  kills. `IslandLife::accidents` lists every one, and is saved.
- Fault found on the way: anyone badly hurt, by a blow too, lay still and
  stopped eating, and without food a body does not heal. The hurt now eat and
  drink (`dying::Dying::weigh`).
- D51 says what is left out: accidents at home and infected wounds.

## Small children are fed by somebody — 2026-12-29

- Until now a child under five got a full stomach by wanting food, whether or
  not there was any, and external agents' children were topped up beside a
  guardian. Neither took food from anywhere. Both are gone.
- `regional/feeding.rs`: mothers nurse, and eat and drink it back; from five
  months children eat from the household's food; a hungry one wakes somebody,
  who goes out if there is nothing. With nobody and nothing, they starve (D85).
- Under-18s' basal rate comes from FAO/WHO/UNU's equations by weight (D22).
  The adult equation gave a baby an adult's reckoning.
- The town's first children had no recorded parents, so nobody nursed the
  babies, they wandered off alone, and the rule against close kin could not see
  their families. `record_town_parentage` gives them the couple they came with;
  older saves get it within an hour of running.
- The first year run with this passed every check and killed 14 of the town's
  15 people, from about day 108, of thirst. Four faults, all fixed:
  - `settle_in_town` gave children the bodies of the adults they would be, and
    they then grew: a baby of five months weighed 133 kg. No mother can nurse
    that. An old fault, hidden while children's food came from nowhere.
    `build_spawned_human` now sizes children; `mend_old_town_children` puts
    older saves right in their first hour.
  - A hungry baby sipped each minute's trickle of milk, so its mother never
    slept. The breast now fills between feeds, at the cited 11 a day.
  - A tired-out brain chose rest even awake and dying of thirst.
  - A forager owing for such children set out to pick for 25 days. A trip away
    from home is now twelve hours at most.
  `slow_a_year_…` now fails if anybody dies.
- The state digest now covers accidents, illness and milk.
- `WEEK_DIGEST` moved to
  `c02bdd4672a4f4ad82f644b16aa2c01258b88a66ade328ea21db40ac6c336e8d`:
  parents in the town see to their children, which reaches the founders through
  the food they share. Every other check of the week passed first.

## People fall ill, and the doctor can help — 2026-12-29

- `regional/illness.rs`: skin infections at a cited rate, with pain and fever
  over five-day courses. Untreated, a tenth of the ill die
  (`fixtures/reference/humans/illness.json`).
- The doctor cures nearly all of them while the clinic's 40 capsules last.
  That is two courses, and nothing on the island makes more (D84).
- Somebody ill gets up for the doctor, and an adult goes for a child. Someone
  outside the town walks in. Founders could not see their own clinic's doctor
  before; now they can. The fee is the same for everybody, and whoever cannot
  pay it is not seen.
- There are no colds on purpose: nobody arrives to bring one.

## Boats drift and people swim — 2026-12-29

Owner: "if they hop out they are in the water swimming not forced inside the
boat", "the boat shouldnt stay where they left it unless anchored? otherwise
it would drift with the wind and tide", "everything needs to work off
physics".

- `regional/at_sea.rs` holds it all; the figures are cited in
  `fixtures/reference/humans/water.json`, and D83 lists what is left out.
- A boat has a position in metres. It stays put only tied up, aground or at
  anchor. Otherwise the current, the tidal stream and the wind carry it, with
  or without anyone in it, while they fish or sleep too.
- Rowing adds to the drift. A rower steers to hold their line, arrives when
  they arrive, and is refused (`CannotMakeHeadway`) when wind and water are
  too strong. The old speed limits of 0.5 and 6 m/s are gone.
- Leaving a boat away from the shore puts a person in the water. They swim,
  drift, cool and tire, and reach land or a boat, or drown. Nobody walks on the
  sea any more: before this, someone idle in a boat could stroll off it.
- New actions, for native and external people: `DropAnchor`, `RaiseAnchor`,
  `Swim`, `SwimToVessel` (gateway and Python SDK: `drop_anchor`,
  `raise_anchor`, `swim`, `swim_to_vessel`). A boat can be stepped into only
  from the shore it lies against; otherwise it has to be swum to.
- Old saves load. Whoever stood where a boat was is in it, and the boat is
  taken to be tied until somebody moves it.
- A hungry fisher rows home with what they have caught so far. Before, a
  fishing trip cut short lost the whole catch.
- The wind raises waves, and a big enough one turns a loose or anchored boat
  over. It floats full of water until it washes ashore, where it is tipped
  out. Whoever was in it holds on, or swims if the shore is close.
- Somebody out in a boat also rows home when the sea gets up enough to
  capsize it.
- About one person in four cannot swim. They refuse to get in the water
  (`CannotSwim`) and drown in about a minute if they end up in it with nothing
  to hold. The founders can swim. Nobody can learn to yet.
- Tests: `crates/mk_engine/tests/at_sea.rs`.

**Home is where the house is.** Somebody who walked off the estate counted, for
one step, as still in the room they had left, so wherever they had walked to
was remembered as home. They then went "home" to open ground, looked for
shelter there and got hungry, and work such as the pay went undone. A room now
shelters only somebody who is on its cell (`regional/humans.rs`). In saves from
before this, a wrong home puts itself right the next time that person is under
their own roof. `WEEK_DIGEST` moved to
`d7dcc501777a80bfb4b7f76724a8f12dd3edbb684c6c38ff4be70381b7887aba`;
with this change alone taken out the week still gives the old value. Test:
`where_somebody_has_walked_to_does_not_become_their_home` in
`crates/mk_engine/tests/hybrid_society.rs`.

## Time in the world runs faster — 2026-12-29

At `max`, the live server went from 2,157x to 10,184x real time, measured one after the other on
the same busy four-core machine (default scenario, 17 people, 60 seconds each). `island_bench`
steps went from 15.9 to 6.8 ms and a save from 36 to 12 seconds. Nothing that happens changed:
3,000 steps give the same state digest before and after (`56d29211…4e18`), and each rewrite below
gives the old answer to the last bit.

- **Trees.** Every six hours each stem's width was found by sixty halvings. Newton's method now
  finds it first and only the last few are weighed, on every core.
- **Memory.** Each person's recent experiences were turned into JSON trees every minute. They are
  kept as themselves; the saved form is the same.
- **Choosing.** Someone deciding went through all they remember once per option, now once.
- **Folders** are written side by side, **saves** go to the compressor through a buffer, and
  digests hash in blocks.
- **The dashboard** adds up every tree and cell once a simulated hour, not every step, and at high
  speed leaves ten times as long as a digest took before taking the next. So at `max` the digest
  shown can be some hours old; the page says which tick it is from.

**The default speed is now one of the island's days every two minutes** (owner, 2026-12-29), for `island serve`
and an island run inside the desktop app. The island's day is 36 hours, so that is 1080x. It was real
time. `--speed real` gives that back. An external agent that takes ten seconds to answer has let three
island hours pass, so run those slower.

`island_bench` now prints the state digest, so a change meant only to be faster can be checked.

## People feel what happens to them — 2026-12-28

Everyone has the canon's 131 emotions and traits, each moved by something real in their life or
body (D78): 31 everyday emotions, 85 named ones and 15 dark facets.

- **What happens matters** (`humans/feelings.rs`): pay and going unpaid, eviction, power cut and
  restored, gifts, love, refusal, food found or gone, births, deaths and violence stir feelings.
  Each fades at its cited rate, from half an hour to five days.
- **Who did it matters**: a wrong is held against the person who did it, eases over months and is
  made up for by gifts. Somebody who attacks goes for whoever they hold most against.
- **Violence is neither barred nor pushed.** It comes from anger, malice and grudges, and guilt
  holds back those who can feel it. Nobody is exempt, the founders included.
- **Couples stay couples** (D79): partner first, then whoever they are closest to.
- **Seeing it**: a person's page lists what they feel most, what lies beneath, their grudges and
  their dark side.

**Bugs found on the way.** Partners were picked by who stood nearest, so couples broke up at random.
Ordinary tiredness counted as illness, so everyone was permanently sick (D80). Townspeople took one
minute's drink and wandered off, so they went about badly dehydrated and in fear for their lives;
they now drink with their meals (D80).

## Wages, rent and the founders — 2026-12-28

A year's run showed a town with no money: each home owed about $37,000 in rent and had no power,
while the founders held $527,000 each. The owner decided three things:

- **The founders make up unpaid clinic and school wages** while they have the money
  (`town::OWNERS_COVER_PAY`, `IslandEconomy::owners_cover_pay`, D82). `FundEnterprise` is still how
  money goes into any other business.
- **Rent is a quarter of a household's pay**, at most the national median (D82). Debts already run
  up in older saves still stand.
- **Gem-D and Gem-K can die.** Their businesses, homes and money pass to their heirs, and a
  business with no grown owner has its pay processed by its own staff (D81). Use
  `IslandEconomy::owners`, not `FOUNDERS`, for whoever pays or is paid as owner.

`WEEK_DIGEST` moved to `716c4a01a234b684f24a5ff4695efa0c4b1c7d309ccc3c3aa60514e70d06dec7` with the emotions, drinking with meals and these three
changes. The release week passed every other check first: 62,390 audits, no food or water
shortfalls, the founders asleep at home 103 of 104 sleeping hours.

## The town has homes, bills and things to buy — 2026-12-28

- **Homes and power** (`regional/housing.rs`, D70): each founding household rents a home on
  the town cell from the founders' Gem Homes and buys power from a hydro plant on the estate's
  river. People keep back a month's food, then pay rent, then power. Power is cut after a month
  with nothing paid. Arrears are written up by whoever keeps the books; nobody is put out
  unless a person chooses it.
- **Buying a home** (D76): a grown tenant can buy at the national median price if the bank
  would lend to them. On town wages almost nobody will.
- **Clinic and school** (`regional/services.rs`, D71): with no government, the clinic
  charges for consultations. The school charged tuition until 2027-01-01; now it is free and Gem-D pays its staff.
- **Bottled gas and petrol** (`regional/bottled_gas.rs`, D73, D74): homes buy gas only by
  choosing to. The refinery makes petrol, refills the estate's, and stops when a tank is full.
- **Sheep** (D75): the estate farm keeps the smallest flock safe from inbreeding and sells lamb.
- **Wear** (D31, D72): growth falls where a soil is worn below where it began; hydro plants count
  their hours towards an overhaul.
- **Hauling** (D40): hauls go round buildings and the sea, and vehicles stay where they were left.
- **Seeing it**: homes and power on the Town page; the town and the oil fields in the 3D view.

**Bugs found on the way.** The new tank limit gave the refinery-gas tank no room, so the refinery
never ran. Logs on a dead person's vehicle could never be moved again. Both have tests.

`WEEK_DIGEST` moved to `50cf75b6fb9dd80aef5937756e1fbfb941d96749aa97711954e4a6abf81ba770`. A walk to
a stall that has sold out now has its own count (`Shortfalls::sold_out`), shown on the Food page, and no
longer counts as finding no food.

**The town was murdering itself.** The first year test balanced its books and left 13 of 15
townspeople dead. They were not hungry. What people learned about each action added up for ever
instead of settling, so after about 137 days everything they had ever done felt worthless and the one
thing nobody had tried, attacking somebody, won. Attackers also always hit the first person on the
register. Both are fixed at the cause (D77); violence is not barred, only no longer the default. The
same change showed people talking for most of every waking hour, so company now satisfies them, as food
does, and they work more. No save needs converting.

**What to know**

- What makes people angry came afterwards: see the section above (D78).
- Fees cannot pay for a doctor and two nurses in a town this small, so its owners make up what is
  short on payday while they have the money (the owner's decision, 2026-12-28).
- Nobody buys the refinery's residue. When it fills its tank and diesel or petrol runs low, it goes back
  down the wells and the refinery starts again (D73).
- The year test (`island_industry_acceptance`, slow) now also checks that power sold matches power
  metered and that every rent bill is paid or owed. Its result is recorded on the pull request.
- The year on `9519bb8` (2026-12-29, 76 minutes in release) passed: 3,204,422 carbon and 10,373
  water audits closed and the save resumed exactly. All 15 townspeople and both founders lived and
  one baby was born. At the year's end no home owed rent, power or school fees and all had power. The founders held
  $490,858 and $491,030 of the $529,000 each started with. The clinic, school and farm ended it
  nearly empty ($175, $344 and $204). Gem Petroleum refined
  2,385 m3, thirty days at its full rate, so it stopped after about a month with a full tank; nobody
  is employed there (D58, D73). The wave code came after this run and only acts on boats.

Evidence: `island_housing` (11), `island_services` (4), `island_bottled_gas` (4),
`island_industry_chain` (8), `island_stall` (7), `island_fuel_depot` (2), the release week (5 of 5).

## People make friends and tell each other where food is — 2026-12-26

Everyone now keeps the hours they have spent talking with each person they know
(`humans/bonds.rs`). About 50 hours makes a casual friend, 90 a friend and 200 a
close friend (`fixtures/reference/humans/relationships.json`). It changes what
people do:

- Looking for company, they walk to the closest friend in sight, and talk to
  friends far more than to strangers, though not only to them.
- They mourn a close friend; before, only kin and partners were mourned.
- Whoever talks tells the other of the nearest food and water they had not
  heard of. What is passed on can be out of date.

Households and the founders arrive as close friends, everyone else as strangers.

**Measured** on seven small islands (91 townspeople, 14 days, before and after):
43% of people's talk is now with their own household, against 16%, and it rose on
every island. They talk 4.9 hours a day against 3.7. After two weeks they know
of 52 places with food on average against 31, and nobody had to go searching
blind, against 6 times on one island. Nobody made a new friend outside the
household: the most any two strangers talked was 29 hours. Whether 4.9 hours is
realistic was not checked against a source.

**Not done**: friendships never fade, help and trust ignore them, and town
children have no recorded parents, so they are mourned as close friends. See
D49.

`WEEK_DIGEST` moved to
`108483260fe82b85c005d10b8baf7d3403ad8c1a9e17f2ad96a346652f700ac0`
because each founder now carries the hours they have talked and what they have
been told.

The simulation itself did not get slower with the last two changes (four days
on three islands: 56.9 and 54.4 s before them, 54.5 and 54.2 s after); this one
adds about 2%. So the longer CI run on pull request #8 was not the engine.

Evidence: `island_bonds` (8 tests) and the unit tests beside the code.

## What happens to people moves them — 2026-12-26

Joy and sadness now answer events (`humans/emotion.rs`): the death of kin or a
partner, a child's birth, pay that comes or falls short, finding food after
looking for it, and walking to a remembered patch that has gone. They come at
once and fade over 35 and 120 hours (`fixtures/reference/humans/emotion.json`).
A widowed partner grieves; before, nobody but blood kin did.

The two make a mood, and mood tilts choices (`autonomy::choose_in_mood`): people
in a low one seek company and new ground, people in a good one work and rest
more. Hunger, thirst, danger and bedtime still come first.

**How far to trust it.** The directions and odds are from a study of 28,000
people, but how strongly they weigh on a choice here is a rough fit. Over five
days, 29 bereaved townspeople on seven islands spent 19.5% of their waking time
seeking company against 15.7% with the mood taken away, and 9.9% working
against 10.5%. On three islands the fit had not seen, no single effect was
clear of chance. See D48. More people and longer runs would settle it.

`WEEK_DIGEST` moved to
`028ae548c8ce9719f7a5fbb4bb56c6b95237f74efe2fed0a015305a61dc9d04b`
because each person now carries the two feelings. Nothing the founders did in
the week changed.

Evidence: `island_feelings` (7 tests) and the unit test beside the code.

## People remember where food is — 2026-12-26

People used to know of every bite within a day's walk, seen or not, and always
took the nearest, however picked over. Now each person knows only the ground
they have seen (`regional/place_memory.rs`, `IslandLife::known_places`):

- They go where they expect to be done soonest, walking and picking included,
  so a full patch next door beats a picked-over one underfoot.
- What they remember can be out of date. Whoever walks to a patch that has gone
  finds it bare, remembers that, and does not go back for it.
- Whoever knows of nothing in reach walks to the nearest ground they have not
  seen, to look. Someone in the middle of a task comes back to it.
- With no water in sight, they walk to the nearest water they remember before
  digging.

Nobody tells anybody else what they know, and nothing is forgotten: no
forgetting rate for places was found to cite. See D47. Old saves load; people
in them learn by looking.

`WEEK_DIGEST` moved to
`ac2f97a2e6e72a75f99e603c5b59c7795c056602fb7b609be83b84669c35e05f`
because the founders now choose where to gather this way; everything else in
the week passed first.

Evidence: `island_place_memory` (5 tests, of which three fail with the old
search put back). `island_stall::nobody_buys_without_money` now checks only
those without money: the founders have some, and may go shopping.

## Wages can buy food — 2026-12-25

A new town has a one-hectare potato garden and a stall beside it
(`regional/stall.rs`), run by the founders' Gem Estate Farm with one grower.

**Growing.** The stall opens empty. The crop comes only from the grower's
worked hours, at the yield and labour of people who farm by hand, less the
seed kept back, and it leaves the living biomass of the town's cell. The grower
is paid for garden work there is to do, not for standing in it.

**Buying.** Hungry people see the stall as food if they can pay. They choose
the quicker of shopping and gathering. Shopping takes 42 minutes, the money
goes from the shopper to the farm, and the potatoes go home with the shopper.
Anyone living in the same household eats them. The founders shop there too.
Nobody minds the stall: it has an honesty box, and nobody steals.

**Whose food is whose.** All plant food is still one stock in the ledger. The
farm's and each buyer's share is recorded in `SocietyState::holdings`, and the
founders' pantry is what nobody holds. The founders used to be able to eat food
that belonged to somebody else.

**Not everyone gets paid yet.** The clinic and the school still earn nothing,
so unless the owner approves founders' money (`FundEnterprise`) their staff get
payslips and no wages, and only the grower can shop. Three weeks of the test
town (seed 16, one run each), nobody dying in either:

| | Clinic and school unfunded | Funded with $20,000 each |
|---|---|---|
| Households with a wage that bought food | 1 of 5 | 5 of 5 |
| Potatoes grown | 241 kg | 217 kg |
| Stall sales | $219 | $511 |

Sales include the founders'. `Buy` is still not something a native mind
chooses by name: people shop because they are hungry. An external agent's money
is spent only when the agent chooses `Buy`. Nobody under 18 shops.

Towns founded before this have no garden and load unchanged. Choices, not
measurements: one hectare, three days' shopping, an hour's work before the
grower goes in. See D69 for what is simplified.

`WEEK_DIGEST` moved to
`4cfe562f28ddf93b8dc43d620b7e62193b589e3e5cf91a308ace6748cc303c70`;
everything else in the week passed first.

Evidence: `island_stall` (5 tests), `island_work_and_food`, `minor_protection`.

## Nobody is paid without working, and nobody is fed without food — 2026-12-24

**Work.** `ActionKind::Work` was never in the list a human mind chooses from,
so staff hardly worked. Anyone with a job and hours left in the fortnight can
now choose it (`IslandLife::open_jobs`), more readily the less money they have.
They walk to the town, and `town_work` books only minutes spent there working:
being there without working earns nothing, nor does a minute spent out for food
or water. Nobody is made to work, and `Buy` still cannot be chosen, because
nothing is sold to eat.

**Food.** Standing on green land used to feed a body, and the town's people
were on no food account at all. On the island a body is now fed only by food
that person ate (`IslandLife::feed_body`), and everybody burns food, the town
included. People see food only where there is some to eat, and walk up to 10 km
for it. Whoever finds none lives on their body's stores and then dies of
starvation. Children under five are still fed without food being counted.
Foraging stays open to everyone, so somebody who never works can live by
gathering, at a real cost in hours.

**The larder.** Meals take time, at the pace people eat (a day's food in the
time use survey's 64.5 minutes). At home a trip brings back what the household
owes and a day's food besides, and whoever finishes a meal and leaves less than
half a day's goes out for more. Someone away from home whose own larder has
food walks back to eat it. Somebody hungry at home does not wait for whoever is
already out. Those thresholds (`STORE_LOW_DAYS`, `HUNGRY`) are choices, not
measurements.

**Out gathering.** Foragers used to starve beside a full bag and to gather in
their sleep. Now they stop to eat what they have picked once they are hungry
(`eat_while_picking`), rest at night, and, away from home, stay until they have
replaced what they owed and what the trip itself burned. Foraging skill counts
meals gathered, not trips: a day in the bush used to teach no more than a
snack.

**Bed and board.** Someone who sits down to eat finishes the meal
(`IslandLife::at_table`) and does not fall asleep over it. Hunger wakes a
sleeper who has had some rest (`too_hungry_to_sleep`; the two thirds of their
glycogen gone is a choice). Going home for shelter or bed is a walk at walking
pace: it used to burn that much energy while covering ground six times slower,
so people starved one cell from their own larder. These last two are in the
shared human code (`humans::step_on_with_decisions`).

**The founders' week.** `WEEK_DIGEST` moved to
`5db239f4f9b316aa2c35cc335c6b10032dfd32fd4af07915cc9b3e8699caa42f`.
Everything else in the test passed first, with the same digest on two machines.

**Feeling it.** `humans::dying` senses, from the real body, which of thirst,
starvation, cold, heat and wounds is nearest to killing somebody and how near
it is. It is zero in ordinary life. It drives their pain (which used to ignore
wounds), an immediate fear that wears off over days once they are safe, their
choices (what might save them gains, everything else fades, and a job is put
down), their thoughts and speech, and how fast they walk and gather. The
inspector shows it. Where it is first felt (a third of the way to death), the
half of their strength lost at death and the day it takes to calm down are
choices, not measurements.

**Tasks.** Someone in the middle of a timed task goes out for food and water
and comes back to it, and the task stops while they are out.

In a two-week run (seed 16, small test island) everyone lived and the four
clinic and school staff worked 113 hours between them, 49 of those in the first
two days; before, they worked 0.2. That is still far from the 320 hours of four
full-time jobs: gathering and eating take most of the day. Three of the nine
townspeople were at the starvation level of glycogen (0.15) at the end of some
day, four times in all, and recovered. This is one run: seed 16 is the only one
of 1 to 40 that makes a valid island at that size.

Water still has the old shortcut: wet ground quenches whoever drinks there.
Evidence: `island_work_and_food` (6 tests),
`hybrid_actions` and the unit tests beside the code.

## Somebody has to process the pay — 2026-12-24

Payday still comes every 14 days, but nobody is paid until somebody has done
the work of it (`TimedActionRequest::ProcessPayroll`, 1.5 hours a business by
hand, `pay_run_hours_by_hand`). That is the business's administration team, or
its owners until it has one (`IslandLife::payroll_processors`). The founders do
it as a duty, after food, water, shelter and rest; someone an external agent
acts for has to choose it (`process_payroll`). `HireAdministrator` (`POST
/api/world/enterprises/admin`, or Hire an Administrator on `/god`) offers the
job to townspeople without one, and each decides by their own will. External
owners offer it with `admin: true` on `offer_employment`. `RunEnterprisePayroll`
now only calls payday early.

If every owner is dead and there is no administrator, the pay waits: shares do
not pass to heirs yet.

Evidence: `island_payday` (12 tests), `hybrid_society`, `hybrid_industry_town`,
`island_economy`, `portal_security` and the console tests.

## Paydays run by themselves — 2026-12-23

Phase 4b is not finished: food and timber, rent and bills, home and business
sales, staff cottages, hydro wear and soil nutrients are written and tested,
but only tests switch them on. This is the first of them to run on the real
island.

Do not simply switch food and timber on. It now needs hours worked and takes
its yield from real land, but `docs/ROADMAP_AUDIT.md` lists what is missing.

Every business now pays its staff every 14 days, on new islands and on older
saves. A business that is short pays what it can and owes the rest. The owner
approves founders' money with `FundEnterprise` (`POST
/api/world/enterprises/fund`, or Fund a Business on `/god`). The clinic and
the school have no income yet, so without it they pay nobody. Late wages of
someone who died go to their estate or its heirs.

Evidence: `island_payday` (7 tests), the API and console tests, and the
release week. WEEK_DIGEST moved from `62ecd2b8`; clearing the next-payday field
gives that value again.

## Rolling back the island under a newer gateway — 2026-12-23

`island rollback` puts an earlier save in place and cuts the command log back
to it, keeping both originals. `maer-gateway ... rollback-status` compares
accounts and the sealed ledger with the running island, and `rollback-repair`
relinks accounts and sends a lost cutover again. Credentials never go back.
The operator view now lists applied `reconciliations`, and the gateway answers
`ledger_not_imported` to an account whose old balance has not arrived. Island
and gateway must be upgraded together, because the gateway needs that list.

The earlier advice to move the log away was wrong: a save does not hold its
own history. Steps are in `docs/agent-world/REGIONAL_PARTICIPANTS.md`.

Evidence: `island_rollback` (4 tests), the rollback test in `run.rs`, and
`scripts/test-island-rollback.py` with real processes, now also in CI.
`rollback` cannot tell two runs of one scenario apart.

## Crash recovery and digest portability — 2026-12-22

`island serve --resume --log` used to load the last save and ignore the log;
the next command then overwrote it, destroying everything accepted since the
save. It now replays those commands before listening
(`IslandLife::recover_commands`). A snapshot records which commands of its own
tick it holds, because a paused island takes several at one tick. Older
snapshots still load, and are refused only when that is ambiguous.
`/api/health` reports `degraded` when a save or log write fails.

Verified: engine recovery, replay, snapshot and embodiment suites; the whole
`island` package; Clippy for `mk_engine`, `island` and `mk_civilisation`; and
the live two-participant drill, which kills the island and gets three logged
commands back.

## Command log without a size limit — 2026-12-22

The backend rewrote its whole command log for every batch and stopped
recording at 64 MiB, after which a crash lost every newer command.
`regional::command_journal` now adds one line for each command. The 64 MiB
limit still applies to any single JSON value the reader accepts. Old logs load
and are converted by the first new command. A line cut short by a crash is
dropped and reported; damage elsewhere is refused by line number.

`/api/timeline` and the provenance view send the latest 1,000 entries with a
`total`, because clients refuse replies past 16 MiB.

Evidence: `island_command_journal` (8 tests, one past 64 MiB), the live kill
drill with a half-written line, and a manual run on a full 128 KiB filesystem:
all accepted commands stayed readable and it caught up once space was freed.
The server still holds the whole history in memory.

## Portable maths — 2026-12-22

Owner-approved. The engine's results depended on the system maths library, so
one seed gave different weeks on different Linux images. `mk_core::portable_math`
now supplies those functions at link time, from the `libm` crate pinned to an
exact version. No call site or imported human code changed.

The WEEK_DIGEST of that change was `62ecd2b8…`. It was the same with glibc's FMA and AVX2 paths on and off, which previously
gave two values. All printed week figures are unchanged and the year-weather
test passed. The week took 175 s against 147 s before, run side by side.

The planetary ten-step hash moved for the same reason, from `66d0b560…` to
`441cd55f…`. With the module switched off, the same commit gives the old hash.

Digests, and full replays of logs recorded before this change, do not match
earlier ones. Old saves load and carry on. Stop cleanly before upgrading, so
no logged command is left to replay under the new maths. Deep-time caches are
rebuilt once.

## Feature roadmap work from b66fe5f

Objective: address [the audited roadmap](docs/ROADMAP_AUDIT.md) in the existing work
checkout. The baseline audit is preserved with remediation notes.
Implemented the first participant integration slice in mk_civilisation and the
Python SDK/MCP client. Operator procedure and limitations are in
[REGIONAL_PARTICIPANTS.md](docs/agent-world/REGIONAL_PARTICIPANTS.md).
The initial HTTP test failed with 404. Now 56 gateway package tests, 25 Python
tests, focused Clippy, formatting, repository contracts and the live two-client
integration test passed locally. The installed-backend CI job now runs that test.

Added queue-scoped receipts to the island and gateway. A missing SDK method
initially failed the live test. The new SDK and MCP checks now pass against
the rebuilt release backend, including cross-account denial. The island package
passed 129 tests with three slow timing tests ignored. See the
[concurrent read benchmark](benchmarks/README.md) for the 180-read burst
and shared peer throttling limit.

Gateway revocation now reaches the regional scheduler. The offline drill
first reproduced active control after gateway restart. After the fix, both
offline self-service revocation followed by restart and live operator revocation
passed with both inhabitants alive. The 56 gateway tests, focused Clippy,
formatting and repository checks passed again.

A delayed MCP disconnect previously undid a later reconnect. Participant
lifecycle commands now check the admission and share the engine's bounded
1,024-ID window. The rebuilt release island passed the wrong-scenario,
gateway restore, duplicate ID and changed-action tests. All seven embodiment
tests passed, including snapshot retry denial and deterministic replay.
Clippy passed for all targets in mk_engine, island and mk_civilisation.
Use the replay scenario digest from the operator endpoint for any new
gateway database. See the migration warning in the participant guide.

The optional island replay flag `--provenance-json` observes applied results
during bounded replay. A missing harvest actor was reproduced and the new
export passed mixed-work attribution and digest checks. The release CLI
also passed the two-client drill, secret redaction and over-budget rejection.
Focused action, recovery and embodiment tests passed (17 tests). The broad
suite began before this export was added. Its 1,615 tests passed with
34 ignored. The island documentation build failed on a stale engine library.
After rebuilding both packages, both documentation targets compiled and
all 11 portal and replay budget tests passed. The full suite was not repeated
on the final export changes.

The accelerated three-generation case now runs with the standard engine tests.
Both lifecycle cases passed, as did the separate industry, town and disaster
recovery tests. Natural population and integrated annual trends remain open.

The participant drill uses a planned shutdown to copy the island snapshot and
gateway database, then restores both copies. A second recovery kills both
processes and checks that durable credential revocations apply again after
island rollback. Human records use the original path during the drill.
Recovery of later world commands and a separate restore of the human record
store remain open.

The spectator skip link and watchlist focus were checked in Chromium across a
live refresh. The 92 web tests and ten portal security tests passed. Screen
reader verification remains open.

The three-minute mixed traffic trial completed 270 REST, MCP and spectator
reads and 30 applied transfers at default gateway limits. The workload returns
each payment only after it settles. Earlier simultaneous returns failed when
the receiving account had a zero balance. Maximum capacity remains open.

## Production readiness validation on work (baseline 4020107)

Started clean and matched origin/main. No external deployment. The installed
release built with `deploy/build-release.sh` was copied outside the checkout
and run on loopback with the service's data, log, snapshot, autosave and resume
flags. Health reported running with on-disk storage. SIGTERM saved tick 4
in 99.2 seconds. A copy of the state directory resumed from latest.mks,
served tick 5, and saved again in 121.5 seconds. Both shutdowns were within
the unit's 300-second limit. This exercised the binary. Live systemd and TLS remain unverified.

Container testing caught missing autosave/resume flags and unreadable input
files in owner-only checkouts. The Docker entrypoint now shares systemd's
state flags and the release script and image make packaged fixtures readable.
Under umask 077 the rebuilt scenario is 0644 and its directory is 0755.
Built deploy/Dockerfile with the optional CA mount documented in deploy/README.md.
With Docker networking disabled, the non-root backend returned HTTP 200 on
health and world requests, saved tick 1 on stop, resumed from latest.mks
on restart and saved tick 2 on the second stop (49 seconds each).
Use a persistent volume and a 300-second stop timeout.

Passed repository contracts, formatting, headless workspace Clippy, 104 Node
dashboard/script tests, 7 computer-service tests, npm audit and 25 Python tests
with sdk/python/requirements-mcp.txt. cargo-audit 0.22.2 passed under repository
policy with 13 warnings. The Linux backend tree excludes heapless and rustix.
It includes unmaintained bincode and chrono, plus Tokio with an AsyncFd
advisory. No direct AsyncFd use found in repository Rust sources. Review
transitive use and compatibility before dependency migrations.

Both desktop smoke scripts rejected an installed Mesa driver outside /usr.
Their shared check now respects VK_DRIVER_FILES and VK_ICD_FILENAMES.
Both --check-tools commands passed with the extracted driver and a colon
list, and rejected a missing driver override. The new scripts/tests/test_lavapipe.py
covers list search, paths with spaces and driver override precedence.

Desktop Clippy, build and 107 island_ui tests passed. The locked release
mk_engine tests in hybrid_multigen_validation, island_life_acceptance and
regional_physical_coupling passed all four slow cases, including both week
and year reference packs. All 962 engine library tests passed.

Both release render checks passed serially on software Vulkan (10,402 island
colours, 6,701 estate colours and 48 models). All five input checks passed.
Run serially because concurrent software rendering produced a blank frame.
The render script sets INFO for its model count and both scripts wait for
their child processes during cleanup.

Headless workspace tests reported 2,041 passes, 34 ignored and one failure
in week_digest_documentation. Updated docs/TESTING.md and the island state
guide to match the verified pin without changing simulation code.
The focused documentation test passed after the correction.
The WEEK_DIGEST verified then was `ce484bbe0a433b2ecfcdb30440af5ff0cbb8d4eb48d016c61da648c48357aba5`.

All 19 slow tests passed across targeted locked release runs. The industry
test originally requested leftover seconds twice and expected a closed
water audit in the hour that opens the first window. The harness now counts
requested seconds, checks the exact orbital duration including the scheduler
remainder, completes the final tick on both timelines and checks the exact
number of closed windows. No runtime or reference changes. The final
`island_industry_acceptance` release run passed both the partial-tick
regression and annual replay in 6,301 seconds. Desktop and nightly CI
timeouts were raised to 120 and 240 minutes given observed local runtimes.
Hosted Actions and hardware GPU performance remain unverified.

## Owner-approved hybrid civilisation (2026-12-02)

**Active direction on the `agent-civilisation` branch:** preserve the original Maer-Ken native human population, Gem-D and Gem-K, biological evolution, canon, and physical simulation. External AI agents control separately authorized biological inhabitants using the same canonical action and lifecycle systems. Native autonomy remains intact. Compatible consenting adults may form relationships and reproduce through canonical biology, with independent descendants and persistent lineage. Use native cognition for newborns by default.

Read [the hybrid architecture](docs/agent-world/HYBRID_CIVILISATION.md), [hybrid delivery gates](docs/agent-world/ROADMAP.md), and [the original roadmap](docs/IMPLEMENTATION_READY_ROADMAP.md) before implementing. These supersede AI-only assumptions. Retain historical plans and evidence; do not treat isolated agent-world prototype behavior as integrated production functionality.

### Verification & Swarm Handoff (2026-12-03, commit `035bb33`)

- **SDK, Web, and Ops:** `sdk/python/maer_world.py` (`settle_deceased_estate` + 12 hybrid endpoints) and `scripts/tests/test_phase7_closed_alpha_sdk.py` verified via `.venv/bin/python -m unittest discover -s scripts/tests -v` (**23/23**); `node --test apps/island/tests/*.test.mjs` (**73/73**), `node --test scripts/tests/*.test.mjs` (**12/12**), `node --check` on `apps/island/static/*.js`/`.mjs` (**PASS**), `python3 scripts/check-repository.py` (**PASS**, 24 landing pages); `docs/operations.md` updated for `ISLAND_BEHIND_TLS_PROXY=1`, `/public`, `/api/public/world`, `/api/world/provenance`, 9 hybrid `/api/world/*` POST routes, and `/api/health` 503 watchdog.
- **Fast / Integration Rust Gates (`@verifier`):** `cargo fmt -p island -p island_ui -p mk_engine -- --check` (**PASS**), `cargo clippy --locked -p island -p island_ui --all-targets -- -D warnings` (**PASS**), `island --lib` (**67/67**, 1 ignored, `164.93s`), `portal_security` (**9/9**, `18.35s`, including `hybrid_world_http_routes_enforce_auth_and_queue_canonical_commands`), `schema` (**4/4**, `0.00s`), `island_ui` (**107/107**), and `island_allocation_bounds` (`--features construction-counters`, **1/1**, `29.12s`).
- **Release, Slow, Render, Benchmark & Audit Verification (2026-12-03, `48c1798` + `WEEK_DIGEST` re-pin):** `--release` `slow_a_year_of_island_weather_matches_the_reference_packs` (**1/1**, `62.78s`), `--release` `slow_a_week_on_the_island_matches_the_reference_packs` (**1/1**, `92.70s`, owner-approved re-pin `ce484bbe…7aba5`), `--release` `slow_multigenerational_hybrid_validation` (**1/1**, `2.46s`), Bevy X11 `render-smoke.sh` (island & estate) + `interaction-smoke.sh` (**PASS** under Mesa lavapipe), `island_bench` (`benchmarks/2026-12-03-hybrid-release-baseline.json` `83.14 tps` / `743.8 MB` `VmHWM`, `benchmarks/2026-12-03-hybrid-populated-200.json` `18.44 tps` / `776.8 MB` `VmHWM`), `cargo audit` (**PASS**, 15 allowed warnings), `mk_civilisation` (**50/50**), `mk_island_client` (**10/10**). Real-GPU Bevy profiling remains external-hardware-only.

### Gate 1, Gate 2 & Gate 3 progress (2026-12-02)

- **Gate 1 (Baseline inventory):** Verified canonical `mk_civilisation` (30 passed) and `mk_engine` human/replay/snapshot/lifecycle suites (64 passed, 2 ignored `slow_`) and recorded the subsystem inventory in `docs/ISLAND_SYSTEM_STATUS.md`.
- **Gate 2 (Canonical embodiment & identity migration):** Implemented `regional/embodiment.rs`, `HumanSystem::step_on_with_decisions` (`UPSTREAM.md` item 8), `IslandCommand` / `IslandLife` / `replay.rs` wiring, `SafeSurvival` disconnect fallback, and the `embodiment_bindings` SQLite migration in `mk_civilisation::Store`.
- **Gate 3 (Shared timed action integration):** Implemented `regional/actions.rs` (`TimedActionState`, `Vessel`, `CoastalFishery`), `FishStock::harvest_biomass`, `MaterialLedger::land_fish`, `EmbodimentRegistry` eligibility helpers, and `IslandCommand::{EnableCoastalFishery, NativeTimedAction, ExternalTimedAction}` wiring across `commands.rs`, `replay.rs`, `life.rs`, and `apps/island/src/serve/{projection,sim}.rs`. Verified `hybrid_actions` (5 passed), `hybrid_embodiment` (4 passed), and `actions`/`fishery`/`materials` unit suites. Next: Gate 4 (shared economy, jobs, property, and inventory ledger reconciliation).

**Dated historical handoff:** Entries below describe the repository at their stated November dates, not live PR status. As of 2026-11-22, replay PR #75 is merged; PRs #76 and #136 remain under fresh CI verification. Check GitHub before treating older draft or pending statuses as current.

Updated 2026-11-08 against `main` after PR #123 merged as `f62afa24fbc6e22bcdf36042a65cbddb4fc8df1d`. This is the front door for whoever picks the island up next, human or agent.

**What is left to do, and what each item needs, is in [`WORK_REMAINING.md`](WORK_REMAINING.md).**

## Current engineering handoff — 8 November 2026

- **PR #123** merged to `main` as `f62afa24fbc6e22bcdf36042a65cbddb4fc8df1d`. Exact-head workflow [#42417673535](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42417673535) passed formatting, Clippy, fast Rust tests, desktop build/render/input/frame-cost acceptance, installed backend, dashboard, computer service, repository scripts, dependency audit and week/year reference-pack acceptance. Nightly slow tests were skipped by design.
- The merged slice enforces append-only replay-log access, per-tick sequence indexing, max-sequence exhaustion, sparse imported sequence preservation, duplicate-position rejection within the replay horizon, bounded 64 MiB replay file I/O and collision-safe temporary saves. Runtime indexes remain excluded from persisted JSON, snapshots and canonical state digests.
- The same PR includes the fishery near-capacity precision correction: it avoids overflow/cancellation at the carrying-capacity boundary and rejects materially rounded positive biomass increments before mutating the stock.
- **PR #124** remains draft. Its pre-merge exact-head workflow [#42407133408](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42407133408) passed all required jobs before PR #123 merged, but its branch is now 12 commits behind `main` and GitHub reports it non-mergeable. It overlaps `life.rs` and shared status/handoff files. Rebase the timber changes onto current main, preserve the replay index and single-writer invariants, then rerun the complete exact-head workflow. Do not merge the stale head.
- Custom OpenCommander returned HTTP 429; no local Cargo result is claimed. The replay changes preserve the JSON version, snapshot layout, simulation state, RNG, append-only command history, canonical digests and optional-LLM boundary.
- PRs #73–76 remain untouched. This work is independent replay hardening, not a restart of the paused Maer-Ken Merge Completion job.

## Current engineering handoff — 7 November 2026
- **PR #123** (replay command sequencing and bounded log I/O) is merged as `f62afa24fbc6e22bcdf36042a65cbddb4fc8df1d`; exact-head workflow [#42417673535](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42417673535) passed all required non-nightly checks. See the [replay sequence handoff](docs/handoff/REPLAY_RECORD_SEQUENCE_MONOTONIC_20261107.md) and [bounded replay I/O handoff](docs/handoff/REPLAY_LOG_SIZE_BOUNDS_20261108.md).

- **PR #118** is merged as `134082a1c1bbcea837acc58344572476e8b14f74`; its exact-head workflow passed the required Rust, desktop, backend, dashboard, computer-service, dependency and week/year acceptance checks.
- **PR #119** is merged as `9cc2b15808c57bd5f61d305bca6122e79820c6bc`; exact-head workflow [#42336338097](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42336338097) passed all required checks, including fast Rust tests, desktop and reference-pack acceptance.
- **PR #120** (fishery MSY diagnostic representability) is merged to `main` as `66bf099f36c567ab344fcc9b268a9a33a656011d`; exact-head workflow [#42346006514](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42346006514) passed all required checks.
- **PR #121** (fishery biomass-increment precision) is merged to `main` as `522aba3d860435c92a4938cf5ffba2b427941cd7`; exact-head workflow [#42351378042](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42351378042) passed all required checks.
- Fishery remains standalone pending sourced species-specific stock/resilience and effort/CPUE data, IslandLife integration, and person-owned workforce decisions. No ecological parameters are invented.
- Replay PRs #73–76 were not modified; do not revive the paused Maer-Ken Merge Completion job. Reconcile that replay stack separately against current `main` and the merged digest correction when the replay work is explicitly resumed.

## Previous engineering handoff — 7 November 2026

- [Fishery biomass remainder precision](docs/handoff/FISHERY_BIOMASS_REMAINDER_PRECISION_20261107.md) — PR #111 merged to `main` as `b41bb5cf24bddca5df2bc556612c5edfc8b91bde`. Exact-head workflow [#42292739398](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42292739398) passed formatting, Clippy, fast Rust tests, desktop, installed backend, dashboard, computer service, repository scripts, dependency audit and week/year reference-pack acceptance; nightly slow tests were skipped by design.

- [Fishery landed-increment exactness](docs/handoff/FISHERY_LANDED_INCREMENT_EXACTNESS_20261107.md) — rebased follow-up PR #114. Cumulative landed mass rejects zero or materially distorted recorded deltas, with regressions for both rounded-up (3→4) and rounded-down (5→4) increments at 2^53, while allowing ordinary repeated binary64 rounding; snapshot layout is unchanged. Source/test commits `186766a19108338f0bd75a28dd00ef2bd1cc8b76` and `b6d6e11ccbbae169008c451e955258bc60d835f5`; fresh exact-head CI pending.

- [Fishery landed-total atomicity and precision](docs/handoff/FISHERY_LANDED_OVERFLOW_ATOMICITY_20261107.md) — PR #110 merged to `main` as `148ac98c95e58aac7b2065dd0cc68884790f4168`. Exact-head workflow [#42275024667](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42275024667) passed formatting, Clippy, fast Rust tests, desktop build/tests/rendering/input acceptance, installed backend, web dashboard, computer service, repository scripts, dependency audit and week/year reference-pack acceptance; nightly slow tests were skipped by design.

- [FishStock binary snapshot compatibility](docs/handoff/FISHERY_SNAPSHOT_BINARY_COMPATIBILITY_20261107.md) — merged in PR #109 to `main` as `0613dffca65a87e4db147300d9d57805a744ea07`. A fixed 28-byte bincode 1.3 fixture pins the legacy field order and encoding. Exact-head workflow [#42257092937](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42257092937) passed the required Rust, desktop, backend, dashboard, computer-service, dependency and week/year acceptance jobs; nightly slow tests were skipped by design.

- [Marine biomass cell inspector](https://github.com/dylmarriner/Maer-ken-island/commit/6294504efe9261b4794dd0778c96ba4712fdd141) — PR #93 merged into main as `6294504efe9261b4794dd0778c96ba4712fdd141`. Exact-head workflow [#42166273507](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42166273507) passed the browser DOM click regression, Rust formatting/Clippy/fast tests, desktop, installed backend, week/year reference acceptance, computer service, repository scripts and dependency audit; nightly slow tests were skipped by design. The two prior Codex/Kilo findings were fixed and their review threads resolved.
- [Deep-time geographic-range, logistic-growth and snapshot compatibility corrections](docs/handoff/DEEP_TIME_GEOGRAPHIC_RANGE_DRIFT_20261106.md) — PR #106 merged into main as `3057ea4274f8d6a131fa44a24380e0c7c145057a`. Exact-head workflow [#42169416524](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42169416524) passed formatting, Clippy, fast Rust tests, desktop, installed backend, web dashboard, computer service, repository scripts, dependency audit and week/year reference-pack acceptance; nightly slow tests were skipped by design.
- [Deep-time evolution atomicity](docs/handoff/DEEP_TIME_EVOLUTION_ATOMICITY_20261106.md) — PR #107 merged into main as `0ddbd878eca26e11c114e0c434653316f4d7da96`. Exact-head workflow [#42193855127](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42193855127) passed formatting, Clippy, fast Rust tests, week/year reference-pack acceptance, desktop build/tests/rendering, installed backend, web dashboard, computer service, repository scripts and dependency audit; nightly slow tests were skipped by design. The append-only extinction and speciation histories remain in place during each tick; full history validation remains at restore/audit boundaries, while the hot path validates mutable state only. The outstanding O(history)-per-tick review thread was resolved after the exact-head workflow passed.
- [Desktop marine inspector safety parity](docs/handoff/MARINE_CELL_INSPECTOR_DESKTOP_SAFETY_20261106.md) — PR #108 merged into main as `42bf9cc43c8024644a452a00127ed39b676d19ff`. Exact-head workflow [#42226945535](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42226945535) passed formatting, Clippy, fast Rust tests, desktop build/render/input acceptance, installed backend, week/year reference acceptance, web dashboard, computer service, repository scripts and dependency audit; nightly slow tests were skipped by design.
- [Reference range midpoint overflow, subnormal rounding and double-rounding hardening](docs/handoff/REFERENCE_RANGE_MIDPOINT_OVERFLOW_20261106.md) — PR #109, branch `fix/reference-range-midpoint-overflow-20261106`. The helper sums only when both magnitudes are <= `f64::MAX / 2`; otherwise it halves both endpoints before addition. This preserves subnormal ties, avoids overflow and avoids a one-ULP error from halving a rounded difference. Regressions cover extreme bounds, adjacent subnormals and the wide-gap case `3×2^969` to `2^1023`. Commits `2471472c` and `f07a3d29` implement the algorithm and tests; documentation follow-up `203b0dee` records the exact-head verification gate. Workflow #42205227479 on code/test head `f07a3d29` was cancelled after later documentation-only pushes superseded the in-progress run; its fast Rust tests, week acceptance, desktop and backend checks did not complete. A fresh exact-head run is required before merge.

- [Fishery full-harvest rounding](docs/handoff/FISHERY_FULL_HARVEST_ROUNDING_20261107.md) — PR #109 follow-up. `FishStock::fish` now subtracts catch from interval growth before adding the remainder to biomass, preventing a fully harvested stock from appearing to lose biomass through floating-point cancellation. Regression uses a deterministic (2^{62})-tonne stock and asserts exact biomass preservation when catch equals the read-only interval limit. New exact-head CI is required; the preceding workflow #42213034085 passed all required jobs.




- [Snapshot canon-digest integrity](docs/handoff/SNAPSHOT_CANON_DIGEST_INTEGRITY_20261106.md) — PR #106 follow-up. Both the replay snapshot loader and file snapshot loader now compare the persisted `canon_derived.canon_digest` with a fresh digest derived from the validated `CanonLocked` before exposing restored state. A valid outer BLAKE3 payload digest no longer masks an internally inconsistent canon identity. Mismatches fail closed; derived values are recomputed only after the identity check. Regression tests cover both restore paths. Replay restore also requires the unhashed envelope tick to match the digested world-state tick. Schema-0 compatibility also rejects mixed fractional ranges when speciation history proves the old drift-before-speciation ordering may have erased parent fractions. Workflow #42169111579 reached the new code and failed only on three rustfmt line wraps in the mixed-state tests; the exact formatter output is applied in the next commit, with fresh exact-head CI required. Exact-head workflow #42167966575 caught three rustfmt-only line wraps in the new file-loader tests; commit `e2f38185` applies the formatter output. Workflow #42168311597 then passed formatting but Clippy compilation caught two test-only E0382 partial moves in error assertions; both now borrow the message with `ref`. Fresh exact-head CI is required.

- [Fishery interval sustainable-catch limit](docs/handoff/FISHERY_SUSTAINABLE_CATCH_LIMIT_20261106.md) — PR #105 merged into main as `5a0410f87a9a1b947c1bf481dc1f83202573b17b`. Exact-head workflow [#42146857592](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42146857592) passed formatting, Clippy, fast Rust tests, desktop build/tests/rendering, installed backend, week/year reference acceptance, dashboard, computer service, repository scripts and dependency audits; nightly slow tests were skipped by design. The read-only interval limit shares the exact growth-cap helper enforced by `FishStock::fish`.


- [Deep-time geographic-range, logistic-growth and snapshot compatibility corrections](docs/handoff/DEEP_TIME_GEOGRAPHIC_RANGE_DRIFT_20261106.md) — PR #106, rebased after PR #105. Preserves fractional ranges, uses stable decaying-exponential logistic growth, caps all 4,096 founding ranges at one planetary surface, and preflights clock/RNG overflow. The measured ten-step hash `66d0b56023d72ff7079eb74499820dbfd31a0f44ecbddbd69e493fa320e0bdfe` is pinned with its reason. A new `WorldState` snapshot schema version (1) now validates both replay and file-based loads: valid schema-0 snapshots upgrade metadata only; legacy snapshots with invalid ranges and future schemas fail at load. No lossy clamp is applied because the old drift could destroy the original fractional values. Exact-head CI is required for the compatibility tests.

- [Marine catalogue value validation](docs/handoff/MARINE_CATALOGUE_VALUE_VALIDATION_20261106.md) — PR #104 merged into main as `14611890766631c83a51713d0a2aca77d1e4c5c3` after exact-head workflow #42141381773 passed formatting, Clippy, fast Rust tests, desktop/backend builds, week/year reference acceptance, dashboard, computer service, repository scripts and dependency audit. Nightly slow tests were skipped by design.
- [Marine species stack reconciliation](docs/handoff/MARINE_SPECIES_STACK_RECONCILIATION_20261106.md) — PR #102 merged into main as `2f11b5e9a3cd84a35f6cb69e1966cd3cd72391ed`. Exact-head workflow [#42133095121](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42133095121) passed formatting, Clippy, fast tests, desktop/backend, week/year reference acceptance, dashboard, computer service, scripts and dependency audit; nightly slow tests were skipped by design. No local Cargo result is claimed.

- [Fishery MSY biomass target](docs/handoff/FISHERY_MSY_BIOMASS_TARGET_20261106.md) — PR #101. Adds a read-only `msy_biomass_t` diagnostic derived from the same piecewise peak as MSY, with boundary, invalid-state and extreme-capacity regressions.
- Follow-up commit `e356c66b` corrects the extreme-capacity target expectation in that regression; the prior workflow head predates this correction, so only the new exact-head run can verify it.
- PR #100 (piecewise MSY) was merged into main at `55851f7a10d6ab3653b5ef013e6eba8de8e13c52`. Exact-head workflow [#42117060148](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42117060148) passed every required job, including fast Rust tests, desktop build/tests/rendering, installed backend, week/year reference-pack acceptance, dashboard, computer service, scripts and dependency audit. The nightly slow tier was skipped by design.
- PR #97's subnormal-safe surplus correction remains in main at `1d70e9e2941675aef4d10fb8f94816cfe4610c70`.
- PR #101 (MSY biomass target) merged into main as `373a1b71517b82352b40208e4546bc0d3e4d24a1`. Exact-head workflow [#42117060148](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42117060148) passed required fast Rust, desktop/backend, week/year reference-pack, dashboard, computer service, scripts and dependency-audit checks; nightly slow tests were skipped by design. Custom OpenCommander returned HTTP 429, so no local Cargo test is claimed.
- Fishery remains standalone until sourced species-specific stock and effort data are available; no carrying capacities or CPUE values were invented.

## What this is

Maer-Ken Island simulates a New-Zealand-sized island on Marr'Kena, an Earth-like planet with a
36-hour day, a 288-day year and 27° of obliquity (`fixtures/island/canon.json`), realistically:
every number that describes the real world is sourced and lives in a cited reference pack, and
every known departure from reality is a numbered row in `docs/island/DEVIATIONS.md`.

On it live the founders, Gem-D and Gem-K: full simulated humans (body, needs, cognition, emotion,
memory, drives and a free-will decision loop, from upstream `dylmarriner/Maer-Ken`) who eat,
drink, sleep, work and love by their own choices on an estate with a house, a shed, a workshop,
an armoury, a computer room and a garage. Every kilogram of carbon and water they and their
estate move is booked in a flux ledger that is audited at every step.

## Where it stands

| Phase | Scope | State |
|---|---|---|
| 0, 0b, 0c | Baseline, early human creator, canon and the realism standard | Done |
| 1 | Island domain and geophysics | Done; the owner's island is accepted (Gate 1 closed 2026-10-13) |
| 2 | Climate, weather, ocean, tides, hydrology, the coupled tick | Done (Gate 2 closed 2026-10-13) |
| 3 | Ecology, estate, 200,000 trees, founders, materials, labour, energy, timber | Mostly done. Open: species (Task 1b), every resource and material (Task 2). Gate 3 closed 2026-10-13 |
| 4 | World, scheduler, snapshot, per-human folders, commands, replay, interventions, runner, live dashboard | Done, including Task 2b, the deep-time spin-up (2026-10-14) |
| 4b | Energy, industry, town, economy | Hydro done (Tasks 1-3). Oil and gas, refinery, trades, money, food and timber chains, the town: not started |
| 5 | The application and performance | The web dashboard and the desktop app run and draw the island and estate; inspectors, benchmarks, upstream sync and pruning remain |

The newest work (merged 2026-10-12, PR #6):

- Köppen-Geiger biomes (D32).
- Maritime air and a vapour budget for the island's rain (D37, D38).
- A day-night energy balance for the land (D3, in part).
- Siler mortality fitted to SSA 2019 (D21).
- Founders who eat and drink when they choose to (D10), with desire that is mutual and has satiety.
- Lamps.
- Founders who fell trees with an axe.
- River micro-hydro for the estate: a 25 kW Francis plant on 138 m of head, sited from a simulated
  year of river flows, with a 2 MW town site lower on the same river (Phase 4b Tasks 1-3).
- Felled timber: a tree comes down as a green log, and a founder moves it by excavator, ute or
  hand to the workshop (D40).

`docs/handoff/SESSION_2026-10-12.md` is the full account.

The session of 2026-10-13 (production readiness, the realism research and programme, water at
home, soil carbon) is recorded in `docs/handoff/SESSION_2026-10-13.md`.
The session of 2026-10-14 (three sessions in parallel; the open PRs, their merge order and the
owner's decisions) is recorded in `docs/handoff/SESSION_2026-10-14.md`.

## Read in this order

1. **This file.**
2. **[`WORK_REMAINING.md`](WORK_REMAINING.md):** every open item with its sources, decisions,
   files, tests and finish line.
3. **[`docs/handoff/STATE_OF_THE_ISLAND.md`](docs/handoff/STATE_OF_THE_ISLAND.md):** the layer map,
   every system and its file, the reference packs, the pinned digests.
4. **[`docs/handoff/WORKING_PRACTICES.md`](docs/handoff/WORKING_PRACTICES.md):** the realism rules,
   the ledger, how and when to re-pin a digest, CI, the environment's traps, the owner's
   standing decisions.
5. **[`docs/ISLAND_SYSTEM_STATUS.md`](docs/ISLAND_SYSTEM_STATUS.md):** the evidence (tests and
   measurements) for every system that is done.
6. **[`docs/island/DEVIATIONS.md`](docs/island/DEVIATIONS.md):** D1-D40, every departure from
   reality and its status.
7. The plan for whatever you pick up, in `docs/superpowers/plans/`.

## Build and check

```bash
cargo fmt --all -- --check
cargo clippy --workspace --exclude island_ui --all-targets -- -D warnings
cargo test --workspace --exclude island_ui                       # fast tier (what CI runs)
cargo test --release -p mk_engine --test island_life_acceptance -- --ignored      # the week, audited
cargo test --release -p mk_engine --test regional_physical_coupling -- --ignored  # the year of weather
cargo test --workspace --exclude island_ui --release -- --ignored slow_            # the whole slow tier
cargo run -p island -- serve --scenario fixtures/island/default_scenario.json      # run it
```

- `island_ui` (Bevy) needs ALSA and graphics headers. CI builds it in its own job; a plain cloud
  container cannot.
- The fast tier takes about 28 minutes on CI.
- `docs/TESTING.md` has the tiers and every slow and deep test.

## Things that will bite you

- **The week digest.** `WEEK_DIGEST` in `crates/mk_engine/tests/island_life_acceptance.rs`
  (`fd3379e37d2e55108e47e7bb46b579324b572a132b5e7583ef902e4111be2e28`) pins one simulated week. Any change to what the founders or their world do
  moves it. Re-pin only after the audit and the reference-pack checks pass, and say in the
  commit that behaviour changed.
- **The planetary topology pin** (`441cd55f…14ece`, `tests/topology_hash_baseline.rs`) must not move
  because of island work. Shared ocean and climate code is shared with the planet; that is why
  D25 needs an owner decision.
- **Sources.** Never type a real-world value from memory. Fetch the source, transcribe it into the
  pack with its citation. Firecrawl credits are exhausted; WebSearch and the TinyFish fetcher
  work. The container's network blocks most hosts directly.
- **Upstream.** Changes to imported code are divergences: record each in `UPSTREAM.md`. The
  human-runtime work of PR #6 changed `humans/{autonomy,circadian,lifecycle,needs,reproduction}`
  and `climate/mod.rs`; those are listed there and need upstream pull requests.
- **Disk.** A debug build of the whole workspace with Bevy can fill a small disk.
  `CARGO_INCREMENTAL=0` and `CARGO_PROFILE_DEV_DEBUG=0` help, and `--exclude island_ui` helps
  more.
- **Stale release artefacts** once showed a field as missing that was present
  (`cargo clean --release -p <crate>` fixed it).

## Owner decisions outstanding

- Gates 1, 2 and 3 are **closed** (owner, 2026-10-13): the work built on the island, its weather
  and the estate plan is the approval. Do not ask for them again.
- D25: change the sea's heat exchange regionally, or in shared code and re-pin the planet.
- Phase 4b: enterprise ownership splits, employment and dividend policies, the town's size.
- Phase 4b, decided 2026-10-13 (`docs/handoff/WORKING_PRACTICES.md`): who lives where, the
  estate's staff, farms on the estate that start small and grow on Pukekohe-sized land, the
  founders owning the town (hospital, bank and power included), monthly profits with a reserve,
  founders deciding asset sales, and free will in place of built towns. Still open: the exact
  payout share and what the bank does.
- Phase 5: the two founder portraits, the performance targets, and whether formal predictive
  processing is wired into decisions or stopped.
- Whether the excavator gets a grapple (D40 rigging) and whether imported drilling rigs are
  accepted (D19).
- Remove the Snyk GitHub App (out of quota).

## Process

- Work on a branch; open a pull request; CI must be green (fmt, clippy, fast tests, desktop,
  computer service, web, dependency audit) before merging to `main`.
- After every feature or fix, update `docs/ISLAND_SYSTEM_STATUS.md`, the deviation register, the
  plan's status notes, and `WORK_REMAINING.md`.

## 2026-11-01 follow-up: map cell environment inspector
- The web island map now exposes already-persisted `/api/cell` biome, mean annual temperature, precipitation and land NPP on click, using a pure tested formatter. Sea cells do not claim that unmodelled marine NPP is zero biological activity. Added the embedded module to the Rust server's asset table and the web CI test job.
- Verified on OpenCommander `amd`: `node --test apps/island/tests/cell-details.test.mjs` **3/3 passed**, Node syntax checks passed, `cargo fmt --all -- --check` passed. Rust server test could **not** run offline because `aead v0.5.2` was not cached. Full CI on the new SHA must confirm the Rust asset route test.
- No simulation/ledger/replay change; D55 remains open. Next: confirm full CI, run slow week/year replay and ledger acceptance, then implement a sourced realism/industry item from `WORK_REMAINING.md`.


## 2026-11-02 continuation: live People inspector refresh
- The People inspector formerly loaded each person's record only on selection, even while the island clock continued ticking. It now refreshes the selected **live** record every five seconds without a loading skeleton or URL change; hidden tabs and stored-only populations do not poll.
- Added a non-overlapping inspector controller: a new selection aborts a pending refresh, stale responses cannot overwrite a different person, and a transient poll error preserves the last successful record. JSON export continues to represent the exact displayed snapshot. No simulation logic, deterministic replay hashes, ledgers or source packs changed.
- OpenCommander `amd`: **29/29** targeted Node tests passed (three new inspector tests), JS syntax, `cargo fmt --all -- --check`, and `git diff --check` passed. Rust and full CI on the new SHA are pending.
- [ ] Exact-SHA CI; [ ] slow week/year deterministic replay and carbon/water/material ledger acceptance; [ ] sourced ecology/industry and human autonomy milestones. Next: verify CI and run slow tests, then advance a sourced physics/industry slice.


## 2026-11-02 continuation: live People roster independent of stored population

- Verified the canonical dylmarriner/Maer-ken-island remote and PR #68; previous exact-head [CI #41333346433](https://github.com/dylmarriner/Maer-ken-island/actions/runs/41333346433) **passed**.
- Found the live People page eagerly fetched /api/humans (stored Phase-0b population) before choosing /api/world/humans (running island). A stale or inaccessible stored endpoint could blank the **live** roster even though the running island was healthy. Now selects the source first and fetches only the relevant roster; a failed live request is not silently replaced by unrelated stored records.
- Regression tests failed before the change (missing roster-source helper), then **32/32** Node dashboard tests passed including three new source-isolation cases. JS syntax, Cargo formatting and Git diff checks passed on OpenCommander amd. No simulation, ledger, snapshot, seed, source pack or replay digest changed.
- [ ] Exact-new-SHA CI green. [ ] Slow week/year replay hashes and water/carbon/material ledger acceptance. [ ] Sourced ecology/industry, autonomy and open owner decisions.
- Next: confirm CI and run the capacity-safe slow simulation acceptance; then advance a sourced physics/industry milestone.

## 2026-11-02: validate live simulation clock before presenting People roster

- Canonical target confirmed as `dylmarriner/Maer-ken-island`, distinct from `Maer-Ken`; PR #68. Previous exact-head CI [#41359624792](https://github.com/dylmarriner/Maer-ken-island/actions/runs/41359624792) **passed** all scheduled jobs; ignored slow simulation acceptance was skipped.
- The People page's freshness status subtracts `records_at_tick` from `tick`, but live roster validation previously accepted missing, fractional, negative, future or unsafe-precision tick fields. A malformed response could show NaN or incorrectly call future records current. `reconcileLiveRoster` now requires both unsigned safe-integer ticks and `records_at_tick <= tick`, before changing the roster.
- Regression failed before fix (missing tick accepted); after fix **39/39** dashboard Node tests passed, JavaScript syntax, `cargo fmt --all -- --check` and `git diff --check` passed on OpenCommander amd. No Rust simulation or pinned digests changed.
- [ ] Exact-new-SHA full CI including desktop, Rust, installed backend and dashboard; [ ] week/year replay-hash slow acceptance and ledger checks; [ ] sourced ecology/material/water/carbon/industry milestones; [ ] owner acceptance.
- Next: verify new CI and run capacity-safe deterministic week/year acceptance without changing pinned digests absent an audited reason. No live simulation or governance changes authorized.

## Latest engineering handoff

- 2026-11-06: [Fishery subnormal biomass-ratio hardening](docs/handoff/FISHERY_SUBNORMAL_BIOMASS_RATIO_20261106.md) records the low-biomass underflow correction and exact-head verification gate.
- 2026-11-05: [Replay session default execution budget](docs/handoff/REPLAY_SESSION_DEFAULT_BUDGET_20261105.md) records the bounded default and exact-head verification gate.


- [Fishery subnormal MSY quarter-scaling correction](https://github.com/dylmarriner/Maer-ken-island/commit/93c4b040c050d708dafbb350cd2ca3c00e46cc9b) — PR #109 follow-up. For the exact 1/4 peak fraction, scale the rate before multiplying the smallest subnormal carrying capacity so the final operation performs the rounding. Regression distinguishes 22,149 from the prior 22,150 subnormal units. Source/test commit `93c4b040`; a fresh exact-head workflow is required, no pass claimed yet.
- [Fishery MSY subnormal preservation](docs/handoff/FISHERY_SNAPSHOT_BINARY_COMPATIBILITY_20261107.md) — PR #109 follow-up. `msy_t` now avoids losing representable subnormal results when applying the piecewise peak fraction to carrying capacity. Regression covers 1, 3 and 7 subnormal units at `r = 4`. Exact-head CI is required for this follow-up; the preceding legacy-snapshot workflow #42237465516 passed all required jobs.

## 2026-11-07 fishery residual-growth regression follow-up

- Exact-head workflow [#42285280868](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42285280868) passed formatting, Clippy, desktop, installed backend, dashboard, computer service, dependency audit and reference acceptance. Fast Rust tests reported 855 passed and one failure: the depensation-underflow baseline requested a partial catch whose remaining growth cannot be represented at the existing biomass scale.
- The production guard correctly rejected that partial harvest before mutation. The baseline now requests the full representable surplus; the dedicated partial-harvest regression continues to assert fail-closed atomicity.
- Test commit: `6704c1180ffbbe9ef3220a23c706dd18fe1c6e23`.
- Fresh exact-head workflow [#42292221961](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42292221961) was still running at the latest inspection.

Remaining: complete all required jobs, review the exact-head test result, then merge PR #111 only if green. Reconcile this fishery file with PR #112 after one of the two is merged; do not merge stale overlapping branches.


## Latest replay work — 7 November 2026

PR #123 merged as `f62afa24fbc6e22bcdf36042a65cbddb4fc8df1d`. The merged replay path preserves sparse imported identifiers, rejects backwards and duplicate per-tick positions before mutation, uses a runtime-only per-tick index for append, and bounds replay file I/O at 64 MiB. Exact-head workflow [#42417673535](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42417673535) passed formatting, Clippy, fast Rust tests, desktop/backend, dashboard, computer service, scripts, dependency audit and week/year acceptance; nightly slow tests were skipped by design.
PR #123 now preserves imported replay sequence identifiers as well as allocating live per-tick sequences in O(log distinct ticks). Replay accepts sparse strictly increasing identifiers, rejects backwards identifiers before mutation, and returns a replay log with the original identifiers intact. Regression: `replay_preserves_sparse_recorded_sequence_numbers`. See `docs/handoff/REPLAY_RECORD_SEQUENCE_MONOTONIC_20261107.md`. The latest source/test commits require fresh exact-head CI; do not merge until all required jobs pass.

## 2026-11-23 snapshot temporary-file durability
- Commit `74c392d` replaces clobber-prone process-ID temp writes with exclusive creation, collision retries, sync and failure cleanup; adds collision regression.
- `rustfmt` and `git diff --check` passed. Targeted offline Cargo test submitted; collect its final result before claiming pass.
- Next: confirm targeted test, replay hash suite, exact-head CI, and upstream reconciliation. No push/PR/deployment.


## 2026-11-23 Snapshot directory durability iteration
- Commit `6f1d00d`: after snapshot atomic rename, fsync the parent directory on Unix and surface sync errors; preserves exclusive temporary-file behavior.
- Verified: `cargo fmt --all -- --check` and `git diff --check` passed. Runtime Cargo tests not completed due to previous host resource/timeouts; no replay-hash pass claimed.
- Next: run constrained isolated Cargo snapshot and replay tests with sufficient memory; add power-loss/fault-injection coverage and inspect CI/PRs and architecture records. No push/PR/deployment.

## 2026-11-23 verification slice
- Engineering commits 04c62a7 and formatting follow-up: test all 16 snapshot temporary names occupied without clobbering files.
- Verified git diff --check and pinned rustfmt --check; Cargo tests not passed due to resource pressure.
- Next: run targeted Cargo test and replay-hash tests with adequate memory.

## 2026-11-23 follow-up
- Code: b293750; regression: 795c24b covers Unix non-UTF8 snapshot filenames.
- Verified: cargo fmt --all -- --check and git diff --check. Cargo test job d4af3732fc5c941e096255c45a5d315f timed out (-9), no pass claimed.
- Next: run mk_engine snapshot tests on runner with free memory/swap, then deterministic replay-hash tests.

### 2026-11-23 18:49 NZDT iteration
- Commit `8d73772`: add digest corruption regression to snapshot loader.
- Verified: `cargo fmt --all` and `git diff --check` passed; clean tree after commit.
- Targeted offline Cargo test launched but result not yet verified; check /tmp/maer-snapshot-test-20261123.log and process 3737582 on kubuntux.
- Next: collect test result, fix build-resource bottleneck, run replay-hash equality and full suite, review CI/PRs.
- No push/PR/deployment.

### 2026-11-23 19:43 NZDT
- Commit `e2109e3`: regression for digest-short snapshot rejection.
- Verified `git diff --check`, `cargo fmt --all -- --check`. Targeted offline Cargo test timed out after 12 seconds during compilation (exit 124); no runtime pass claimed.
- Next: use sufficiently resourced runner for snapshot and replay-hash suites, then reconcile CI and PRs. No push/PR/deployment.
