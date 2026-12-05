//! Storm crossing: run for the light through swells and reefs.
//!
//! Swells come in from the wind. Each one is called from where it comes,
//! and its crest rises from that side: turn to meet it bow-first and it
//! lifts you over; take it on the beam and it breaks over you. Space braces
//! for a moment, halving what a wave does. The foghorn is where you are
//! going. Rocks grind wherever they are.
//!
//! The same water serves the reef channel, the Waterspout, the Pale Ferry
//! (follow it through) and the Undertow (a whirlpool between you and two
//! lights).

use hearken::audio::Start;
use hearken::visuals::Scene;
use hearken::{Bus, Ctx, Sound};

use super::helm::{self, ahead, at, bearing, dist, turn_to, where_is, Helm, View, P};
use super::{answer, call, warn, Env, Play, Report};
use crate::run::{Boss, Contest, Elite, Item, Kind};
use crate::{Control, Saltwake, Say};

struct Rock {
    pos: P,
    sound: Sound,
    warned: bool,
}

struct Swell {
    /// The bearing it comes from.
    from: f32,
    /// Seconds until it reaches you.
    left: f32,
    size: f32,
}

/// Something that moves on the water and matters: the spout, the ferry.
struct Mover {
    pos: P,
    sound: Sound,
}

pub struct Storm {
    contest: Contest,
    helm: Helm,
    lights: Vec<P>,
    light: usize,
    horn: Sound,
    rocks: Vec<Rock>,
    wind: f32,
    swell: Option<Swell>,
    swell_in: f32,
    brace: f32,
    brace_cool: f32,
    met: u32,
    broadsides: u32,
    clock: f32,
    limit: f32,
    thunder_in: f32,
    flash: f32,
    rock_cool: f32,
    spout: Option<Mover>,
    ferry: Option<Mover>,
    ferry_path: Vec<P>,
    ferry_leg: usize,
    lost: f32,
    whirl: Option<Mover>,
    lantern: bool,
}

fn ferry_course(rng: &mut crate::rng::Rng) -> Vec<P> {
    let mut path = vec![(0.0, 18.0)];
    let mut x = 0.0;
    for i in 1..8 {
        x = (x + rng.range(-45.0, 45.0)).clamp(-70.0, 70.0);
        path.push((x, 30.0 + i as f32 * 45.0));
    }
    path
}

impl Storm {
    pub fn new(contest: Contest, env: &mut Env) -> Storm {
        let lantern = env.handling.lantern;
        let rng = &mut env.run.rng;
        let reef = contest == Contest::Plain(Kind::Reef);
        // Never straight ahead: the light has to be found and steered for.
        let side = if rng.chance(0.5) { -1.0 } else { 1.0 };
        let mut lights = vec![(
            side * rng.range(70.0, 150.0),
            if reef { 300.0 } else { 230.0 },
        )];
        if contest == Contest::Boss(Boss::Undertow) {
            lights = vec![
                (rng.range(60.0, 90.0), 200.0),
                (rng.range(-90.0, -60.0), 330.0),
            ];
        }
        let mut ferry_path = Vec::new();
        if contest == Contest::Boss(Boss::PaleFerry) {
            ferry_path = ferry_course(rng);
            lights = vec![*ferry_path.last().unwrap()];
        }
        let mut rocks = Vec::new();
        if reef {
            // A channel that wanders north, walled with rocks both sides.
            let mut x: f32 = 0.0;
            let mut y = 30.0;
            while y < 290.0 {
                let gap = 22.0 - env.difficulty * 3.0;
                for side in [-1.0, 1.0] {
                    rocks.push((x + side * gap, y));
                }
                x = (x + rng.range(-12.0, 12.0)).clamp(-50.0, 50.0);
                y += 22.0;
            }
            lights[0] = (x, 310.0);
        } else {
            let n = (6.0 * env.difficulty).round() as usize;
            let mut tries = 0;
            while rocks.len() < n && tries < 200 {
                tries += 1;
                let p = (rng.range(-90.0, 90.0), rng.range(40.0, 300.0));
                let near_path = ferry_path.iter().any(|&f| dist(f, p) < 30.0);
                if dist(p, (0.0, 0.0)) > 40.0
                    && lights.iter().all(|&l| dist(l, p) > 30.0)
                    && !near_path
                {
                    rocks.push(p);
                }
            }
        }
        let rocks = rocks
            .into_iter()
            .map(|pos| Rock {
                pos,
                sound: Sound::NONE,
                warned: false,
            })
            .collect();
        let wind = rng.range(0.0, 360.0);
        let spout = (contest == Contest::Elite(Elite::Waterspout)).then(|| Mover {
            pos: (rng.range(-40.0, 40.0), 120.0),
            sound: Sound::NONE,
        });
        let whirl = (contest == Contest::Boss(Boss::Undertow)).then_some(Mover {
            pos: (0.0, 150.0),
            sound: Sound::NONE,
        });
        let ferry = (!ferry_path.is_empty()).then(|| Mover {
            pos: ferry_path[0],
            sound: Sound::NONE,
        });
        Storm {
            contest,
            helm: Helm::new((0.0, 0.0), 0.0),
            lights,
            light: 0,
            horn: Sound::NONE,
            rocks,
            wind,
            swell: None,
            swell_in: 5.0,
            brace: 0.0,
            brace_cool: 0.0,
            met: 0,
            broadsides: 0,
            clock: 0.0,
            limit: if reef { 150.0 } else { 170.0 } + if whirl_is(contest) { 60.0 } else { 0.0 },
            thunder_in: 6.0,
            flash: 0.0,
            rock_cool: 0.0,
            spout,
            ferry,
            ferry_path,
            ferry_leg: 1,
            lost: 0.0,
            whirl,
            lantern,
        }
    }

    fn goal(&self) -> Option<P> {
        self.lights.get(self.light).copied()
    }

    fn goal_line(&self) -> String {
        if let Some(f) = &self.ferry {
            return format!(
                "The ferry, {}",
                where_is(self.helm.pos, self.helm.heading, f.pos)
            );
        }
        match self.goal() {
            Some(g) => format!(
                "The light, {}",
                where_is(self.helm.pos, self.helm.heading, g)
            ),
            None => "Safe water".into(),
        }
    }

    fn calls_dangers(&self, env: &Env) -> bool {
        self.lantern || env.flare > 0.0
    }

    fn new_swell(&mut self, ctx: &mut Ctx<Saltwake>, env: &mut Env) {
        let from = (self.wind + env.run.rng.range(-40.0, 40.0)).rem_euclid(360.0);
        let left = 2.6 * env.time;
        let size = env.run.sea.roughness().max(0.6) * env.run.rng.range(0.8, 1.3);
        let d = ahead(from);
        let p = (self.helm.pos.0 + d.0 * 30.0, self.helm.pos.1 + d.1 * 30.0);
        ctx.audio.play_at("sfx/crest", at(p), Bus::EFFECTS);
        let side = crate::words::clock(self.helm.heading, from);
        let big = if size > 1.2 { "Big swell" } else { "Swell" };
        call(ctx, Say::Call, format!("{big} {side}."));
        self.swell = Some(Swell { from, left, size });
    }

    fn swell_lands(&mut self, ctx: &mut Ctx<Saltwake>, env: &mut Env, s: Swell) {
        let window =
            env.handling.wave_angle + env.skill("wave_angle") + env.skill("storm_skill") * 30.0;
        let off = turn_to(self.helm.heading, s.from).abs();
        let braced = self.brace > 0.0;
        let soften = (1.0 - env.skill("storm_skill")).max(0.3) * if braced { 0.5 } else { 1.0 };
        if off <= window {
            self.met += 1;
            ctx.audio.play("sfx/crest", Bus::EFFECTS);
            ctx.rumble(hearken::rumble::Effect::bump(0.3));
            call(ctx, Say::Call, "Over the top.");
            return;
        }
        ctx.audio.play("sfx/breaker", Bus::EFFECTS);
        if off >= 180.0 - window * 0.6 {
            // Taken from astern: it shoves you on and slews you round.
            self.helm.heading = (self.helm.heading
                + if turn_to(self.helm.heading, s.from) > 0.0 {
                    -25.0
                } else {
                    25.0
                })
            .rem_euclid(360.0);
            if s.size > 1.0 {
                env.hit(ctx, s.size * soften);
            }
            warn(ctx, "Pooped from astern. She slews.");
            return;
        }
        self.broadsides += 1;
        let mut dmg = 2.0 * s.size * soften;
        if env.handling.broad_beam {
            dmg *= 0.5;
        }
        env.hit(ctx, dmg);
        if !braced {
            self.helm.knock(0.4);
            let push = ahead((s.from + 180.0).rem_euclid(360.0));
            self.helm.pos.0 += push.0 * 6.0;
            self.helm.pos.1 += push.1 * 6.0;
        }
        warn(
            ctx,
            if braced {
                "Broadside, but you were braced."
            } else {
                "Broadside! It breaks right over you."
            },
        );
    }

    fn loop_at(ctx: &mut Ctx<Saltwake>, key: &str, p: P, volume: f32) -> Sound {
        ctx.audio.start_at_with(
            key,
            Some(at(p)),
            Bus::EFFECTS,
            Start {
                looping: true,
                volume,
                ..Start::ONCE
            },
        )
    }

    fn finish(&self, env: &Env) -> Report {
        let headline = match self.contest {
            Contest::Boss(Boss::PaleFerry) => {
                "The ferry fades at the harbour mouth, and you are through."
            }
            Contest::Boss(Boss::Undertow) => {
                "The second light, and behind you the Undertow lets go."
            }
            Contest::Elite(Elite::Waterspout) => "Past the spout and into the lee of the light.",
            Contest::Plain(Kind::Reef) => "Out the far end of the channel, hull still yours.",
            _ => "Into the lee of the light.",
        };
        let clean = self.broadsides == 0;
        let mut r = Report::new(true, headline)
            .detail(format!(
                "{} taken bow on, {} on the beam.",
                crate::words::count(self.met as i64, "swell", "swells"),
                self.broadsides
            ))
            .renown(if clean { 3 } else { 2 })
            .stat("storms_survived", 1);
        r.salvage = (6.0 * env.difficulty).round() as i32 + self.met as i32;
        r
    }
}

fn whirl_is(c: Contest) -> bool {
    c == Contest::Boss(Boss::Undertow)
}

impl Play for Storm {
    fn title(&self) -> String {
        match self.contest {
            Contest::Elite(e) => e.name().into(),
            Contest::Boss(b) => b.title().into(),
            Contest::Plain(Kind::Reef) => "Reef channel".into(),
            _ => "Storm crossing".into(),
        }
    }

    fn intro(&self) -> String {
        let goal = match self.contest {
            Contest::Boss(Boss::PaleFerry) => {
                "The Pale Ferry knows the one way through. Follow its bell and keep close: lose it for long and you are lost with it."
            }
            Contest::Boss(Boss::Undertow) => {
                "The Undertow turns between you and safety. Its roar pulls you in; its heart breaks hulls. Reach the first light, then the second."
            }
            Contest::Elite(Elite::Waterspout) => {
                "A waterspout walks the water, hunting warmth. Hear its roar and keep clear of it on the way to the light."
            }
            Contest::Plain(Kind::Reef) => {
                "A channel through the reef, rocks grinding both sides. Follow the gap to the foghorn at the far end."
            }
            _ => "Make for the foghorn.",
        };
        format!(
            "{goal} Swells are called from where they come: turn to meet them bow-first. On the beam, they break over you. Press {{Act}} to brace just before one lands."
        )
    }

    fn controls(&self) -> String {
        "Hold {Left} and {Right} to steer, {Up} and {Down} for the throttle. {Act} braces.".into()
    }

    fn music(&self) -> &'static str {
        match self.contest {
            Contest::Boss(b) => b.music(),
            _ => "music/teeth_of_the_wind",
        }
    }

    fn bed(&self) -> &'static str {
        "amb/storm"
    }

    fn begin(&mut self, ctx: &mut Ctx<Saltwake>, _env: &mut Env) {
        self.helm.start(ctx);
        if let Some(g) = self.goal() {
            if self.ferry.is_none() {
                self.horn = Self::loop_at(ctx, "sfx/foghorn", g, 1.0);
            }
        }
        for r in &mut self.rocks {
            r.sound = Self::loop_at(ctx, "sfx/reef", r.pos, 0.8);
        }
        if let Some(m) = &mut self.spout {
            m.sound = Self::loop_at(ctx, "sfx/whirlpool", m.pos, 1.0);
        }
        if let Some(m) = &mut self.whirl {
            m.sound = Self::loop_at(ctx, "sfx/whirlpool", m.pos, 1.0);
        }
        if let Some(m) = &mut self.ferry {
            m.sound = Self::loop_at(ctx, "sfx/ghost_ferry", m.pos, 1.0);
        }
        let line = self.goal_line();
        call(
            ctx,
            Say::Guide,
            format!(
                "{line}. Wind from the {}.",
                crate::words::compass(self.wind)
            ),
        );
    }

    fn input(&mut self, ctx: &mut Ctx<Saltwake>, _env: &mut Env, action: Control) {
        if action != Control::Act {
            return;
        }
        if self.brace_cool > 0.0 {
            return;
        }
        self.brace = 0.9;
        self.brace_cool = 2.5;
        ctx.audio.play("sfx/lock", Bus::EFFECTS);
    }

    fn tick(&mut self, ctx: &mut Ctx<Saltwake>, env: &mut Env, dt: f32) -> Option<Report> {
        self.clock += dt;
        self.brace -= dt;
        self.brace_cool -= dt;
        self.rock_cool -= dt;
        self.flash -= dt;
        let me = self.helm.pos;
        // The whirlpool's pull, stronger the closer you are.
        self.helm.drift = (0.0, 0.0);
        if let Some(w) = &self.whirl {
            let d = dist(me, w.pos).max(1.0);
            let pull = 7.0 * env.difficulty.min(1.6) * (-d / 70.0).exp();
            self.helm.drift = ((w.pos.0 - me.0) / d * pull, (w.pos.1 - me.1) / d * pull);
            if d < 12.0 {
                env.hit(ctx, 3.0);
                warn(
                    ctx,
                    "The heart of the Undertow takes you round and spits you out.",
                );
                let out = ahead(env.run.rng.range(0.0, 360.0));
                self.helm.pos = (w.pos.0 + out.0 * 45.0, w.pos.1 + out.1 * 45.0);
                self.helm.knock(0.1);
            }
        }
        self.helm.controls(ctx, env, dt);
        self.helm.step(env, dt);
        self.helm.listen(ctx);
        let me = self.helm.pos;
        let h = self.helm.heading;

        // Swells.
        if let Some(s) = &mut self.swell {
            s.left -= dt;
            if s.left <= 0.0 {
                let s = self.swell.take().unwrap();
                self.swell_lands(ctx, env, s);
                self.swell_in = env.run.rng.range(3.5, 6.0) / env.difficulty.sqrt();
            }
        } else {
            self.swell_in -= dt;
            if self.swell_in <= 0.0 {
                self.new_swell(ctx, env);
            }
        }

        // Thunder, for the sky's sake.
        self.thunder_in -= dt;
        if self.thunder_in <= 0.0 {
            self.thunder_in = env.run.rng.range(8.0, 18.0);
            let d = ahead(env.run.rng.range(0.0, 360.0));
            ctx.audio.play_at(
                "sfx/thunder",
                at((me.0 + d.0 * 80.0, me.1 + d.1 * 80.0)),
                Bus::EFFECTS,
            );
            self.flash = 0.25;
        }

        // Rocks.
        let dangers = self.calls_dangers(env);
        for r in &mut self.rocks {
            let d = dist(me, r.pos);
            if d < 6.0 && self.rock_cool <= 0.0 {
                self.rock_cool = 1.5;
                ctx.audio.play_at("sfx/scrape", at(r.pos), Bus::EFFECTS);
                env.hit(ctx, 2.0);
                self.helm.knock(0.2);
                let away = ahead(bearing(r.pos, me));
                self.helm.pos.0 += away.0 * 4.0;
                self.helm.pos.1 += away.1 * 4.0;
                warn(ctx, "Rock!");
            } else if dangers
                && d < 25.0
                && !r.warned
                && turn_to(h, bearing(me, r.pos)).abs() < 60.0
            {
                r.warned = true;
                call(ctx, Say::Warn, format!("Rocks {}.", where_is(me, h, r.pos)));
            } else if d > 35.0 {
                r.warned = false;
            }
        }

        // The waterspout wanders towards you.
        if let Some(sp) = &mut self.spout {
            let towards = bearing(sp.pos, me) + env.run.rng.range(-50.0, 50.0);
            let step = ahead(towards);
            let speed = 4.2 * env.difficulty;
            sp.pos.0 += step.0 * speed * dt;
            sp.pos.1 += step.1 * speed * dt;
            ctx.audio.set_position(sp.sound, Some(at(sp.pos)));
            let d = dist(me, sp.pos);
            if d < 10.0 {
                env.hit(ctx, 3.0);
                warn(ctx, "The spout lifts the boat and drops it.");
                let away = ahead(bearing(sp.pos, me));
                sp.pos = (sp.pos.0 - away.0 * 50.0, sp.pos.1 - away.1 * 50.0);
                self.helm.knock(0.2);
            }
        }

        // The ferry leads; you follow.
        if let Some(f) = &mut self.ferry {
            let gap = dist(me, f.pos);
            if let Some(&target) = self.ferry_path.get(self.ferry_leg) {
                let d = dist(f.pos, target);
                // It keeps ahead of you, slowing when you fall behind, but it
                // never stops.
                let full = 6.0 + env.difficulty * 1.5;
                let speed = if gap > 25.0 {
                    2.5
                } else if gap > 15.0 {
                    full * 0.7
                } else {
                    full
                };
                if d < 2.0 {
                    self.ferry_leg += 1;
                } else {
                    let step = ahead(bearing(f.pos, target));
                    f.pos.0 += step.0 * speed * dt;
                    f.pos.1 += step.1 * speed * dt;
                }
                ctx.audio.set_position(f.sound, Some(at(f.pos)));
            }
            if gap > 35.0 {
                if self.lost == 0.0 {
                    warn(ctx, "You are losing the ferry.");
                }
                self.lost += dt;
                if self.lost > 9.0 * env.time {
                    return Some(
                        Report::new(false, "The ferry's bell fades into the rain, and the way through goes with it.")
                            .detail("You limp back the way you came."),
                    );
                }
            } else {
                self.lost = 0.0;
            }
            if self.ferry_leg >= self.ferry_path.len() {
                ctx.audio.play("sfx/finish", Bus::EFFECTS);
                return Some(self.finish(env));
            }
        }

        // The light.
        if self.ferry.is_none() {
            if let Some(g) = self.goal() {
                if dist(me, g) < 14.0 {
                    ctx.audio.play("sfx/finish", Bus::EFFECTS);
                    self.light += 1;
                    match self.goal() {
                        Some(next) => {
                            ctx.audio.set_position(self.horn, Some(at(next)));
                            call(
                                ctx,
                                Say::Call,
                                format!(
                                    "The first light. Now the second, {}.",
                                    where_is(me, h, next)
                                ),
                            );
                        }
                        None => return Some(self.finish(env)),
                    }
                }
            }
        }
        if self.clock > self.limit {
            return Some(
                Report::new(false, "The storm wears you down before you find the lee.")
                    .detail("You run before it until it lets you go."),
            );
        }
        None
    }

    fn status(&self, env: &Env) -> String {
        format!(
            "{}. {:.0} seconds left. {} swells met, {} on the beam. Hull {}, grit {}.",
            self.goal_line(),
            (self.limit - self.clock).max(0.0),
            self.met,
            self.broadsides,
            env.run.hull,
            env.run.grit
        )
    }

    fn compass(&self, _env: &Env) -> String {
        let mut s = format!("{} {}.", self.helm.line(), self.goal_line());
        if let Some(sw) = &self.swell {
            s.push_str(&format!(
                " Swell coming {}.",
                crate::words::clock(self.helm.heading, sw.from)
            ));
        }
        s
    }

    fn advice(&self, _env: &Env) -> String {
        if let Some(sw) = &self.swell {
            let turn = turn_to(self.helm.heading, sw.from);
            let way = if turn.abs() < 25.0 {
                "Your bow is on it.".to_string()
            } else {
                format!(
                    "Hold {} to put your bow on it.",
                    if turn < 0.0 { "{Left}" } else { "{Right}" }
                )
            };
            return format!(
                "A swell is coming {}, landing in {:.0} seconds. {way} Press {{Act}} to brace just before it lands.",
                crate::words::clock(self.helm.heading, sw.from),
                sw.left.max(1.0)
            );
        }
        if let Some(sp) = &self.spout {
            if dist(self.helm.pos, sp.pos) < 40.0 {
                return format!(
                    "The waterspout is {}. Steer away from its roar, then come back to the light.",
                    where_is(self.helm.pos, self.helm.heading, sp.pos)
                );
            }
        }
        if let Some(f) = &self.ferry {
            return helm::steer_to(&self.helm, f.pos, "the ferry") + " Keep close to its bell.";
        }
        match self.goal() {
            Some(g) => {
                let name = if self.contest == Contest::Plain(Kind::Reef) {
                    "the foghorn"
                } else {
                    "the light"
                };
                helm::steer_to(&self.helm, g, name) + " Swells are called as they come."
            }
            None => "Safe water.".into(),
        }
    }

    fn sonar(&mut self, ctx: &mut Ctx<Saltwake>, _env: &mut Env) {
        let me = self.helm.pos;
        let h = self.helm.heading;
        let mut parts = vec![self.goal_line()];
        let mut near: Vec<&Rock> = self
            .rocks
            .iter()
            .filter(|r| dist(me, r.pos) < 60.0)
            .collect();
        near.sort_by(|a, b| dist(me, a.pos).total_cmp(&dist(me, b.pos)));
        for r in near.iter().take(3) {
            parts.push(format!("rocks {}", where_is(me, h, r.pos)));
        }
        if let Some(s) = &self.spout {
            parts.push(format!("the spout {}", where_is(me, h, s.pos)));
        }
        if let Some(w) = &self.whirl {
            parts.push(format!("the Undertow {}", where_is(me, h, w.pos)));
        }
        parts.push(format!(
            "wind from the {}",
            crate::words::compass(self.wind)
        ));
        answer(ctx, crate::words::sentences(&parts));
    }

    fn use_item(&mut self, ctx: &mut Ctx<Saltwake>, env: &mut Env, item: Item) -> bool {
        match item {
            Item::Flare => {
                env.flare = 45.0;
                for r in &mut self.rocks {
                    r.warned = false;
                }
                ctx.say("The flare hangs red over the water. Rocks ahead are called for the next 45 seconds.");
                true
            }
            Item::Fuel => {
                self.helm.boost = 4.0;
                ctx.audio.play("sfx/boost", Bus::EFFECTS);
                ctx.say("Race fuel. The engine roars through the next four seconds.");
                true
            }
            _ => false,
        }
    }

    fn end(&mut self, ctx: &mut Ctx<Saltwake>) {
        self.helm.stop(ctx);
        ctx.audio.stop(self.horn, 300);
        for r in &self.rocks {
            ctx.audio.stop(r.sound, 300);
        }
        for m in [&self.spout, &self.whirl, &self.ferry]
            .into_iter()
            .flatten()
        {
            ctx.audio.stop(m.sound, 300);
        }
    }

    fn draw(&self, _env: &Env, s: &mut Scene) {
        if self.flash > 0.0 {
            s.rect(0.0, 0.0, 1000.0, 600.0, [200, 210, 230]);
        } else {
            s.rect(0.0, 0.0, 1000.0, 600.0, [14, 30, 44]);
        }
        let v = View::around(self.helm.pos, 80.0);
        for r in &self.rocks {
            v.dot(s, r.pos, v.len(4.0).max(6.0), helm::ROCK);
        }
        for (i, &l) in self.lights.iter().enumerate() {
            if i >= self.light {
                v.dot(s, l, 10.0, helm::MARK);
                v.tag(s, l, "light", helm::MARK);
            }
        }
        if let Some(m) = &self.spout {
            v.dot(s, m.pos, v.len(10.0), [200, 200, 220]);
        }
        if let Some(m) = &self.whirl {
            v.dot(s, m.pos, v.len(40.0), [10, 18, 30]);
            v.dot(s, m.pos, v.len(12.0), helm::RIVAL);
        }
        if let Some(m) = &self.ferry {
            v.dot(s, m.pos, 12.0, [220, 230, 240]);
            v.tag(s, m.pos, "ferry", [220, 230, 240]);
        }
        if let Some(sw) = &self.swell {
            let d = ahead(sw.from);
            let c = self.helm.pos;
            let reach = 30.0 * (sw.left / 2.6).clamp(0.0, 1.0) + 6.0;
            let mid = (c.0 + d.0 * reach, c.1 + d.1 * reach);
            let side = ahead(sw.from + 90.0);
            let a = (mid.0 + side.0 * 20.0, mid.1 + side.1 * 20.0);
            let b = (mid.0 - side.0 * 20.0, mid.1 - side.1 * 20.0);
            s.line(v.pt(a), v.pt(b), 5.0, [230, 240, 250]);
        }
        v.boat(s, self.helm.pos, self.helm.heading, helm::YOU);
    }
}
