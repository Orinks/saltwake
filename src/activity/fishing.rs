//! Fishing: read the water, cast, strike, and fight.
//!
//! Schools sound where they feed. Turn the rod with Left and Right, hold
//! Space to load the cast and let go to throw: the longer the hold, the
//! further it flies. Nibbles tease; a bite is the hard knock, and Space
//! strikes it. Then the fight: the line sings higher as it tightens. Up
//! reels, Down gives line, and when the fish runs left or right, pull the
//! other way. Too tight and it snaps; too slack and the hook falls out.

use hearken::audio::Start;
use hearken::synth::fundsp::prelude32::*;
use hearken::synth::Params;
use hearken::visuals::Scene;
use hearken::{Bus, Ctx, Sound};

use super::helm::{self, ahead, at, dist, turn_to, View, P};
use super::{answer, call, warn, Env, Play, Report};
use crate::run::{Contest, Elite, Item};
use crate::{Control, Saltwake, Say};

/// The fishing line under strain: it sings higher as `tension` rises.
pub fn line_voice(p: &Params) -> Box<dyn AudioUnit> {
    let t = var(&p.get("tension"));
    let hum = (t.clone() * 900.0 + 160.0) >> sine() >> (lowpass_hz(2400.0, 0.6) * 0.09);
    let creak = (noise() >> bandpass_hz(1800.0, 4.0)) * (t * 0.12);
    Box::new(hum + creak)
}

struct Species {
    name: &'static str,
    kg: (f32, f32),
    strength: f32,
    /// Seconds between runs.
    runs: f32,
}

const SPECIES: [Species; 5] = [
    Species {
        name: "mackerel",
        kg: (0.6, 1.6),
        strength: 0.55,
        runs: 4.0,
    },
    Species {
        name: "sea bass",
        kg: (1.5, 5.0),
        strength: 0.8,
        runs: 3.5,
    },
    Species {
        name: "pollack",
        kg: (2.0, 7.0),
        strength: 0.95,
        runs: 3.2,
    },
    Species {
        name: "cod",
        kg: (3.0, 10.0),
        strength: 1.05,
        runs: 3.6,
    },
    Species {
        name: "conger eel",
        kg: (6.0, 18.0),
        strength: 1.25,
        runs: 2.4,
    },
];

const GNASHER: Species = Species {
    name: "Old Gnasher",
    kg: (60.0, 80.0),
    strength: 1.45,
    runs: 2.0,
};

struct School {
    pos: P,
    sound: Sound,
    /// Fish taken from it: each one makes the rest warier.
    taken: u32,
}

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Aim,
    /// Loading the cast: 0 to 1.
    Load(f32),
    /// The bobber is out. Seconds to the bite, nibbles to come first.
    Wait {
        bite: f32,
        nibble: f32,
    },
    /// Struck at: seconds left to set the hook.
    Bite(f32),
    Fight,
}

struct Fish {
    species: &'static Species,
    kg: f32,
    stamina: f32,
    /// Seconds into the current run, or until the next.
    run_left: f32,
    /// -1 left, 0 straight out, 1 right; None while resting.
    run: Option<i32>,
}

pub struct Fishing {
    contest: Contest,
    stage: Stage,
    aim: f32,
    aim_tick: i32,
    schools: Vec<School>,
    bobber: P,
    line: f32,
    tension: f32,
    slack: f32,
    fish: Option<Fish>,
    voice: Sound,
    landed: Vec<(&'static str, f32)>,
    lost: u32,
    clock: f32,
    limit: f32,
    target: usize,
    no_throw: bool,
    nibbled: bool,
    /// Seconds the line has been past breaking strain.
    strain: f32,
}

impl Fishing {
    pub fn new(contest: Contest, env: &mut Env) -> Fishing {
        let rng = &mut env.run.rng;
        let gnasher = contest == Contest::Elite(Elite::OldGnasher);
        let n = if gnasher { 1 } else { 3 };
        let schools = (0..n)
            .map(|_| School {
                pos: {
                    let d = ahead(rng.range(-110.0, 110.0));
                    let r = if gnasher { 42.0 } else { rng.range(14.0, 38.0) };
                    (d.0 * r, d.1 * r)
                },
                sound: Sound::NONE,
                taken: 0,
            })
            .collect();
        Fishing {
            contest,
            stage: Stage::Aim,
            aim: 0.0,
            aim_tick: 0,
            schools,
            bobber: (0.0, 0.0),
            line: 0.0,
            tension: 0.0,
            slack: 0.0,
            fish: None,
            voice: Sound::NONE,
            landed: Vec::new(),
            lost: 0,
            clock: 0.0,
            limit: if gnasher { 180.0 } else { 150.0 },
            target: if gnasher { 1 } else { 3 },
            no_throw: env.run.has_tag("no_throw"),
            nibbled: false,
            strain: 0.0,
        }
    }

    fn gnasher(&self) -> bool {
        self.contest == Contest::Elite(Elite::OldGnasher)
    }

    fn nearest_school(&self, p: P) -> Option<(usize, f32)> {
        self.schools
            .iter()
            .enumerate()
            .map(|(i, s)| (i, dist(p, s.pos)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }

    fn cast(&mut self, ctx: &mut Ctx<Saltwake>, env: &mut Env, power: f32) {
        let skill = 1.0 + env.skill("fishing_skill");
        let chum = if env.chum { 2.0 } else { 1.0 };
        let rng = &mut env.run.rng;
        let reach = 8.0 + power * 40.0;
        let wobble = rng.range(-6.0, 6.0);
        let d = ahead(self.aim + wobble);
        self.bobber = (d.0 * reach, d.1 * reach);
        self.line = reach;
        ctx.audio.play("sfx/cast", Bus::EFFECTS);
        ctx.audio.play_at("sfx/plop", at(self.bobber), Bus::EFFECTS);
        let (school_d, wary) = match self.nearest_school(self.bobber) {
            Some((i, d)) => (d, self.schools[i].taken as f32),
            None => (99.0, 0.0),
        };
        let mut bite = if school_d < 10.0 {
            rng.range(2.0, 5.0)
        } else if school_d < 20.0 {
            rng.range(5.0, 9.0)
        } else {
            rng.range(10.0, 18.0)
        };
        bite = bite * (1.0 + wary * 0.3) / (skill * chum);
        if self.gnasher() && school_d > 12.0 {
            // He only feeds in his hole; out there, only small fry.
            bite *= 1.5;
        }
        let near = if school_d < 10.0 {
            "Right on the school."
        } else if school_d < 20.0 {
            "Near the school."
        } else {
            "Open water."
        };
        call(
            ctx,
            Say::Call,
            format!(
                "{}. {near}",
                crate::words::sentence(&crate::words::metres(reach))
            ),
        );
        self.stage = Stage::Wait {
            bite,
            nibble: rng.range(0.8, bite.max(1.0)),
        };
    }

    fn hook(&mut self, ctx: &mut Ctx<Saltwake>, env: &mut Env) {
        let rng = &mut env.run.rng;
        let near = self.nearest_school(self.bobber);
        let in_hole = near.is_some_and(|(_, d)| d < 12.0);
        let species: &'static Species = if self.gnasher() && in_hole {
            &GNASHER
        } else {
            // Bigger fish are likelier on the school and in harder water.
            let lean = (env.difficulty - 1.0).max(0.0)
                + if near.is_some_and(|(_, d)| d < 10.0) {
                    0.6
                } else {
                    0.0
                };
            let w: Vec<f32> = (0..SPECIES.len())
                .map(|i| 1.0 + lean * i as f32 * 0.5 - if i > 2 { 0.4 } else { 0.0 })
                .collect();
            &SPECIES[rng.weighted(&w)]
        };
        let kg = rng.range(species.kg.0, species.kg.1);
        let stamina = 6.0 + kg.sqrt() * 4.0 * species.strength;
        self.fish = Some(Fish {
            species,
            kg,
            stamina,
            run_left: 1.0,
            run: None,
        });
        self.tension = 0.45;
        self.slack = 0.0;
        self.strain = 0.0;
        self.voice = ctx.audio.start_voice(
            line_voice,
            &[("tension", 0.45)],
            Some(at(self.bobber)),
            Bus::EFFECTS,
        );
        if let Some((i, _)) = near {
            self.schools[i].taken += 1;
        }
        self.stage = Stage::Fight;
        ctx.rumble(hearken::rumble::Effect::thump(0.5));
        if species.name == GNASHER.name {
            warn(ctx, "The rod bends to the water. It is him.");
        } else {
            call(ctx, Say::Call, "Hooked!");
        }
    }

    fn lose(&mut self, ctx: &mut Ctx<Saltwake>, why: &str) {
        ctx.audio.stop(self.voice, 100);
        self.voice = Sound::NONE;
        self.fish = None;
        self.lost += 1;
        self.stage = Stage::Aim;
        warn(ctx, why.to_string());
    }

    fn fight(&mut self, ctx: &mut Ctx<Saltwake>, env: &mut Env, dt: f32) -> Option<&'static str> {
        let reel = ctx.action_held(Control::Up);
        let give = ctx.action_held(Control::Down);
        let left = ctx.action_held(Control::Left);
        let right = ctx.action_held(Control::Right);
        let skill = env.skill("fishing_skill");
        let rng = &mut env.run.rng;
        let fish = self.fish.as_mut()?;
        let tired = fish.stamina <= 0.0;
        fish.run_left -= dt;
        if fish.run_left <= 0.0 {
            if fish.run.is_some() || tired {
                fish.run = None;
                fish.run_left = rng.range(0.6, 1.0) * fish.species.runs;
            } else {
                let dir = rng.int(-1, 1);
                fish.run = Some(dir);
                fish.run_left = rng.range(1.2, 2.6);
                let what = match dir {
                    -1 => "Runs left!",
                    1 => "Runs right!",
                    _ => "Runs deep!",
                };
                call(ctx, Say::Call, what);
                ctx.audio.play_at("sfx/reel", at(self.bobber), Bus::EFFECTS);
            }
        }
        let strength = fish.species.strength * (1.0 - skill * 0.5);
        let mut rise = 0.0;
        let mut drain = 0.4;
        if let Some(dir) = fish.run {
            let against = (dir < 0 && right) || (dir > 0 && left);
            let with = (dir < 0 && left) || (dir > 0 && right);
            let mut r = 0.55 * strength;
            if against {
                r *= 0.45;
                drain += 1.6;
            } else if with {
                r *= 1.3;
            } else if dir == 0 {
                drain += 0.3;
            }
            rise += r;
            // A tight line drags: the harder you hold, the less it takes.
            self.line += 2.5 * strength * (1.1 - self.tension.min(1.0)) * dt;
        }
        if reel {
            let speed = if tired {
                5.0
            } else if fish.run.is_some() {
                1.2
            } else {
                3.0
            };
            self.line -= speed * dt;
            rise += if tired { 0.1 } else { 0.25 };
            drain += 0.6;
        }
        if give {
            self.line += 3.5 * dt;
            rise -= 1.4;
        }
        if !reel && !give && fish.run.is_none() {
            // Resting fish, idle reel: the line eases off.
            rise -= 0.25;
        }
        // Holding good tension tires the fish fastest.
        if (0.35..0.85).contains(&self.tension) {
            drain += 0.5;
        }
        fish.stamina -= drain * dt;
        self.tension = (self.tension + rise * dt).clamp(0.0, 1.5);
        let side = match fish.run {
            Some(d) => d as f32 * 50.0,
            None => 0.0,
        };
        let d = ahead(self.aim + side);
        self.bobber = (d.0 * self.line, d.1 * self.line);
        ctx.audio.set_position(self.voice, Some(at(self.bobber)));
        ctx.audio
            .set_voice_param(self.voice, "tension", self.tension.min(1.0));
        // Past breaking strain the line creaks; hold it there and it parts.
        if self.tension >= 0.92 + skill * 0.4 {
            if self.strain == 0.0 {
                ctx.audio.play("sfx/creak", Bus::EFFECTS);
                warn(ctx, "Line creaking! Give line.");
            }
            self.strain += dt;
            if self.strain > 0.45 * env.time {
                ctx.audio.play("sfx/snap", Bus::EFFECTS);
                return Some("Crack! The line parts.");
            }
        } else {
            self.strain = 0.0;
        }
        if self.tension < 0.08 {
            self.slack += dt;
            if self.slack > 1.3 * env.time && !self.no_throw && !tired {
                ctx.audio.play("sfx/slack", Bus::EFFECTS);
                return Some("The line goes slack. It shook the hook.");
            }
        } else {
            self.slack = 0.0;
        }
        if self.line > 100.0 {
            return Some("Spooled: it took every bit of line you had.");
        }
        None
    }

    fn land(&mut self, ctx: &mut Ctx<Saltwake>) {
        ctx.audio.stop(self.voice, 100);
        self.voice = Sound::NONE;
        if let Some(f) = self.fish.take() {
            ctx.audio.play("sfx/landed", Bus::EFFECTS);
            call(
                ctx,
                Say::Call,
                format!("Landed! A {}, {:.1} kilos.", f.species.name, f.kg),
            );
            self.landed.push((f.species.name, f.kg));
        }
        self.stage = Stage::Aim;
    }

    fn report(&self, env: &Env) -> Report {
        let n = self.landed.len();
        let biggest = self.landed.iter().map(|f| f.1).fold(0.0, f32::max);
        let kilos: f32 = self.landed.iter().map(|f| f.1).sum();
        let names: Vec<String> = self
            .landed
            .iter()
            .map(|f| format!("a {} of {:.1} kilos", f.0, f.1))
            .collect();
        let best = (biggest * 10.0).round() as i64;
        if self.gnasher() {
            let got = self.landed.iter().any(|f| f.0 == GNASHER.name);
            if got {
                let mut r = Report::new(
                    true,
                    format!("Old Gnasher lies on the deck, {biggest:.0} kilos of grudge."),
                )
                .detail("Half the harbour will say you made it up.")
                .renown(3)
                .stat("fish_caught", n as i32)
                .best("best_fish", best, false);
                r.salvage = (kilos / 3.0).round() as i32;
                return r;
            }
            let mut r = Report::new(false, "Old Gnasher keeps his hole and his reputation.");
            if n > 0 {
                r = r.stat("fish_caught", n as i32);
            }
            r.salvage = (kilos / 3.0).round() as i32;
            return r;
        }
        let ok = n >= 2;
        let mut r = Report::new(
            ok,
            if n == 0 {
                "Nothing in the bucket but seawater.".to_string()
            } else {
                format!(
                    "{} in the bucket: {}.",
                    crate::words::count(n as i64, "fish", "fish"),
                    crate::words::join_and(&names)
                )
            },
        );
        if n > 0 {
            r = r
                .stat("fish_caught", n as i32)
                .best("best_fish", best, false);
        }
        if ok {
            r = r.renown(if n >= self.target { 2 } else { 1 });
        }
        r.salvage = (kilos / 2.0 * env.difficulty.max(1.0)).round() as i32;
        r
    }
}

impl Play for Fishing {
    fn title(&self) -> String {
        match self.contest {
            Contest::Elite(e) => e.name().into(),
            _ => "Fishing".into(),
        }
    }

    fn intro(&self) -> String {
        if self.gnasher() {
            return "Old Gnasher feeds in one hole, and you can hear it bubbling. Cast right onto it and nothing smaller will matter. He is strong, he runs often, and he waits for slack.".into();
        }
        format!(
            "Schools feed where you hear them. Land {} fish before the light goes; two will do. A bite knocks hard: nibbles before it only tease.",
            self.target
        )
    }

    fn controls(&self) -> String {
        "{Left} and {Right} turn the rod. Hold {Act} to load a cast, and let go to throw. {Act} strikes a bite. In the fight, {Up} reels, {Down} gives line, and {Left} or {Right} pull against a run.".into()
    }

    fn music(&self) -> &'static str {
        "music/line_and_lure"
    }

    fn begin(&mut self, ctx: &mut Ctx<Saltwake>, _env: &mut Env) {
        ctx.audio.set_listener(at((0.0, 0.0)), 0.0);
        for s in &mut self.schools {
            s.sound = ctx.audio.start_at_with(
                if self.contest == Contest::Elite(Elite::OldGnasher) {
                    "sfx/bubbles"
                } else {
                    "sfx/school"
                },
                Some(at(s.pos)),
                Bus::EFFECTS,
                Start {
                    looping: true,
                    volume: 0.8,
                    ..Start::ONCE
                },
            );
        }
        let line = self.compass_line();
        call(ctx, Say::Guide, line);
    }

    fn input(&mut self, ctx: &mut Ctx<Saltwake>, env: &mut Env, action: Control) {
        if action != Control::Act {
            return;
        }
        match self.stage {
            Stage::Aim => self.stage = Stage::Load(0.0),
            Stage::Wait { .. } => {
                ctx.audio.play("sfx/reel", Bus::EFFECTS);
                call(ctx, Say::Call, "Nothing on it. You reel in.");
                self.stage = Stage::Aim;
            }
            Stage::Bite(_) => self.hook(ctx, env),
            _ => {}
        }
    }

    fn tick(&mut self, ctx: &mut Ctx<Saltwake>, env: &mut Env, dt: f32) -> Option<Report> {
        self.clock += dt;
        // Schools drift as they feed.
        for s in &mut self.schools {
            let wander = ahead(self.clock * 7.0 + s.pos.0);
            s.pos.0 += wander.0 * 0.4 * dt;
            s.pos.1 += wander.1 * 0.4 * dt;
            ctx.audio.set_position(s.sound, Some(at(s.pos)));
        }
        match self.stage {
            Stage::Aim => {
                let l = ctx.action_held(Control::Left);
                let r = ctx.action_held(Control::Right);
                if l != r {
                    self.aim = (self.aim + if l { -70.0 } else { 70.0 } * dt).clamp(-150.0, 150.0);
                    let t = (self.aim / 15.0).round() as i32;
                    if t != self.aim_tick {
                        self.aim_tick = t;
                        ctx.audio.play("sfx/tick", Bus::UI);
                    }
                }
                ctx.audio
                    .set_listener(at((0.0, 0.0)), self.aim.rem_euclid(360.0));
            }
            Stage::Load(p) => {
                if ctx.action_held(Control::Act) {
                    let np = (p + dt / 1.3).min(1.0);
                    if (np * 5.0).floor() > (p * 5.0).floor() {
                        ctx.audio.start_with(
                            "sfx/tick",
                            Bus::UI,
                            Start {
                                pitch: 0.8 + np,
                                ..Start::ONCE
                            },
                        );
                    }
                    self.stage = Stage::Load(np);
                } else {
                    self.cast(ctx, env, p);
                }
            }
            Stage::Wait { bite, nibble } => {
                let (b, n) = (bite - dt, nibble - dt);
                if n <= 0.0 && n + dt > 0.0 && n < b {
                    ctx.audio
                        .play_at("sfx/nibble", at(self.bobber), Bus::EFFECTS);
                    if !self.nibbled {
                        self.nibbled = true;
                        call(
                            ctx,
                            Say::Guide,
                            "A nibble. Wait for the hard knock of a bite.",
                        );
                    }
                }
                if b <= 0.0 {
                    ctx.audio.play_at("sfx/bite", at(self.bobber), Bus::EFFECTS);
                    call(ctx, Say::Call, "Bite!");
                    ctx.rumble(hearken::rumble::Effect::bump(0.5));
                    let window = 0.7 * env.time * (1.0 + env.skill("fishing_skill"));
                    self.stage = Stage::Bite(window);
                } else {
                    let n = if n <= 0.0 && b > 2.0 && env.run.rng.chance(0.5) {
                        env.run.rng.range(0.6, b)
                    } else {
                        n
                    };
                    self.stage = Stage::Wait { bite: b, nibble: n };
                }
            }
            Stage::Bite(w) => {
                if w - dt <= 0.0 {
                    call(ctx, Say::Call, "Too slow. It spat the bait.");
                    self.stage = Stage::Aim;
                } else {
                    self.stage = Stage::Bite(w - dt);
                }
            }
            Stage::Fight => {
                if let Some(why) = self.fight(ctx, env, dt) {
                    self.lose(ctx, why);
                } else if self.line <= 3.0 {
                    self.land(ctx);
                }
            }
        }
        let done = if self.gnasher() {
            self.landed.iter().any(|f| f.0 == GNASHER.name)
        } else {
            self.landed.len() >= self.target
        };
        let out = self.clock >= self.limit && self.stage != Stage::Fight;
        if done || out {
            return Some(self.report(env));
        }
        None
    }

    fn status(&self, env: &Env) -> String {
        let stage = match self.stage {
            Stage::Aim | Stage::Load(_) => "Line in".to_string(),
            Stage::Wait { .. } => format!("Bobber out at {}", crate::words::metres(self.line)),
            Stage::Bite(_) => "Bite!".into(),
            Stage::Fight => format!(
                "Fighting, {} out, tension {} percent",
                crate::words::metres(self.line),
                (self.tension * 100.0).round()
            ),
        };
        format!(
            "{stage}. {} landed of {}. {:.0} seconds of light left. Hull {}.",
            self.landed.len(),
            self.target,
            (self.limit - self.clock).max(0.0),
            env.run.hull
        )
    }

    fn compass(&self, _env: &Env) -> String {
        self.compass_line()
    }

    fn advice(&self, _env: &Env) -> String {
        let target = self.schools.iter().enumerate().min_by(|a, b| {
            (a.1.taken as f32 * 15.0 + dist((0.0, 0.0), a.1.pos))
                .total_cmp(&(b.1.taken as f32 * 15.0 + dist((0.0, 0.0), b.1.pos)))
        });
        let ticks = |d: f32| (((d - 8.0) / 40.0 * 5.0).round() as i32).clamp(1, 5);
        match self.stage {
            Stage::Aim => {
                let Some((i, s)) = target else { return "Hold {Act} to load a cast.".into() };
                let what = if self.gnasher() { "The hole".to_string() } else { format!("School {}", i + 1) };
                let d = dist((0.0, 0.0), s.pos);
                let off = turn_to(self.aim.rem_euclid(360.0), helm::bearing((0.0, 0.0), s.pos));
                if off.abs() >= 8.0 {
                    format!(
                        "{what} is {} degrees {}. Hold {} to turn the rod onto it.",
                        off.abs().round(),
                        if off > 0.0 { "right" } else { "left" },
                        if off > 0.0 { "{Right}" } else { "{Left}" }
                    )
                } else {
                    let n = ticks(d);
                    format!(
                        "The rod is on {}, {}. Hold {{Act}}, count {} {}, and let go.",
                        what.to_lowercase(),
                        crate::words::metres(d),
                        n,
                        if n == 1 { "tick" } else { "ticks" }
                    )
                }
            }
            Stage::Load(p) => {
                let n = target.map_or(3, |(_, s)| ticks(dist((0.0, 0.0), s.pos)));
                let now = (p * 5.0).floor() as i32;
                if now >= n {
                    "Let go of {Act} now to throw.".into()
                } else {
                    format!("Keep holding {{Act}}: let go at tick {n}. You are at {now}.")
                }
            }
            Stage::Wait { .. } => {
                "Wait for the hard knock and the call of a bite, then press {Act}. Nibbles are light taps: let them go. {Act} now reels in to cast again.".into()
            }
            Stage::Bite(_) => "Press {Act} now to strike.".into(),
            Stage::Fight => {
                let run = self.fish.as_ref().and_then(|f| f.run);
                if self.strain > 0.0 || self.tension >= 0.85 {
                    "Near breaking: hold {Down} to give line until the creaking stops.".into()
                } else if run == Some(-1) {
                    "It runs left: hold {Right} to pull against it.".into()
                } else if run == Some(1) {
                    "It runs right: hold {Left} to pull against it.".into()
                } else if run == Some(0) {
                    "It runs deep: hold steady, and give line with {Down} if the line creaks.".into()
                } else if self.tension < 0.2 {
                    "The line is slack: hold {Up} to reel, or it shakes the hook.".into()
                } else {
                    format!(
                        "Good tension. Hold {{Up}} to reel it in, {} out. Let go when the line creaks.",
                        crate::words::metres(self.line)
                    )
                }
            }
        }
    }

    fn sonar(&mut self, ctx: &mut Ctx<Saltwake>, _env: &mut Env) {
        ctx.audio.play("sfx/ping", Bus::EFFECTS);
        let line = self.compass_line();
        answer(ctx, line);
    }

    fn use_item(&mut self, ctx: &mut Ctx<Saltwake>, env: &mut Env, item: Item) -> bool {
        if item == Item::Chum && !env.chum {
            env.chum = true;
            for s in &mut self.schools {
                s.pos = (s.pos.0 * 0.6, s.pos.1 * 0.6);
                s.taken = 0;
            }
            ctx.say("Chum over the side. The schools crowd in, hungry and careless.");
            return true;
        }
        false
    }

    fn end(&mut self, ctx: &mut Ctx<Saltwake>) {
        ctx.audio.stop(self.voice, 200);
        for s in &self.schools {
            ctx.audio.stop(s.sound, 300);
        }
    }

    fn draw(&self, _env: &Env, s: &mut Scene) {
        helm::backdrop(s);
        let v = View::around((0.0, 15.0), 50.0);
        for sc in &self.schools {
            v.dot(s, sc.pos, v.len(5.0), [60, 110, 140]);
        }
        let rod = ahead(self.aim);
        s.line(
            v.pt((0.0, 0.0)),
            v.pt((rod.0 * 6.0, rod.1 * 6.0)),
            3.0,
            helm::YOU,
        );
        if !matches!(self.stage, Stage::Aim | Stage::Load(_)) {
            let col = if self.tension > 0.85 {
                helm::RIVAL
            } else {
                helm::GOOD
            };
            s.line(
                v.pt((rod.0 * 6.0, rod.1 * 6.0)),
                v.pt(self.bobber),
                2.0,
                col,
            );
            v.dot(s, self.bobber, 6.0, helm::RIVAL);
        }
        if let Stage::Load(p) = self.stage {
            s.rect(20.0, 570.0, 300.0 * p, 12.0, helm::MARK);
        }
        if self.stage == Stage::Fight {
            s.rect(
                20.0,
                570.0,
                300.0 * self.tension.min(1.0),
                12.0,
                if self.tension > 0.85 {
                    helm::RIVAL
                } else {
                    helm::GOOD
                },
            );
        }
        v.boat(s, (0.0, 0.0), 0.0, helm::YOU);
    }
}

impl Fishing {
    fn compass_line(&self) -> String {
        let rod = self.aim.rem_euclid(360.0);
        let mut parts = vec![format!("The rod points {}", crate::words::compass(rod))];
        for (i, s) in self.schools.iter().enumerate() {
            let b = super::helm::bearing((0.0, 0.0), s.pos);
            let off = turn_to(rod, b);
            let side = if off.abs() < 8.0 {
                "straight down the rod".to_string()
            } else {
                format!(
                    "{} degrees {}",
                    off.abs().round(),
                    if off > 0.0 { "right" } else { "left" }
                )
            };
            let what = if self.gnasher() {
                "the hole".to_string()
            } else {
                format!("school {}", i + 1)
            };
            parts.push(format!(
                "{what}, {side}, {}",
                crate::words::metres(dist((0.0, 0.0), s.pos))
            ));
        }
        crate::words::sentences(&parts)
    }
}
