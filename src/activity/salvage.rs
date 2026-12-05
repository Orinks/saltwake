//! Salvage: crates adrift, and every one of them sinking.
//!
//! Each crate knocks against the swell where it floats. Pass over one at a
//! crawl to take it aboard. They settle lower as they fill, knocking duller,
//! and then they are gone. A dredger's winch takes them at any speed.

use hearken::audio::Start;
use hearken::visuals::Scene;
use hearken::{Bus, Ctx, Sound};

use super::helm::{self, ahead, at, dist, where_is, Helm, View, P};
use super::{answer, call, warn, Env, Play, Report};
use crate::run::{Contest, Item};
use crate::{Control, Saltwake, Say};

struct Crate {
    pos: P,
    drift: P,
    value: i32,
    /// Seconds until it sinks.
    float: f32,
    float_max: f32,
    sound: Sound,
    state: Fate,
    warned: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Fate {
    Afloat,
    Hauled,
    Sunk,
}

pub struct Salvage {
    contest: Contest,
    helm: Helm,
    crates: Vec<Crate>,
    reach: f32,
    pace: f32,
    clock: f32,
}

impl Salvage {
    pub fn new(contest: Contest, env: &mut Env) -> Salvage {
        let winch = env.handling.winch;
        let rng = &mut env.run.rng;
        let n = rng.int(5, 7) as usize;
        let crates = (0..n)
            .map(|_| {
                let d = ahead(rng.range(-100.0, 100.0));
                let r = rng.range(30.0, 130.0);
                let float = rng.range(45.0, 85.0) / env.difficulty.sqrt();
                let dd = ahead(rng.range(0.0, 360.0));
                let sp = rng.range(0.3, 1.2);
                Crate {
                    pos: (d.0 * r, d.1 * r),
                    drift: (dd.0 * sp, dd.1 * sp),
                    value: rng.int(3, 6),
                    float,
                    float_max: float,
                    sound: Sound::NONE,
                    state: Fate::Afloat,
                    warned: false,
                }
            })
            .collect();
        Salvage {
            contest,
            helm: Helm::new((0.0, 0.0), 0.0),
            crates,
            reach: if winch { 9.0 } else { 5.0 },
            pace: if winch { f32::MAX } else { 3.5 },
            clock: 0.0,
        }
    }

    fn count(&self, f: Fate) -> usize {
        self.crates.iter().filter(|c| c.state == f).count()
    }

    fn nearest(&self) -> Option<&Crate> {
        let me = self.helm.pos;
        self.crates
            .iter()
            .filter(|c| c.state == Fate::Afloat)
            .min_by(|a, b| dist(me, a.pos).total_cmp(&dist(me, b.pos)))
    }

    fn report(&self) -> Report {
        let got = self.count(Fate::Hauled);
        let n = self.crates.len();
        let value: i32 = self
            .crates
            .iter()
            .filter(|c| c.state == Fate::Hauled)
            .map(|c| c.value)
            .sum();
        let ok = got * 2 >= n;
        let mut r = Report::new(ok, format!("{got} of {n} crates aboard."));
        if got > 0 {
            r = r.stat("caches_hauled", got as i32);
        }
        if ok {
            r = r.renown(if got == n { 2 } else { 1 });
        }
        r.salvage = value;
        r
    }
}

impl Play for Salvage {
    fn title(&self) -> String {
        let _ = self.contest;
        "Salvage".into()
    }

    fn intro(&self) -> String {
        format!(
            "{} crates adrift from a lost deck cargo, each knocking where it floats. Pass over one {} to take it aboard. They fill and sink, knocking duller as they go. Bring in at least half.",
            self.crates.len(),
            if self.pace == f32::MAX { "at any speed: the winch does the rest" } else { "at a crawl" }
        )
    }

    fn controls(&self) -> String {
        "Hold {Left} and {Right} to steer, {Up} and {Down} for the throttle. {Act} bursts a grit for speed.".into()
    }

    fn music(&self) -> &'static str {
        "music/driftwood"
    }

    fn begin(&mut self, ctx: &mut Ctx<Saltwake>, _env: &mut Env) {
        self.helm.start(ctx);
        for c in &mut self.crates {
            c.sound = ctx.audio.start_at_with(
                "sfx/crate",
                Some(at(c.pos)),
                Bus::EFFECTS,
                Start {
                    looping: true,
                    volume: 0.9,
                    ..Start::ONCE
                },
            );
        }
        if let Some(c) = self.nearest() {
            let w = where_is(self.helm.pos, self.helm.heading, c.pos);
            call(ctx, Say::Guide, format!("Nearest crate, {w}."));
        }
    }

    fn input(&mut self, ctx: &mut Ctx<Saltwake>, env: &mut Env, action: Control) {
        if action != Control::Act || self.helm.boost > 0.0 {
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
        self.helm.boost = 2.5;
        ctx.audio.play("sfx/boost", Bus::EFFECTS);
    }

    fn tick(&mut self, ctx: &mut Ctx<Saltwake>, env: &mut Env, dt: f32) -> Option<Report> {
        self.clock += dt;
        self.helm.controls(ctx, env, dt);
        self.helm.step(env, dt);
        self.helm.listen(ctx);
        let me = self.helm.pos;
        let h = self.helm.heading;
        let slow = self.helm.speed < self.pace;
        let mut taken = None;
        for c in self.crates.iter_mut().filter(|c| c.state == Fate::Afloat) {
            c.pos.0 += c.drift.0 * dt;
            c.pos.1 += c.drift.1 * dt;
            c.float -= dt;
            let left = (c.float / c.float_max).clamp(0.0, 1.0);
            ctx.audio.set_position(c.sound, Some(at(c.pos)));
            ctx.audio.set_volume(c.sound, 0.3 + 0.6 * left);
            let d = dist(me, c.pos);
            if d < self.reach {
                if slow {
                    c.state = Fate::Hauled;
                    ctx.audio.stop(c.sound, 100);
                    ctx.audio.play("sfx/haul", Bus::EFFECTS);
                    taken = Some(c.value);
                    continue;
                } else if !c.warned {
                    c.warned = true;
                    call(ctx, Say::Call, "Too fast to grab it. Throttle down.");
                }
            }
            if d > self.reach * 2.0 {
                c.warned = false;
            }
            if c.float <= 0.0 {
                c.state = Fate::Sunk;
                ctx.audio.stop(c.sound, 600);
                ctx.audio.play_at("sfx/bubbles", at(c.pos), Bus::EFFECTS);
                warn(
                    ctx,
                    format!("A crate goes down, {}.", where_is(me, h, c.pos)),
                );
            }
        }
        if let Some(v) = taken {
            let next = match self.nearest() {
                Some(c) => format!(" Next, {}.", where_is(me, h, c.pos)),
                None => String::new(),
            };
            call(ctx, Say::Call, format!("Crate aboard, worth {v}.{next}"));
        }
        if self.count(Fate::Afloat) == 0 {
            return Some(self.report());
        }
        None
    }

    fn status(&self, env: &Env) -> String {
        format!(
            "{} crates aboard, {} afloat, {} sunk. Hull {}, grit {}.",
            self.count(Fate::Hauled),
            self.count(Fate::Afloat),
            self.count(Fate::Sunk),
            env.run.hull,
            env.run.grit
        )
    }

    fn compass(&self, _env: &Env) -> String {
        let mut s = self.helm.line();
        if let Some(c) = self.nearest() {
            s.push_str(&format!(
                " Nearest crate, {}.",
                where_is(self.helm.pos, self.helm.heading, c.pos)
            ));
        }
        s
    }

    fn advice(&self, _env: &Env) -> String {
        let Some(c) = self.nearest() else {
            return "Nothing left afloat.".into();
        };
        let d = dist(self.helm.pos, c.pos);
        let mut s = helm::steer_to(&self.helm, c.pos, "the nearest crate");
        if self.pace < f32::MAX && d < 25.0 && self.helm.speed >= self.pace {
            s.push_str(" Hold {Down} to slow to a crawl, or you will pass it by.");
        }
        s
    }

    fn sonar(&mut self, ctx: &mut Ctx<Saltwake>, _env: &mut Env) {
        let me = self.helm.pos;
        let h = self.helm.heading;
        let mut afloat: Vec<&Crate> = self
            .crates
            .iter()
            .filter(|c| c.state == Fate::Afloat)
            .collect();
        afloat.sort_by(|a, b| dist(me, a.pos).total_cmp(&dist(me, b.pos)));
        let parts: Vec<String> = afloat
            .iter()
            .map(|c| {
                let low = if c.float < 15.0 { ", nearly under" } else { "" };
                format!("a crate {}{low}", where_is(me, h, c.pos))
            })
            .collect();
        answer(ctx, crate::words::sentences(&parts));
    }

    fn use_item(&mut self, ctx: &mut Ctx<Saltwake>, env: &mut Env, item: Item) -> bool {
        if item == Item::Fuel {
            env.free_boosts += 3;
            ctx.say("Race fuel in the tank. Three bursts burn no grit.");
            return true;
        }
        false
    }

    fn end(&mut self, ctx: &mut Ctx<Saltwake>) {
        self.helm.stop(ctx);
        for c in &self.crates {
            ctx.audio.stop(c.sound, 200);
        }
    }

    fn abandon(&mut self, _env: &mut Env) -> Report {
        let mut r = self.report();
        r.success = false;
        r
    }

    fn draw(&self, _env: &Env, s: &mut Scene) {
        helm::backdrop(s);
        let v = View::around(self.helm.pos, 80.0);
        for c in self.crates.iter().filter(|c| c.state == Fate::Afloat) {
            let low = c.float / c.float_max;
            let col = if low < 0.25 { helm::RIVAL } else { helm::MARK };
            let (x, y) = v.pt(c.pos);
            s.rect(x - 7.0, y - 7.0, 14.0, 14.0, col);
        }
        v.boat(s, self.helm.pos, self.helm.heading, helm::YOU);
    }
}
