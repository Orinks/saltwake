//! Boat racing: a buoy circuit against rival boats.
//!
//! The next mark rings its bell; the one after rings softer, so you can
//! hear the line through it. Steer with Left and Right, work the throttle
//! with Up and Down, and round each mark close. Space burns grit for a
//! burst of speed. Rivals race the same marks and will bump you if you
//! share their water.

use hearken::audio::Start;
use hearken::visuals::Scene;
use hearken::{Bus, Ctx, Sound};

use super::helm::{self, ahead, at, bearing, dist, turn_to, where_is, Helm, View, P};
use super::{answer, call, warn, Env, Play, Report};
use crate::run::{Boss, Contest, Elite, Item};
use crate::{Control, Saltwake, Say};

const ROUND: f32 = 13.0;

struct Rival {
    name: &'static str,
    pos: P,
    heading: f32,
    speed: f32,
    top: f32,
    next: usize,
    lap: u32,
    finished: Option<u32>,
    sound: Sound,
    /// Seconds of a wide line after a mistake.
    wobble: f32,
    /// Seconds until a rival may boost again.
    boost_in: f32,
    boost: f32,
}

pub struct Race {
    contest: Contest,
    marks: Vec<P>,
    bells: Vec<Sound>,
    laps: u32,
    helm: Helm,
    next: usize,
    lap: u32,
    rivals: Vec<Rival>,
    finishers: u32,
    clock: f32,
    bump_in: f32,
    boost_in: f32,
    guide_in: f32,
    called_near: bool,
    called_close: bool,
    place: usize,
    drafting: bool,
    gust: P,
    fog: bool,
    limit: f32,
    /// The first rival home, and when.
    winner: Option<(&'static str, f32)>,
}

fn rival_names(contest: Contest) -> Vec<&'static str> {
    match contest {
        Contest::Elite(Elite::CassMatch) => vec!["Cass"],
        Contest::Elite(Elite::FogRegatta) => {
            vec!["the grey launch", "the twin-engine", "the old trawler"]
        }
        Contest::Boss(Boss::Regatta) => {
            vec!["the champion", "Marlowe", "the Pike sisters", "Dunne"]
        }
        _ => vec!["the red boat", "the blue boat", "the green boat"],
    }
}

impl Race {
    pub fn new(contest: Contest, env: &mut Env) -> Race {
        let rng = &mut env.run.rng;
        let n = match contest {
            Contest::Plain(_) => 4,
            _ => 5,
        };
        let radius = 55.0 + 10.0 * env.difficulty;
        let centre: P = (0.0, radius);
        let mut marks = Vec::new();
        for k in 1..n {
            let a = (180.0 + k as f32 * 360.0 / n as f32 + rng.range(-12.0, 12.0)).to_radians();
            let r = radius * rng.range(0.8, 1.2);
            marks.push((centre.0 + r * a.sin(), centre.1 + r * a.cos()));
        }
        // The last mark of every lap is the start buoy itself.
        marks.push((0.0, 0.0));
        let laps = match contest {
            Contest::Boss(_) => 3,
            _ => 2,
        };
        let names = rival_names(contest);
        // Rivals sail a fixed field: a faster hull of your own is a real edge.
        let base = 11.0;
        let mut rivals = Vec::new();
        for (i, name) in names.into_iter().enumerate() {
            let side = if i % 2 == 0 { -1.0 } else { 1.0 };
            let skill = match (contest, i) {
                (Contest::Elite(Elite::CassMatch), _) => 0.94,
                (Contest::Boss(Boss::Regatta), 0) => 0.92,
                _ => rng.range(0.82, 0.96),
            };
            rivals.push(Rival {
                name,
                pos: (side * (6.0 + 6.0 * (i / 2) as f32), -4.0 - 3.0 * i as f32),
                heading: 0.0,
                speed: 0.0,
                top: base * skill * (0.85 + 0.15 * env.difficulty),
                next: 0,
                lap: 1,
                finished: None,
                sound: Sound::NONE,
                wobble: 0.0,
                boost_in: rng.range(6.0, 14.0),
                boost: 0.0,
            });
        }
        let first = bearing((0.0, 0.0), marks[0]);
        Race {
            winner: None,
            contest,
            bells: Vec::new(),
            laps,
            helm: Helm::new((0.0, -2.0), first),
            next: 0,
            lap: 1,
            rivals,
            finishers: 0,
            clock: 0.0,
            bump_in: 0.0,
            boost_in: 0.0,
            guide_in: 4.0,
            called_near: false,
            called_close: false,
            place: 0,
            drafting: false,
            gust: (0.0, 0.0),
            fog: contest == Contest::Elite(Elite::FogRegatta),
            limit: 90.0 + 60.0 * laps as f32 * n as f32 / 4.0,
            marks,
        }
    }

    fn progress(lap: u32, next: usize, pos: P, marks: &[P]) -> f32 {
        let n = marks.len();
        let prev = if next == 0 {
            (0.0, 0.0)
        } else {
            marks[next - 1]
        };
        let leg = dist(prev, marks[next]).max(1.0);
        let along = 1.0 - (dist(pos, marks[next]) / leg).min(1.0);
        (lap - 1) as f32 * n as f32 + next as f32 + along
    }

    /// Your place in the field right now, from 1.
    fn standing(&self) -> usize {
        let me = Self::progress(self.lap, self.next, self.helm.pos, &self.marks);
        1 + self
            .rivals
            .iter()
            .filter(|r| {
                r.finished.is_some() || Self::progress(r.lap, r.next, r.pos, &self.marks) > me
            })
            .count()
    }

    fn ring(&mut self, ctx: &mut Ctx<Saltwake>) {
        for (i, s) in self.bells.iter().enumerate() {
            let v = if i == self.next {
                1.0
            } else if i == (self.next + 1) % self.marks.len() {
                0.3
            } else {
                0.0
            };
            ctx.audio.set_volume(*s, v);
        }
    }

    fn step_rivals(&mut self, ctx: &mut Ctx<Saltwake>, env: &mut Env, dt: f32) {
        let n = self.marks.len();
        for r in &mut self.rivals {
            if r.finished.is_some() {
                r.speed = (r.speed - 3.0 * dt).max(0.0);
                continue;
            }
            let target = self.marks[r.next];
            let want = bearing(r.pos, target) + if r.wobble > 0.0 { 35.0 } else { 0.0 };
            let turn = turn_to(r.heading, want).clamp(-70.0 * dt, 70.0 * dt);
            r.heading = (r.heading + turn).rem_euclid(360.0);
            let corner = 1.0 - (turn_to(r.heading, bearing(r.pos, target)).abs() / 180.0) * 0.5;
            r.boost_in -= dt;
            if r.boost_in <= 0.0 {
                r.boost = 2.0;
                r.boost_in = env.run.rng.range(8.0, 16.0);
            }
            r.boost -= dt;
            let top = r.top * corner * if r.boost > 0.0 { 1.3 } else { 1.0 };
            r.speed += ((top - r.speed) * 0.8).clamp(-4.0, 3.5) * dt;
            let d = helm::ahead(r.heading);
            r.pos.0 += d.0 * r.speed * dt + self.gust.0 * 0.5 * dt;
            r.pos.1 += d.1 * r.speed * dt + self.gust.1 * 0.5 * dt;
            r.wobble -= dt;
            if r.wobble <= 0.0
                && env
                    .run
                    .rng
                    .chance(0.03 * dt * env.run.sea.roughness() * 4.0)
            {
                r.wobble = 1.2;
            }
            if dist(r.pos, target) < ROUND {
                r.next += 1;
                if r.next == n {
                    r.next = 0;
                    r.lap += 1;
                    if r.lap > self.laps {
                        self.finishers += 1;
                        r.finished = Some(self.finishers);
                        if self.finishers == 1 {
                            self.winner = Some((r.name, self.clock));
                        }
                        call(
                            ctx,
                            Say::Call,
                            format!("{} crosses the line.", crate::words::sentence(r.name)),
                        );
                    }
                }
            }
            ctx.audio.set_position(r.sound, Some(at(r.pos)));
            let rpm = (r.speed / 14.0).clamp(0.0, 1.2);
            ctx.audio.set_voice_param(r.sound, "rpm", rpm);
            if self.fog {
                let near = dist(r.pos, self.helm.pos);
                let lit = env.handling.lantern || env.flare > 0.0;
                let ears = env.run.has_tag("fog_ears");
                let v = if ears || near < 30.0 || (lit && near < 60.0) {
                    1.0
                } else {
                    0.0
                };
                ctx.audio.set_volume(r.sound, v);
            }
        }
    }

    fn bumps(&mut self, ctx: &mut Ctx<Saltwake>, env: &mut Env) {
        if self.bump_in > 0.0 {
            return;
        }
        let me = self.helm.pos;
        let mine = ahead(self.helm.heading);
        let mine = (mine.0 * self.helm.speed, mine.1 * self.helm.speed);
        if let Some(r) = self.rivals.iter_mut().find(|r| dist(r.pos, me) < 4.0) {
            // How hard the two hulls met.
            let theirs = ahead(r.heading);
            let rel = (mine.0 - theirs.0 * r.speed, mine.1 - theirs.1 * r.speed);
            let hard = (rel.0 * rel.0 + rel.1 * rel.1).sqrt() > 5.0;
            // Shove the two apart.
            let away = ahead(bearing(r.pos, me));
            self.helm.pos.0 += away.0 * 2.5;
            self.helm.pos.1 += away.1 * 2.5;
            r.pos.0 -= away.0 * 2.5;
            r.pos.1 -= away.1 * 2.5;
            r.speed *= 0.7;
            self.helm.knock(0.7);
            self.bump_in = 1.5;
            ctx.audio.play_at("sfx/bump", at(me), Bus::EFFECTS);
            let name = r.name;
            // The crowded starting line still separates boats, but does not
            // damage the player before there is time to get under way.
            if hard && self.clock >= 3.0 {
                let dealt = env.hit(ctx, 1.0);
                warn(ctx, format!("Rammed {name}. {dealt} hull."));
            } else {
                call(ctx, Say::Call, format!("Rubbed paint with {name}."));
            }
        }
    }

    fn draft(&mut self, ctx: &mut Ctx<Saltwake>, env: &Env) {
        if !env.handling.drafts {
            return;
        }
        let me = self.helm.pos;
        let h = self.helm.heading;
        let behind = self.rivals.iter().any(|r| {
            let d = dist(me, r.pos);
            d > 3.0 && d < 16.0 && turn_to(h, bearing(me, r.pos)).abs() < 20.0
        });
        self.helm.draft = if behind { 0.15 } else { 0.0 };
        if behind && !self.drafting {
            call(ctx, Say::Call, "Drafting.");
        }
        self.drafting = behind;
    }

    fn mark_name(&self, i: usize) -> String {
        if i == self.marks.len() - 1 {
            if self.lap == self.laps {
                "the finish".into()
            } else {
                "the start buoy".into()
            }
        } else {
            format!("mark {}", i + 1)
        }
    }

    fn report(&self, env: &Env) -> Report {
        let field = self.rivals.len() + 1;
        let place = self.place;
        let must_win = !matches!(self.contest, Contest::Plain(_));
        let win = place == 1;
        let podium = place <= 2 && field >= 3;
        let ordinal = crate::words::ordinal(place as i64);
        let tenths = (self.clock * 10.0).round() as i64;
        if win || (podium && !must_win) {
            let base = if win { 10.0 } else { 6.0 } * env.difficulty;
            let r = Report::new(
                true,
                format!(
                    "You finish {ordinal} of {field}, in {:.1} seconds.",
                    self.clock
                ),
            )
            .renown(if win { 3 } else { 1 })
            .best("best_race", tenths, true);
            let mut r = if win { r.stat("races_won", 1) } else { r };
            r.salvage = base.round() as i32;
            r
        } else {
            let behind = match self.winner {
                Some((name, t)) => format!(
                    " {} seconds behind {name}.",
                    ((self.clock - t).max(0.1) * 10.0).round() / 10.0
                ),
                None => String::new(),
            };
            Report::new(false, format!("You finish {ordinal} of {field}.{behind}")).detail(
                if must_win {
                    "Nothing but the win counts here."
                } else {
                    "Not this time. The water remembers the line you took."
                },
            )
        }
    }
}

impl Play for Race {
    fn title(&self) -> String {
        match self.contest {
            Contest::Elite(e) => e.name().into(),
            Contest::Boss(b) => b.title().into(),
            _ => "Boat race".into(),
        }
    }

    fn intro(&self) -> String {
        let field = match self.contest {
            Contest::Elite(Elite::CassMatch) => "Cass Veyle, one on one. She knows these marks better than you do, and she will lean on you at every one.".to_string(),
            Contest::Elite(Elite::FogRegatta) => "Three boats in a fog bank. You only hear an engine when it is close enough to hit.".to_string(),
            Contest::Boss(Boss::Regatta) => "The Shallows Regatta: four boats, and the champion among them. Three laps.".to_string(),
            _ => format!("{} rivals.", self.rivals.len()),
        };
        format!(
            "{} {} marks a lap, {} laps. The next mark rings its bell; the one after rings softer. Round each one close.",
            field,
            self.marks.len(),
            self.laps
        )
    }

    fn controls(&self) -> String {
        "Hold {Left} and {Right} to steer, {Up} and {Down} to open and close the throttle. {Act} burns a grit for a burst of speed.".into()
    }

    fn music(&self) -> &'static str {
        match self.contest {
            Contest::Boss(b) => b.music(),
            _ => "music/open_throttle",
        }
    }

    fn bed(&self) -> &'static str {
        if self.fog {
            "amb/storm"
        } else {
            "amb/sea"
        }
    }

    fn begin(&mut self, ctx: &mut Ctx<Saltwake>, env: &mut Env) {
        self.helm.start(ctx);
        for m in &self.marks {
            let s = ctx.audio.start_at_with(
                "sfx/buoy_bell",
                Some(at(*m)),
                Bus::EFFECTS,
                Start {
                    looping: true,
                    volume: 0.0,
                    ..Start::ONCE
                },
            );
            self.bells.push(s);
        }
        for r in &mut self.rivals {
            r.sound = ctx.audio.start_voice(
                helm::rival_engine,
                &[("rpm", 0.0)],
                Some(at(r.pos)),
                Bus::EFFECTS,
            );
        }
        self.ring(ctx);
        let first = where_is(self.helm.pos, self.helm.heading, self.marks[0]);
        call(ctx, Say::Guide, format!("Mark 1 is {first}."));
        let _ = env;
    }

    fn input(&mut self, ctx: &mut Ctx<Saltwake>, env: &mut Env, action: Control) {
        if action != Control::Act {
            return;
        }
        if self.boost_in > 0.0 {
            answer(ctx, "Not yet.");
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
        self.helm.boost = if env.run.has_tag("fog_ears") {
            3.5
        } else {
            2.5
        };
        self.boost_in = 4.0;
        ctx.audio.play("sfx/boost", Bus::EFFECTS);
        ctx.rumble(hearken::rumble::Effect::bump(0.5));
    }

    fn tick(&mut self, ctx: &mut Ctx<Saltwake>, env: &mut Env, dt: f32) -> Option<Report> {
        self.clock += dt;
        self.bump_in -= dt;
        self.boost_in -= dt;
        // Wind gusts push everyone around, more in rough water.
        let rough = env.run.sea.roughness();
        let g = &mut self.gust;
        g.0 += env.run.rng.range(-1.0, 1.0) * rough * 2.0 * dt - g.0 * 0.3 * dt;
        g.1 += env.run.rng.range(-1.0, 1.0) * rough * 2.0 * dt - g.1 * 0.3 * dt;
        self.helm.drift = self.gust;
        self.helm.controls(ctx, env, dt);
        self.draft(ctx, env);
        self.helm.step(env, dt);
        self.helm.listen(ctx);
        self.step_rivals(ctx, env, dt);
        self.bumps(ctx, env);
        if env.wrecked() {
            return None;
        }
        let target = self.marks[self.next];
        let d = dist(self.helm.pos, target);
        if env.distance_calls {
            if d < 40.0 && !self.called_near {
                self.called_near = true;
                call(
                    ctx,
                    Say::Guide,
                    format!(
                        "{} to {}.",
                        crate::words::sentence(&crate::words::metres(40.0)),
                        self.mark_name(self.next)
                    ),
                );
            }
            if d < 20.0 && !self.called_close {
                self.called_close = true;
                call(
                    ctx,
                    Say::Guide,
                    format!("{}.", crate::words::sentence(&crate::words::metres(20.0))),
                );
            }
        }
        if d < ROUND {
            ctx.audio.play_at("sfx/gate", at(target), Bus::EFFECTS);
            if d < 6.0 && env.run.has_tag("tight_line") {
                self.helm.boost = self.helm.boost.max(1.5);
                ctx.audio.play("sfx/boost", Bus::EFFECTS);
                call(ctx, Say::Call, "Tight line! A free burst.");
            }
            self.next += 1;
            self.called_near = false;
            self.called_close = false;
            if self.next == self.marks.len() {
                self.next = 0;
                self.lap += 1;
                if self.lap > self.laps {
                    self.place = self.finishers as usize + 1;
                    ctx.audio.play("sfx/finish", Bus::EFFECTS);
                    return Some(self.report(env));
                }
                let place = crate::words::ordinal(self.standing() as i64);
                call(
                    ctx,
                    Say::Call,
                    format!("Lap {} of {}. Running {place}.", self.lap, self.laps),
                );
            } else {
                let place = crate::words::ordinal(self.standing() as i64);
                call(
                    ctx,
                    Say::Call,
                    format!("Rounded. {place}. Next, {}.", self.mark_name(self.next)),
                );
            }
            self.ring(ctx);
            self.guide_in = 3.0;
        }
        self.guide_in -= dt;
        if self.guide_in <= 0.0 {
            self.guide_in = 3.0;
            let off = turn_to(
                self.helm.heading,
                bearing(self.helm.pos, self.marks[self.next]),
            );
            if off.abs() > 50.0 {
                let w = where_is(self.helm.pos, self.helm.heading, self.marks[self.next]);
                call(
                    ctx,
                    Say::Guide,
                    format!(
                        "{} is {w}.",
                        crate::words::sentence(&self.mark_name(self.next))
                    ),
                );
            }
        }
        if self.clock > self.limit {
            self.place = self.rivals.len() + 1;
            return Some(Report::new(
                false,
                "The committee boat sounds its horn. The race is over without you.",
            ));
        }
        None
    }

    fn status(&self, env: &Env) -> String {
        format!(
            "Lap {} of {}, {}. Running {}. Hull {} of {}, grit {}. {}",
            self.lap.min(self.laps),
            self.laps,
            self.mark_name(self.next),
            crate::words::ordinal(self.standing() as i64),
            env.run.hull,
            env.run.hull_max,
            env.run.grit,
            self.helm.line()
        )
    }

    fn compass(&self, _env: &Env) -> String {
        format!(
            "{} {} is {}.",
            self.helm.line(),
            crate::words::sentence(&self.mark_name(self.next)),
            where_is(self.helm.pos, self.helm.heading, self.marks[self.next])
        )
    }

    fn advice(&self, env: &Env) -> String {
        let mark = self.marks[self.next];
        let mut s = helm::steer_to(&self.helm, mark, &self.mark_name(self.next));
        let d = dist(self.helm.pos, mark);
        let ahead_now = turn_to(self.helm.heading, bearing(self.helm.pos, mark)).abs() < 15.0;
        if d < ROUND * 2.5 {
            s.push_str(&format!(
                " Round it close: within {} counts.",
                crate::words::metres(ROUND)
            ));
        } else if ahead_now
            && self.helm.throttle >= 0.9
            && self.standing() > 1
            && (env.run.grit > 0 || env.free_boosts > 0)
            && self.helm.boost <= 0.0
        {
            s.push_str(" A straight run: {Act} burns a grit for a burst.");
        }
        if self.fog {
            s.push_str(
                " In fog you only hear a rival close by. Steer off an engine that grows loud.",
            );
        }
        s
    }

    fn sonar(&mut self, ctx: &mut Ctx<Saltwake>, env: &mut Env) {
        let me = self.helm.pos;
        let h = self.helm.heading;
        let mut near: Vec<(f32, String)> = self
            .rivals
            .iter()
            .filter(|r| {
                !self.fog
                    || dist(me, r.pos) < 30.0
                    || env.handling.lantern
                    || env.run.has_tag("fog_ears")
            })
            .map(|r| {
                (
                    dist(me, r.pos),
                    format!("{}, {}", r.name, where_is(me, h, r.pos)),
                )
            })
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut parts: Vec<String> = near.into_iter().take(3).map(|x| x.1).collect();
        parts.push(format!(
            "{}, {}",
            self.mark_name(self.next),
            where_is(me, h, self.marks[self.next])
        ));
        answer(ctx, crate::words::sentences(&parts));
    }

    fn use_item(&mut self, ctx: &mut Ctx<Saltwake>, env: &mut Env, item: Item) -> bool {
        match item {
            Item::Fuel => {
                env.free_boosts += 3;
                ctx.say("Race fuel in the tank. Three boosts burn no grit.");
                true
            }
            Item::Flare if self.fog => {
                env.flare = 30.0;
                ctx.say("The flare hangs red in the fog. You can hear the field further out.");
                true
            }
            _ => false,
        }
    }

    fn end(&mut self, ctx: &mut Ctx<Saltwake>) {
        self.helm.stop(ctx);
        for s in self.bells.drain(..) {
            ctx.audio.stop(s, 300);
        }
        for r in &mut self.rivals {
            ctx.audio.stop(r.sound, 600);
        }
    }

    fn draw(&self, _env: &Env, s: &mut Scene) {
        helm::backdrop(s);
        let mut pts = self.marks.clone();
        pts.push(self.helm.pos);
        let v = View::fit(&pts, 25.0);
        for (i, m) in self.marks.iter().enumerate() {
            let c = if i == self.next {
                helm::MARK
            } else {
                [140, 120, 70]
            };
            v.dot(s, *m, if i == self.next { 9.0 } else { 6.0 }, c);
            v.tag(s, *m, &format!("{}", i + 1), c);
        }
        for r in &self.rivals {
            if !self.fog || dist(r.pos, self.helm.pos) < 30.0 {
                v.boat(s, r.pos, r.heading, helm::RIVAL);
            }
        }
        v.boat(s, self.helm.pos, self.helm.heading, helm::YOU);
    }
}
