# Saltwake design notes

## What we borrowed, and from where

Saltwake's design deliberately incorporates the practices that make the best
roguelites and nautical narrative games work:

### From Hades (Supergiant)
- **Death is narrative, not punishment.** A wreck banks half your salvage,
  advances the `sea_debt` arc, and triggers a wreck storylet — the town
  reacting to you washing in again. The first ~10 wrecks each have bespoke
  beats; close relationships add NPC reactions on the beach.
- **Every run advances something.** Pearls, renown, qualities, almanac pages,
  and relationship beats all persist. There is no "wasted" run.
- **Priority-picked incremental dialogue.** The story engine picks the
  highest-priority unseen storylet whose requirements hold, so the most
  load-bearing beat always fires first and ambient lines fill the gaps.
- **Post-victory difficulty (Heat → Tide Marks)** with paired reward bonuses.

### From Sunless Sea / Failbetter's quality-based narrative
- **Storylets gated on qualities.** All story state is integer qualities
  (flags, affinities, counters) checked by a small requirement DSL
  (`gte/lte/eq`, `seen/not_seen`, `any/all`). Content is pure data in
  `data/story/*.json` — writers never touch engine code.
- **A nautical mystery told in prose**, discovered out of order through
  found documents (the Drowned Almanac) and port conversations.
- **The hub-and-expedition rhythm**: port for story and outfitting, sea for
  risk; returning home to bank is itself a strategic choice.

### From FTL / Slay the Spire
- **Branching node choices**: each chart row offers 2–3 headings (contest,
  story event, beacon, cache, hazard), with a guaranteed mid-region beacon
  as a breath point and a boss at every region's end.
- **Risk/reward forks**: push through a squall vs. pay supplies to detour;
  press deeper after a boss vs. turn home and bank everything.

### From audio games (Top Speed, Sequence Storm, A Hero's Call)
- **Stereo pan carries position, pitch carries depth/tension**, and every
  audio cue has a spoken twin so no information is audio-only.
- **Universal keys** (R repeat, T status, F1 help), first-letter menu
  navigation, pause-anywhere, and abandon-anywhere (never a softlock).
- **Every sound is placed in space.** Contests run on Hearken's positioned
  audio: the listener sits on your boat facing your heading, so a bell at
  2 o'clock is heard there, and anything behind you is muffled.
- **Speech through the player's own screen reader**, through Hearken, with
  three verbosity levels that turn routine calls into a tick without ever
  dropping a warning.

## Contests: the roguelike layer

Every heading on the chart that is not a menu is a contest, and every
contest is a small real-time game with its own rules (`src/activity/`).
They share one shape, `ActivityScreen`: intro, countdown, play, result,
with status, compass, a listen around, stores and pause working the same
everywhere. A contest borrows the tide out of the world while it runs and
hands it back with a `Report`, which the chart turns into renown, salvage,
stats and bests.

- **Race and slalom** put you at a helm (`helm.rs`) with real handling: top
  speed, acceleration, turn rate, wave angle, seats and jump strength come
  from the vessel.
- **The dive** is a maze of compartments over two or three decks, swum by
  the compass, with breath as the clock.
- **The storm** is about angle: meet a swell within your wave angle or take
  it on the beam. Bracing halves a hit.
- **Fishing** is aim, cast power, a strike window and a tension fight.
- **Rescue** is seats, cold timers and coming alongside slowly.
- **Salvage** is a chase against sinking crates.

Elites and wardens are the same contests with a rule changed: a shark that
pathfinds through the wreck but cannot enter tight squeezes, timbers that
creak and then close passages, a leviathan you shelter from, a crosscurrent,
a rip, a giant fish that waits for slack, a waterspout, a fog that hides
rivals, a ferry to follow, a whirlpool that pulls.

## Everything you earn changes play

Each vessel has one trait used by the contests (the skiff halves its first
hit, the Pelican halves broadside damage and seats four, the Dredger's
winch, the Swift drafts, Lantern Jane calls dangers). Tidings are modifiers
and tags that contests read directly: `wave_angle`, `breath`,
`current_resist`, `free_miss`, `tight_line`, `shark_skin`, `no_throw`,
`quick_haul`, `hazard_sense`, `fog_ears`, `reroll_fail`. Beating an elite
unlocks its Tiding for future tides. Gear works the same way and lasts
between tides.

## The story architecture

Three acts, ~26,000 words, 145 storylets in 11 arcs (plus a 50-page,
~10,000-word Drowned Almanac in five volumes):

1. **Act 1 — The Tideborn.** Arrival, the loop established, the Almanac
   project with Nereus. Gate: clear the Shallows + 2 almanac pages →
   the handwriting reveal → the lighthouse opens.
2. **Act 2 — The Lantern Jane.** The Pale Ferry (Chop boss) names the ship;
   Odessa's recognition; the Leviathan's trench (Wreckwater boss) locates
   her; the whole quay raises her. Gate: `jane_raised` → Act 3 + the
   Glass Squall region + the Lantern Jane as a playable vessel.
3. **Act 3 — The Thirty-Second Soul.** Messages entrusted by the quay,
   the crossing, the Undertow, and Liss. Victory leads to a choice of
   framing, then post-game epilogue beats for every major NPC and an
   open-ended post-game loop.

Eight character arcs (Odessa, Mirabel, Brick, Nereus, Cass, Sefton, the
Keeper, and one post-game arrival) progress on **affinity** (earned in
conversation choices) crossed with **deeds** (races won, rescues, dives,
storms survived), so different playstyles open different people first.
Repeatable ambient beats keep every hook point alive between arc beats,
and post-finale variants answer the ending at nearly every hook so the
post-game world never replays pre-finale text.

## Deepening with each run

The requirement context exposes: run count, wrecks, homecomings, renown
level, almanac pages, every stat, every quality, and (at sea) hull/salvage/
region. Content keys to all of them, so the same tavern visit yields new
material as the player's history accumulates — the Hades trick, on a
Failbetter engine.

## The soundtrack

Eighteen tracks, all procedural: `tools/legacy_synth/composer.py` renders
each spec in `data/music.json` (tempo, root, mode, chord progression in
scale degrees, and six voices) to a seeded, deterministic stereo file, and
`tools/render_sounds.py --music` writes them to `sounds/music/`. Region
themes darken with depth (lydian Shallows to whole-tone Glass Squall),
each contest has its own tempo and temperament, and the run endings get
somber, warm and triumphant pieces.

Music is atmosphere only. Everything the score hints at (region, danger,
outcome) is also spoken.

## Setting and era

Saltwake is deliberately unpinned from real history: a fictional coast in
a storybook maritime mid-century — call it the **lamp-and-engine era**.
Time is dated only relative to itself ("nineteen years since the Squall"),
never to a calendar year, which keeps the coast floating outside the real
world the way Sunless Sea and Hades handle time.

What exists: motor launches, jet skis, and competition hulls; typeset
jobbing presses; cameras; mercury weather glasses; insurance paperwork,
customs stamps, and a coastal racing federation with a newsletter;
condensed milk at the beacons; wetsuits and flare kits at the chandlery.
Social texture is roughly 1930s–50s: harbormasters and chandlers, folk
customs, empty-coffin funerals, mail boats — with the anachronistic
watersports gear waved in because the game is about watersports, and the
sea being older than all of it.

What pointedly does not exist: radio, telephones, electric light as
infrastructure, anything digital. Lighthouses burn oil and trimmed wicks;
messages travel by lamp code, bell, bangs on a beacon rail, mail boat,
and the tavern.

That absence is load-bearing, not an oversight, and it is the setting's
one hard rule for new content:

> **No communication faster than light on water.** News moves at the
> speed of a boat, a beam, or a bell. Nobody owns a wireless set.

Nearly the entire plot depends on information moving slowly and
physically: a keeper can spend nineteen years not knowing, rescue happens
because somebody *hears* a whistle, two brothers can feud by knot-code,
and the sea itself gets to be the postal service. Give this coast radios
and the central mystery collapses in a week. When writing new storylets
or almanac pages, date things only relative to the Squall, and check any
new gadget against the lists above.

## Extending the corpus

Add a JSON file to `data/story/` and list it in `FILES` in
`src/story.rs`. Unknown fields fail to load, so a typo in an effect or a
requirement shows up at once. `tests/story.rs` checks unique ids, that
every `goto` lands, that every warden and elite hook has a storylet, and
that every Almanac page can be found. Elite hooks (`elite_<id>`) and warden
hooks (`boss_<id>`) are where new story for those fights goes.
