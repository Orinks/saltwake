//! The game's own settings: how much time the contests give, and whether
//! the rudder centres itself.

use hearken::menu::{Label, MenuItem};
use hearken::screens::{SettingsRow, SettingsScreen};
use hearken::Ctx;
use serde::{Deserialize, Serialize};

use crate::Saltwake;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    /// Percent of the usual time every timed moment gives: 100, 125, 150.
    pub reaction: u32,
    /// The rudder returns to centre when no steering key is held.
    pub centre_rudder: bool,
    /// Speak the distance to the next goal every so often.
    pub distance_calls: bool,
    /// Say distances in feet rather than metres.
    pub feet: bool,
    /// Play recorded ElevenLabs narration and character dialogue while keeping
    /// menus, choices, status, and contest calls on the screen reader.
    pub voiced_story: bool,
    /// Play the solo piano arrangement instead of the acoustic folk soundtrack.
    pub piano_music: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            reaction: 100,
            centre_rudder: true,
            distance_calls: true,
            feet: true,
            voiced_story: true,
            piano_music: false,
        }
    }
}

impl Options {
    /// How much longer than usual each timed moment lasts.
    pub fn time(&self) -> f32 {
        self.reaction.clamp(100, 200) as f32 / 100.0
    }
}

fn units_value(ctx: &Ctx<Saltwake>) -> String {
    if ctx.settings.game.feet {
        "feet"
    } else {
        "metres"
    }
    .into()
}

fn toggle_units(ctx: &mut Ctx<Saltwake>) {
    ctx.settings.game.feet = !ctx.settings.game.feet;
    crate::words::set_feet(ctx.settings.game.feet);
    ctx.save_settings();
}

const REACTIONS: [u32; 3] = [100, 125, 150];

fn reaction_value(ctx: &Ctx<Saltwake>) -> String {
    match ctx.settings.game.reaction {
        125 => "generous".into(),
        150 => "very generous".into(),
        _ => "normal".into(),
    }
}

fn on_off(on: bool) -> String {
    if on { "on" } else { "off" }.into()
}

fn rudder_value(ctx: &Ctx<Saltwake>) -> String {
    on_off(ctx.settings.game.centre_rudder)
}

fn calls_value(ctx: &Ctx<Saltwake>) -> String {
    on_off(ctx.settings.game.distance_calls)
}

fn voiced_story_value(ctx: &Ctx<Saltwake>) -> String {
    on_off(ctx.settings.game.voiced_story)
}

fn toggle_voiced_story(ctx: &mut Ctx<Saltwake>) {
    ctx.settings.game.voiced_story = !ctx.settings.game.voiced_story;
    if !ctx.settings.game.voiced_story {
        crate::voice::stop(ctx);
    }
    ctx.save_settings();
}

fn music_arrangement_value(ctx: &Ctx<Saltwake>) -> String {
    if ctx.settings.game.piano_music {
        "solo piano"
    } else {
        "acoustic folk"
    }
    .into()
}

fn toggle_music_arrangement(ctx: &mut Ctx<Saltwake>) {
    ctx.settings.game.piano_music = !ctx.settings.game.piano_music;
    crate::music::refresh(ctx);
    ctx.save_settings();
}

fn step_reaction(ctx: &mut Ctx<Saltwake>, delta: i32) {
    let o = &mut ctx.settings.game;
    let at = REACTIONS.iter().position(|&s| s == o.reaction).unwrap_or(0) as i32;
    o.reaction = REACTIONS[(at + delta).rem_euclid(REACTIONS.len() as i32) as usize];
    ctx.save_settings();
}

fn toggle_rudder(ctx: &mut Ctx<Saltwake>) {
    ctx.settings.game.centre_rudder = !ctx.settings.game.centre_rudder;
    ctx.save_settings();
}

fn toggle_calls(ctx: &mut Ctx<Saltwake>) {
    ctx.settings.game.distance_calls = !ctx.settings.game.distance_calls;
    ctx.save_settings();
}

type Screen = SettingsScreen<Saltwake>;

pub fn rows(mut rows: Vec<SettingsRow<Saltwake>>) -> Vec<SettingsRow<Saltwake>> {
    let reaction = MenuItem::new(
        Label::dynamic(|_s: &Screen, ctx: &Ctx<Saltwake>| {
            format!("Reaction time: {}", reaction_value(ctx))
        }),
        |_s: &mut Screen, ctx: &mut Ctx<Saltwake>| {
            step_reaction(ctx, 1);
            ctx.say(format!("Reaction time: {}.", reaction_value(ctx)));
        },
    )
    .help("Generous gives every timed moment a quarter more time, very generous a half more: setting a hook, timing a jump, a breath, a deadline.")
    .adjustable(|_s: &mut Screen, ctx: &mut Ctx<Saltwake>, delta| step_reaction(ctx, delta));
    let rudder = MenuItem::new(
        Label::dynamic(|_s: &Screen, ctx: &Ctx<Saltwake>| {
            format!("Centre the rudder: {}", rudder_value(ctx))
        }),
        |_s: &mut Screen, ctx: &mut Ctx<Saltwake>| {
            toggle_rudder(ctx);
            ctx.say(format!("Centre the rudder: {}.", rudder_value(ctx)));
        },
    )
    .help("On, the boat runs straight when you let go of the steering keys. Off, the rudder stays where you leave it.")
    .adjustable(|_s: &mut Screen, ctx: &mut Ctx<Saltwake>, _d| toggle_rudder(ctx));
    let calls = MenuItem::new(
        Label::dynamic(|_s: &Screen, ctx: &Ctx<Saltwake>| {
            format!("Distance calls: {}", calls_value(ctx))
        }),
        |_s: &mut Screen, ctx: &mut Ctx<Saltwake>| {
            toggle_calls(ctx);
            ctx.say(format!("Distance calls: {}.", calls_value(ctx)));
        },
    )
    .help("On, the game says how far the next mark is as you close on it.")
    .adjustable(|_s: &mut Screen, ctx: &mut Ctx<Saltwake>, _d| toggle_calls(ctx));
    let units = MenuItem::new(
        Label::dynamic(|_s: &Screen, ctx: &Ctx<Saltwake>| {
            format!("Distances in: {}", units_value(ctx))
        }),
        |_s: &mut Screen, ctx: &mut Ctx<Saltwake>| {
            toggle_units(ctx);
            ctx.say(format!("Distances in: {}.", units_value(ctx)));
        },
    )
    .help("Whether the game says distances in feet or metres.")
    .adjustable(|_s: &mut Screen, ctx: &mut Ctx<Saltwake>, _d| toggle_units(ctx));
    let voiced = MenuItem::new(
        Label::dynamic(|_s: &Screen, ctx: &Ctx<Saltwake>| {
            format!("Narration and character voices: {}", voiced_story_value(ctx))
        }),
        |_s: &mut Screen, ctx: &mut Ctx<Saltwake>| {
            toggle_voiced_story(ctx);
            ctx.say(format!(
                "Narration and character voices: {}.",
                voiced_story_value(ctx)
            ));
        },
    )
    .help("On, story narration, character dialogue and Almanac pages play with recorded voices while menus and contests use your screen reader. Off, everything uses your screen reader.")
    .adjustable(|_s: &mut Screen, ctx: &mut Ctx<Saltwake>, _d| toggle_voiced_story(ctx));
    let arrangement = MenuItem::new(
        Label::dynamic(|_s: &Screen, ctx: &Ctx<Saltwake>| {
            format!("Soundtrack: {}", music_arrangement_value(ctx))
        }),
        |_s: &mut Screen, ctx: &mut Ctx<Saltwake>| {
            toggle_music_arrangement(ctx);
            ctx.say(format!("Soundtrack: {}.", music_arrangement_value(ctx)));
        },
    )
    .help("Acoustic folk plays the full band arrangement. Solo piano plays the quiet piano arrangement of every track.")
    .adjustable(|_s: &mut Screen, ctx: &mut Ctx<Saltwake>, _d| toggle_music_arrangement(ctx));
    let mut out = vec![
        SettingsRow::new("narration voices", voiced).value_first(voiced_story_value),
        SettingsRow::new("soundtrack", arrangement).value_first(music_arrangement_value),
        SettingsRow::new("units", units).value_first(units_value),
        SettingsRow::new("reaction", reaction).value_first(reaction_value),
        SettingsRow::new("rudder", rudder).value_first(rudder_value),
        SettingsRow::new("distance calls", calls).value_first(calls_value),
    ];
    out.append(&mut rows);
    out
}
