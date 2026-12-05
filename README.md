# Saltwake

A watersports roguelite where the sea remembers. It is an audio game for
blind and visually impaired players, built on
[Hearken](https://github.com/orinks-games/hearken).

You are the Tideborn, washed up at Greywater Quay with no memory, a brass
key, and a habit of not drowning. Each tide is a run across reaches of open
water, one heading at a time. Come home and your salvage becomes pearls.
Wreck and you bank half. Either way the quay has more to say, and the
Drowned Almanac fills with pages about who you were.

- Seven contests played in real time: boat races, jet ski slaloms, wreck
  dives, storm crossings, fishing, rescues and salvage.
- Four reaches, each with two elites and a warden at the end: a shark that
  hunts you through a wreck, a hulk that falls in around you, a giant
  grouper, a waterspout, a fog regatta, a ghost ferry to follow, a
  leviathan, and the Undertow.
- A chart of branching headings with beacons, reef hazards, traders and
  events between contests.
- Twenty-two Tidings that change how you play for the rest of a tide, eight
  of them unlocked by beating elites.
- Six vessels that handle differently, each with a trait of its own, and
  eight pieces of gear.
- A story told across runs, about 36,000 words counting the 50-page
  Almanac, plus 133 achievements, keepsakes to return, and Tide Marks after
  the finale.
- A top-down view of every contest for anyone watching.
- The original 18-track soundtrack.

## Controls

On the chart and in menus, Up and Down move, Enter chooses, F1 says what
the focused row is, and Escape goes back or pauses. In a contest the arrows
steer and work the throttle, or swim, or turn the rod and fight a fish.
Space boosts, jumps, braces, casts, strikes or hauls, depending on the
contest. S listens around, C says your heading and where you are going, T
reads your status, B opens your stores, R repeats the last line, and Page
Down and Page Up go through hatches in a dive. Every game control can be
moved to another key or button in Settings. The full manual is in
`help.md`, and F1 reads it in the game.

## Build and run

Install the tools in Hearken's
[Getting started](https://github.com/orinks-games/hearken#getting-started),
then in this folder:

    cargo run --release

Run it from this folder so the game finds `sounds/`.

## Tests

    cargo test

`tests/contests.rs` starts every contest, elite and warden with every
vessel and plays each one with random input until it ends or a minute
passes. `tests/voyage.rs` plays whole tides from the title screen with a
careless bot. `tests/balance.rs` plays every contest, elite and warden with scripted
players that only use what the game says (the compass, the listen around,
status and its calls) and prints their win rates. It fails if an everyday
contest becomes nearly unwinnable, if an elite or warden is never won, or
if doing nothing or mashing Space with the throttle open wins anything.
`tests/story.rs` checks the story data: unique ids, every
`goto` lands, every warden and elite has a storylet, and every Almanac page
can be found.

## Playing through the agent server

A debug build with the `agent-server` feature runs an MCP server inside the
game, so an agent can press keys, wait and listen to what the game says.
`.mcp.json` starts it:

    cargo run --features agent-server -- --agent-server

## Sounds and music

Every sound and music track in `sounds/` was rendered from the original
Python synthesizers. They are kept in `tools/legacy_synth/`, and
`tools/render_sounds.py` rebuilds the files. Pass `--music` to render the
soundtrack from `data/music.json` as well; that needs `numpy` and `ffmpeg`.

## Releases

`.github/workflows/release.yml` runs `hearken release` on Windows, macOS
and Linux. Start it by hand for test builds, or push a `v` tag to attach
the downloads to that tag's GitHub release.

## License

MIT. See `LICENSE`.
