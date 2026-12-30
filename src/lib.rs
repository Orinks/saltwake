//! Saltwake: a watersports roguelite where the sea remembers.
//!
//! You are the Tideborn, washed up at Greywater Quay with no memory. Each
//! tide (a run) crosses reaches of open water, heading by heading: races,
//! slaloms, dives, storm crossings, fishing and rescues, played in real
//! time by ear, with elites mid-reach and a warden at the end of each.
//! Wreck or come home, the story moves.

pub mod activity;
mod books;
pub mod data;
mod music;
mod options;
pub mod practice;
pub mod profile;
mod quay;
pub mod rng;
pub mod run;
pub mod story;
mod storylet;
mod title;
pub mod voice;
mod voyage;
pub mod words;

use hearken::screens::SettingsRow;
use hearken::soundtrack::Track;
use hearken::speech::{Level, Rule, Verbosity};
use hearken::{Action, Bus, Chord, ControllerButton, Ctx, Key, PadChord, SoundConfig};

pub use options::Options;
pub use profile::Profile;
pub use quay::Quay;
pub use run::Run;
pub use title::Title;
pub use voyage::Voyage;

/// The help document, compiled in.
pub const HELP: &str = include_str!("../help.md");

pub struct Saltwake;

/// What every screen shares: the profile, the tide under way, and the
/// music.
#[derive(Default)]
pub struct World {
    pub profile: Profile,
    pub run: Option<Run>,
    pub jukebox: music::Jukebox,
    pub voice: voice::Speaker,
    /// For story picks at the quay, where no tide's dice are rolling.
    pub rng: rng::Rng,
    /// What the last contest came to, for the chart to take.
    pub report: Option<activity::Report>,
    /// What a menu over a contest decided (break off, use a store).
    pub pending_choice: Option<activity::Choice>,
    /// A leg is over: the chart moves on when it comes back.
    pub leg_done: bool,
    /// A contest to start when the chart comes back (after its storylet).
    pub start: Option<run::Contest>,
    /// A warden's Tiding was just chosen: the region-end choice comes next.
    pub boss_tiding: bool,
}

impl Default for rng::Rng {
    fn default() -> Self {
        rng::Rng::from_clock()
    }
}

impl World {
    pub fn save(&mut self, vault: &mut hearken::seal::Vault) {
        self.profile.save(vault);
        match &self.run {
            Some(run) => profile::save_run(vault, run),
            None => profile::clear_run(vault),
        }
    }
}

impl hearken::Game for Saltwake {
    const TITLE: &'static str = "Saltwake";
    const DATA_DIR: &'static str = "Saltwake";
    const ENV_PREFIX: &'static str = "SALTWAKE";
    type Event = ();
    type Data = World;
    type Settings = Options;
    type Action = Control;
    type Category = Say;

    fn sound() -> SoundConfig {
        let mut s = SoundConfig::default();
        // The sea is wide: marks a hundred metres off should still be heard.
        s.spatial.min_distance = 4.0;
        s.spatial.max_distance = 160.0;
        s.spatial.rolloff = 0.35;
        // Match Spawn's soundstage ducking: lower music, ambience, and SFX under
        // spoken narration and screen-reader calls.
        s.duck_buses = vec![Bus::MUSIC, Bus::AMBIENCE, Bus::EFFECTS];
        s.duck_level = 0.34;
        s
    }

    fn verbosity() -> Verbosity<Say> {
        const LEVELS: &[Level<Say>] = &[
            Level {
                id: "full",
                label: "Everything",
                rules: &[
                    (Say::Call, Rule::Full),
                    (Say::Guide, Rule::Full),
                    (Say::Warn, Rule::Full),
                    (Say::Find, Rule::Full),
                ],
            },
            Level {
                id: "lean",
                label: "No steering hints",
                rules: &[
                    (Say::Call, Rule::Full),
                    (Say::Guide, Rule::FirstTime),
                    (Say::Warn, Rule::Full),
                    (Say::Find, Rule::Full),
                ],
            },
            Level {
                id: "quiet",
                label: "Sounds over words",
                rules: &[
                    (Say::Call, Rule::Earcon("ui/tick")),
                    (Say::Guide, Rule::Silent),
                    (Say::Warn, Rule::Full),
                    (Say::Find, Rule::Terse),
                ],
            },
        ];
        Verbosity { levels: LEVELS }
    }

    fn discord() -> Option<hearken::DiscordConfig> {
        DISCORD_APP_ID.map(hearken::DiscordConfig::new)
    }

    fn presence(ctx: &Ctx<Self>) -> Option<hearken::Presence> {
        Some(match &ctx.game.run {
            Some(run) => hearken::Presence::new(format!("Sailing {}", run.region().name))
                .detail(format!("Tide {}", ctx.game.profile.tides)),
            None => hearken::Presence::new("At Greywater Quay"),
        })
    }

    fn settings_rows(_ctx: &Ctx<Self>, rows: Vec<SettingsRow<Self>>) -> Vec<SettingsRow<Self>> {
        options::rows(rows)
    }

    fn soundtrack() -> Vec<Track> {
        soundtrack()
    }
}

/// Gameplay lines, by what they are for, so the player's verbosity level
/// can quiet some of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Say {
    /// The course: a mark rounded, a gate passed, a lap, a place.
    Call,
    /// Steering hints: which way the next mark lies.
    Guide,
    /// Danger: a reef, a wave, a hull hit, breath running out.
    Warn,
    /// Finds and catches.
    Find,
}

impl hearken::speech::Category for Say {
    fn all() -> &'static [Self] {
        &[Say::Call, Say::Guide, Say::Warn, Say::Find]
    }
    fn id(self) -> &'static str {
        match self {
            Say::Call => "call",
            Say::Guide => "guide",
            Say::Warn => "warn",
            Say::Find => "find",
        }
    }
}

/// The controls the player can move to other keys and buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Control {
    Left,
    Right,
    Up,
    Down,
    Act,
    Sonar,
    Descend,
    Ascend,
    Compass,
    Status,
    Stores,
    Advice,
    Repeat,
}

/// The Saltwake application on Discord, for Rich Presence. A build can
/// point at another application through `SALTWAKE_DISCORD_APP_ID`.
const DISCORD_APP_ID: Option<&str> = match option_env!("SALTWAKE_DISCORD_APP_ID") {
    Some(id) => Some(id),
    None => Some("1578798438898868355"),
};

/// Puts the player's own bindings into text: `{Act}` becomes whatever
/// Act is bound to, capitalised where it opens a sentence.
pub fn keys(ctx: &Ctx<Saltwake>, text: &str) -> String {
    const ALL: [(&str, Control); 13] = [
        ("{Left}", Control::Left),
        ("{Right}", Control::Right),
        ("{Up}", Control::Up),
        ("{Down}", Control::Down),
        ("{Act}", Control::Act),
        ("{Sonar}", Control::Sonar),
        ("{Descend}", Control::Descend),
        ("{Ascend}", Control::Ascend),
        ("{Compass}", Control::Compass),
        ("{Status}", Control::Status),
        ("{Stores}", Control::Stores),
        ("{Advice}", Control::Advice),
        ("{Repeat}", Control::Repeat),
    ];
    if !text.contains('{') {
        return text.to_string();
    }
    let mut out = text.to_string();
    for (token, action) in ALL {
        while let Some(i) = out.find(token) {
            let name = ctx.control_name(action);
            let before = out[..i].trim_end();
            let opens = before.is_empty() || before.ends_with(['.', '!', '?', ':']);
            let name = if opens {
                hearken::text::sentence_start(&name)
            } else {
                name
            };
            out.replace_range(i..i + token.len(), &name);
        }
    }
    out
}

impl Action for Control {
    fn all() -> &'static [Self] {
        &[
            Control::Left,
            Control::Right,
            Control::Up,
            Control::Down,
            Control::Act,
            Control::Sonar,
            Control::Descend,
            Control::Ascend,
            Control::Compass,
            Control::Status,
            Control::Stores,
            Control::Advice,
            Control::Repeat,
        ]
    }
    fn id(self) -> &'static str {
        match self {
            Control::Left => "left",
            Control::Right => "right",
            Control::Up => "up",
            Control::Down => "down",
            Control::Act => "act",
            Control::Sonar => "sonar",
            Control::Descend => "descend",
            Control::Ascend => "ascend",
            Control::Compass => "compass",
            Control::Status => "status",
            Control::Stores => "stores",
            Control::Advice => "advice",
            Control::Repeat => "repeat",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Control::Left => "Steer or swim left",
            Control::Right => "Steer or swim right",
            Control::Up => "Throttle up, swim forward, reel in",
            Control::Down => "Throttle down, swim back, give line",
            Control::Act => "Boost, jump, grab, haul or cast",
            Control::Sonar => "Listen around, or ping sonar in a dive",
            Control::Descend => "Dive through a hatch",
            Control::Ascend => "Climb through a hatch",
            Control::Compass => "Heading and the way to the goal",
            Control::Status => "Status",
            Control::Stores => "Use stores",
            Control::Advice => "What to do now",
            Control::Repeat => "Repeat the last line",
        }
    }
    fn default_keys(self) -> &'static [Chord] {
        match self {
            Control::Left => const { &[Chord::plain(Key::Left)] },
            Control::Right => const { &[Chord::plain(Key::Right)] },
            Control::Up => const { &[Chord::plain(Key::Up)] },
            Control::Down => const { &[Chord::plain(Key::Down)] },
            Control::Act => const { &[Chord::plain(Key::Space)] },
            Control::Sonar => const { &[Chord::plain(Key::S)] },
            Control::Descend => const { &[Chord::plain(Key::PageDown)] },
            Control::Ascend => const { &[Chord::plain(Key::PageUp)] },
            Control::Compass => const { &[Chord::plain(Key::C)] },
            Control::Status => const { &[Chord::plain(Key::T)] },
            Control::Stores => const { &[Chord::plain(Key::B)] },
            Control::Advice => const { &[Chord::plain(Key::H)] },
            Control::Repeat => const { &[Chord::plain(Key::R)] },
        }
    }
    fn default_pad(self) -> &'static [PadChord] {
        match self {
            Control::Left => const { &[PadChord::plain(ControllerButton::DPadLeft)] },
            Control::Right => const { &[PadChord::plain(ControllerButton::DPadRight)] },
            Control::Up => const { &[PadChord::plain(ControllerButton::DPadUp)] },
            Control::Down => const { &[PadChord::plain(ControllerButton::DPadDown)] },
            Control::Act => const { &[PadChord::plain(ControllerButton::A)] },
            Control::Sonar => const { &[PadChord::plain(ControllerButton::X)] },
            Control::Descend => const { &[PadChord::plain(ControllerButton::RightShoulder)] },
            Control::Ascend => const { &[PadChord::plain(ControllerButton::LeftShoulder)] },
            Control::Compass => const { &[PadChord::plain(ControllerButton::Y)] },
            Control::Status => const { &[PadChord::plain(ControllerButton::LeftStick)] },
            Control::Stores => const { &[PadChord::plain(ControllerButton::B)] },
            Control::Advice => const { &[PadChord::plain(ControllerButton::Misc1)] },
            Control::Repeat => const { &[PadChord::plain(ControllerButton::RightStick)] },
        }
    }
}

/// Says the last line again, without the event voice's marker.
pub fn repeat_last(ctx: &mut Ctx<Saltwake>) {
    let last = ctx
        .transcript
        .iter()
        .rev()
        .map(|l| l.strip_prefix("[event] ").unwrap_or(l).to_string())
        .find(|l| !l.trim().is_empty());
    if let Some(line) = last {
        ctx.say(line);
    }
}

/// Speaks what the profile newly earned, queued so it never talks over
/// the moment that earned it.
pub fn announce_achievements(ctx: &mut Ctx<Saltwake>) {
    let new = ctx.game.profile.check_achievements();
    if new.is_empty() {
        return;
    }
    ctx.audio.play("sfx/big_success", hearken::Bus::UI);
    for a in new {
        ctx.say_queued(format!(
            "Achievement unlocked: {}. {}",
            a.name, a.description
        ));
    }
}

/// The music, as the soundtrack menu lists it. Each piece unlocks the
/// first time it plays in the game.
pub fn soundtrack() -> Vec<Track> {
    let hints = |id: &str| -> &'static str {
        match id {
            "saltwake_theme" => "Open the game.",
            "greywater_quay" => "Come ashore at Greywater Quay.",
            "quiet_lines" => "Read the Drowned Almanac.",
            "the_shallows" => "Set out on a tide.",
            "the_chop" => "Sail the Chop.",
            "wreckwater" => "Sail Wreckwater.",
            "glass_squall" => "Sail into the Glass Squall.",
            "open_throttle" => "Race.",
            "buoy_dance" => "Run a slalom.",
            "beneath" => "Dive a wreck.",
            "teeth_of_the_wind" => "Cross a storm.",
            "line_and_lure" => "Go fishing.",
            "heave_to" => "Answer a distress call.",
            "warden" => "Face a reach warden.",
            "undertow" => "Face what waits at the end of the Glass Squall.",
            "driftwood" => "Wreck.",
            "homecoming" => "Come home from a tide.",
            "lanterns_lit" => "Finish the story.",
            _ => "Keep sailing.",
        }
    };
    let mut tracks: Vec<Track> = data::content()
        .music
        .iter()
        .map(|t| {
            Track::clip(t.id.clone(), t.title.clone(), format!("music/{}", t.id))
                .about(sentence(&t.mood))
                .hint(hints(&t.id))
        })
        .collect();
    if let Some(t) = tracks.pop() {
        // The finale's piece stays hidden until it is heard.
        tracks.push(t.secret());
    }
    tracks
}

fn sentence(s: &str) -> String {
    let mut t = hearken::text::sentence_start(s);
    if !t.ends_with('.') {
        t.push('.');
    }
    t
}
