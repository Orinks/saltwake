//! Jet ski slalom: gates of paired buoys down a course, against the clock.
//!
//! The next gate rings a bright bell from its middle; pass between its two
//! buoys. A missed gate costs three seconds. Wakes cross the course: hit
//! one and press {Act} as you crest it to jump for trick points.

use hearken::audio::Start;
use hearken::visuals::Scene;
use hearken::{Bus, Ctx, Sound};

use super::helm::{self, at, dist, where_is, Helm, View, P};
use super::{answer, call, warn, Env, Play, Report};
use crate::run::{Contest, Elite, Item};
use crate::{Control, Saltwake, Say};

struct Gate {
    centre: P,
    width: f32,
    passed: Option<bool>,
}

struct Ramp {
    pos: P,
    sound: Sound,
    used: bool,
}

pub struct Slalom {
    contest: Contest,
    gates: Vec<Gate>,
    ramps: Vec<Ramp>,
    next: usize,
    helm: Helm,
    bell: Sound,
    clock: f32,
    penalty: f32,
    par: f32,
    misses: u32,
    tricks: u32,
    trick_points: f32,
    /// Seconds in the air.
    air: f32,
    /// Seconds the crest of a ramp can still be jumped.
    crest: f32,
    current: f32,
    current_phase: f32,
    boost_in: f32,
    free_miss: bool,
}

impl Slalom {
    pub fn new(contest: Contest, env: &mut Env) -> Slalom {
        let width =
            (8.0 - env.difficulty * 1.2 + env.run.modifier("slalom_skill") * 8.0).clamp(4.5, 10.0);
        let rng = &mut env.run.rng;
        let n = match contest {
            Contest::Plain(_) => 10,
            _ => 14,
        };
        let crosscurrent = contest == Contest::Elite(Elite::Crosscurrent);
        let mut gates = Vec::new();
        let mut y = 35.0;
        let mut side = if rng.chance(0.5) { 1.0 } else { -1.0 };
        for _ in 0..n {
            let x = side * rng.range(6.0, 12.0 + 4.0 * env.difficulty);
            gates.push(Gate {
                centre: (x, y),
                width,
                passed: None,
            });
            side = -side;
            y += rng.range(30.0, 40.0);
        }
        let mut ramps = Vec::new();
        for i in 1..gates.len() {
            if rng.chance(0.4) {
                let a = gates[i - 1].centre;
                let b = gates[i].centre;
                ramps.push(Ramp {
                    pos: ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0),
                    sound: Sound::NONE,
                    used: false,
                });
            }
        }
        let length: f32 = gates
            .windows(2)
            .map(|w| dist(w[0].centre, w[1].centre))
            .sum::<f32>()
            + 35.0;
        let speed = env.handling.top_speed * 0.72 / env.difficulty.sqrt();
        let par = (length / speed + n as f32 * 0.6) * env.time.sqrt();
        Slalom {
            contest,
            gates,
            ramps,
            next: 0,
            helm: Helm::new((0.0, 0.0), 0.0),
            bell: Sound::NONE,
            clock: 0.0,
            penalty: 0.0,
            par,
            misses: 0,
            tricks: 0,
            trick_points: 0.0,
            air: 0.0,
            crest: 0.0,
            current: if crosscurrent {
                3.6
            } else {
                env.run.sea.roughness() * 0.8
            },
            current_phase: 0.0,
            boost_in: 0.0,
            free_miss: env.run.has_tag("free_miss"),
        }
    }

    fn time(&self) -> f32 {
        self.clock + self.penalty
    }

    fn ring_next(&mut self, ctx: &mut Ctx<Saltwake>) {
        match self.gates.get(self.next) {
            Some(g) => ctx.audio.set_position(self.bell, Some(at(g.centre))),
            None => ctx.audio.stop(self.bell, 200),
        }
    }

    fn gate_side(&self) -> String {
        let g = &self.gates[self.next];
        where_is(self.helm.pos, self.helm.heading, g.centre)
    }
}

impl Play for Slalom {
    fn title(&self) -> String {
        match self.contest {
            Contest::Elite(e) => e.name().into(),
            _ => "Jet ski slalom".into(),
        }
    }

    fn intro(&self) -> String {
        let extra = if self.contest == Contest::Elite(Elite::Crosscurrent) {
            " A crosscurrent sets across the whole course, and it shifts. Lean into it."
        } else {
            ""
        };
        format!(
            "{} gates. The next one rings from its middle: pass between its buoys. A miss costs three seconds. Beat {:.0} seconds. Wakes cross the course; press {{Act}} as you crest one to jump for trick points.{extra}",
            self.gates.len(),
            self.par
        )
    }

    fn controls(&self) -> String {
        "Hold {Left} and {Right} to steer, {Up} and {Down} for the throttle. {Act} jumps a wake, or burns a grit for speed on flat water.".into()
    }

    fn music(&self) -> &'static str {
        "music/buoy_dance"
    }

    fn begin(&mut self, ctx: &mut Ctx<Saltwake>, _env: &mut Env) {
        self.helm.start(ctx);
        self.bell = ctx.audio.start_at_with(
            "sfx/gate_bell",
            Some(at(self.gates[0].centre)),
            Bus::EFFECTS,
            Start {
                looping: true,
                ..Start::ONCE
            },
        );
        for r in &mut self.ramps {
            r.sound = ctx.audio.start_at_with(
                "sfx/ramp",
                Some(at(r.pos)),
                Bus::EFFECTS,
                Start {
                    looping: true,
                    volume: 0.7,
                    ..Start::ONCE
                },
            );
        }
        let w = self.gate_side();
        call(ctx, Say::Guide, format!("Gate 1 is {w}."));
    }

    fn input(&mut self, ctx: &mut Ctx<Saltwake>, env: &mut Env, action: Control) {
        if action != Control::Act {
            return;
        }
        if self.air > 0.0 {
            return;
        }
        if self.crest > 0.0 {
            self.crest = 0.0;
            self.air = 1.1;
            self.tricks += 1;
            let pts = 10.0 * env.handling.jump * (1.0 + env.skill("slalom_skill"));
            self.trick_points += pts;
            ctx.audio.play("sfx/jump", Bus::EFFECTS);
            ctx.rumble(hearken::rumble::Effect::bump(0.4));
            call(ctx, Say::Call, format!("Air! {} points.", pts.round()));
            return;
        }
        if self.boost_in > 0.0 {
            return;
        }
        if env.free_boosts > 0 {
            env.free_boosts -= 1;
        } else if env.run.grit > 0 {
            env.run.spend_grit(1);
        } else {
            answer(ctx, "No grit left to burn.");
            return;
        }
        self.helm.boost = 2.0;
        self.boost_in = 4.0;
        ctx.audio.play("sfx/boost", Bus::EFFECTS);
    }

    fn tick(&mut self, ctx: &mut Ctx<Saltwake>, env: &mut Env, dt: f32) -> Option<Report> {
        self.clock += dt;
        self.boost_in -= dt;
        self.current_phase += dt * 0.25;
        let resist = 1.0 - env.skill("current_resist").clamp(0.0, 0.8);
        let set = self.current
            * resist
            * (self.current_phase.sin() * 0.6 + 0.4 * (self.current_phase * 2.3).cos());
        self.helm.drift = (set, 0.0);
        if self.air > 0.0 {
            self.air -= dt;
            let (r, t) = (self.helm.rudder, self.helm.throttle);
            self.helm.step(env, dt);
            self.helm.rudder = r;
            self.helm.throttle = t;
            if self.air <= 0.0 {
                ctx.audio.play("sfx/land", Bus::EFFECTS);
            }
        } else {
            self.helm.controls(ctx, env, dt);
            self.helm.step(env, dt);
        }
        self.helm.listen(ctx);
        self.crest -= dt;
        let me = self.helm.pos;
        for r in &mut self.ramps {
            if !r.used && dist(me, r.pos) < 4.0 {
                r.used = true;
                self.crest = 0.45 * env.time;
                ctx.audio.stop(r.sound, 800);
                ctx.audio.play("sfx/crest", Bus::EFFECTS);
                call(ctx, Say::Call, "Crest!");
            }
        }
        // The next gate: crossing its line is a pass or a miss.
        if let Some(g) = self.gates.get_mut(self.next) {
            if me.1 >= g.centre.1 {
                let inside = (me.0 - g.centre.0).abs() <= g.width / 2.0;
                g.passed = Some(inside);
                if inside {
                    ctx.audio.play_at("sfx/gate", at(g.centre), Bus::EFFECTS);
                    call(ctx, Say::Call, format!("Gate {}.", self.next + 1));
                } else if self.free_miss {
                    self.free_miss = false;
                    env.run.use_tag("free_miss");
                    ctx.audio.play("sfx/splash", Bus::EFFECTS);
                    call(ctx, Say::Call, "Missed, but Otter's Grace forgives it.");
                } else {
                    self.misses += 1;
                    self.penalty += 3.0;
                    ctx.audio.play("sfx/splash", Bus::EFFECTS);
                    warn(
                        ctx,
                        format!("Missed gate {}. Three seconds.", self.next + 1),
                    );
                }
                self.next += 1;
                self.ring_next(ctx);
                if self.next < self.gates.len() {
                    let w = self.gate_side();
                    call(ctx, Say::Guide, format!("Next, {w}."));
                }
            }
        }
        if self.next >= self.gates.len() {
            ctx.audio.play("sfx/finish", Bus::EFFECTS);
            let t = self.time();
            let tenths = (t * 10.0).round() as i64;
            let tricks = if self.tricks > 0 {
                format!(
                    " {} jumps for {} points.",
                    self.tricks,
                    self.trick_points.round()
                )
            } else {
                String::new()
            };
            let clean = self.misses == 0;
            if t <= self.par {
                let mut r = Report::new(
                    true,
                    format!(
                        "Through in {t:.1} seconds, under the {:.0} to beat.",
                        self.par
                    ),
                )
                .detail(format!(
                    "{}{tricks}",
                    if clean { "Clean, every gate." } else { "" }
                ))
                .renown(if clean { 3 } else { 2 })
                .stat("slaloms_cleared", 1)
                .best("best_slalom", tenths, true);
                r.salvage = (8.0 * env.difficulty + self.trick_points / 5.0).round() as i32;
                return Some(r);
            }
            let mut r = Report::new(
                false,
                format!("{t:.1} seconds, over the {:.0} to beat.", self.par),
            )
            .detail(tricks);
            r.salvage = (self.trick_points / 10.0).round() as i32;
            return Some(r);
        }
        if self.time() > self.par * 1.8 {
            return Some(Report::new(
                false,
                "The course boat waves you in. The clock ran out of patience.",
            ));
        }
        // Wandered far off the course.
        if let Some(g) = self.gates.get(self.next) {
            if dist(me, g.centre) > 120.0 {
                warn(
                    ctx,
                    format!(
                        "Off the course. Gate {} is {}.",
                        self.next + 1,
                        self.gate_side()
                    ),
                );
                self.helm.pos = (g.centre.0, g.centre.1 - 30.0);
                self.helm.heading = 0.0;
                self.penalty += 5.0;
            }
        }
        None
    }

    fn status(&self, env: &Env) -> String {
        format!(
            "Gate {} of {}. {:.0} seconds, {:.0} to beat. {} missed. {} trick points. Hull {}, grit {}.",
            (self.next + 1).min(self.gates.len()),
            self.gates.len(),
            self.time(),
            self.par,
            self.misses,
            self.trick_points.round(),
            env.run.hull,
            env.run.grit
        )
    }

    fn compass(&self, _env: &Env) -> String {
        match self.gates.get(self.next) {
            Some(_) => format!(
                "{} Gate {} is {}.",
                self.helm.line(),
                self.next + 1,
                self.gate_side()
            ),
            None => self.helm.line(),
        }
    }

    fn advice(&self, env: &Env) -> String {
        if self.crest > 0.0 {
            return "On a wake crest: {Act} jumps now.".into();
        }
        let Some(g) = self.gates.get(self.next) else {
            return "Through the last gate.".into();
        };
        let mut s = helm::steer_to(&self.helm, g.centre, &format!("gate {}", self.next + 1));
        s.push_str(" Pass between its buoys, where the bell rings.");
        if self.time() > self.par * 0.8 && env.run.grit > 0 {
            s.push_str(" The clock is close: {Act} on flat water burns a grit for speed.");
        }
        s
    }

    fn sonar(&mut self, ctx: &mut Ctx<Saltwake>, _env: &mut Env) {
        let me = self.helm.pos;
        let h = self.helm.heading;
        let mut parts = Vec::new();
        if let Some(g) = self.gates.get(self.next) {
            parts.push(format!(
                "Gate {}, {}",
                self.next + 1,
                where_is(me, h, g.centre)
            ));
        }
        if let Some(g) = self.gates.get(self.next + 1) {
            parts.push(format!(
                "then gate {}, {}",
                self.next + 2,
                where_is(me, h, g.centre)
            ));
        }
        if let Some(r) = self
            .ramps
            .iter()
            .filter(|r| !r.used)
            .min_by(|a, b| dist(me, a.pos).total_cmp(&dist(me, b.pos)))
        {
            parts.push(format!("a wake {}", where_is(me, h, r.pos)));
        }
        answer(ctx, crate::words::sentences(&parts));
    }

    fn use_item(&mut self, ctx: &mut Ctx<Saltwake>, env: &mut Env, item: Item) -> bool {
        if item == Item::Fuel {
            env.free_boosts += 3;
            ctx.say("Race fuel in the tank. Three boosts burn no grit.");
            return true;
        }
        false
    }

    fn end(&mut self, ctx: &mut Ctx<Saltwake>) {
        self.helm.stop(ctx);
        ctx.audio.stop(self.bell, 200);
        for r in &self.ramps {
            ctx.audio.stop(r.sound, 200);
        }
    }

    fn draw(&self, _env: &Env, s: &mut Scene) {
        helm::backdrop(s);
        let v = View::around(self.helm.pos, 70.0);
        for (i, g) in self.gates.iter().enumerate() {
            let c = match g.passed {
                Some(true) => helm::GOOD,
                Some(false) => helm::RIVAL,
                None if i == self.next => helm::MARK,
                None => [140, 120, 70],
            };
            v.dot(s, (g.centre.0 - g.width / 2.0, g.centre.1), 6.0, c);
            v.dot(s, (g.centre.0 + g.width / 2.0, g.centre.1), 6.0, c);
        }
        for r in self.ramps.iter().filter(|r| !r.used) {
            let a = v.pt((r.pos.0 - 5.0, r.pos.1));
            let b = v.pt((r.pos.0 + 5.0, r.pos.1));
            s.line(a, b, 5.0, helm::GOOD);
        }
        v.boat(s, self.helm.pos, self.helm.heading, helm::YOU);
    }
}
