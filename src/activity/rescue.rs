//! Rescue: people in the water, and the cold counting for them.
//!
//! Each swimmer calls from where they are, fainter as the cold takes them.
//! Come alongside slowly, then hold Space to haul them aboard. When your
//! seats are full, run them back to the lifeboat's horn.

use hearken::audio::Start;
use hearken::visuals::Scene;
use hearken::{Bus, Ctx, Sound};

use super::helm::{self, ahead, at, dist, where_is, Helm, View, P};
use super::{answer, call, warn, Env, Play, Report};
use crate::run::{Contest, Elite, Item};
use crate::{Control, Saltwake, Say};

const NAMES: [&str; 8] = [
    "Ana", "Brin", "Corwen", "Dell", "Effie", "Ham", "Ilse", "Joss",
];

struct Swimmer {
    name: &'static str,
    pos: P,
    /// Seconds of cold they can still stand.
    cold: f32,
    cold_max: f32,
    call_in: f32,
    state: Fate,
    warned: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Fate {
    Water,
    Aboard,
    Safe,
    Lost,
}

pub struct Rescue {
    contest: Contest,
    helm: Helm,
    swimmers: Vec<Swimmer>,
    lifeboat: P,
    horn: Sound,
    /// Seconds into hauling someone aboard, and who.
    hauling: Option<(usize, f32)>,
    seats: u32,
    /// The rip: from x0 to x1, setting north.
    rip: Option<(f32, f32)>,
    clock: f32,
    quick: bool,
}

impl Rescue {
    pub fn new(contest: Contest, env: &mut Env) -> Rescue {
        let riptide = contest == Contest::Elite(Elite::Riptide);
        let n = if riptide { 4 } else { 3 };
        let warmth = 1.0 + env.skill("rescue_skill");
        let rng = &mut env.run.rng;
        let mut names = NAMES.to_vec();
        let swimmers = (0..n)
            .map(|_| {
                let name = names.remove(rng.below(names.len()));
                let d = ahead(rng.range(-80.0, 80.0));
                let r = rng.range(45.0, 120.0);
                let cold = rng.range(70.0, 110.0) * warmth / env.difficulty
                    * if riptide { 0.7 } else { 1.0 };
                Swimmer {
                    name,
                    pos: (d.0 * r, d.1 * r),
                    cold,
                    cold_max: cold,
                    call_in: rng.range(0.5, 2.5),
                    state: Fate::Water,
                    warned: false,
                }
            })
            .collect();
        Rescue {
            contest,
            helm: Helm::new((0.0, 0.0), 0.0),
            swimmers,
            lifeboat: (0.0, -15.0),
            horn: Sound::NONE,
            hauling: None,
            seats: env.handling.seats,
            rip: riptide.then_some((-35.0, 35.0)),
            clock: 0.0,
            quick: env.run.has_tag("quick_haul"),
        }
    }

    fn aboard(&self) -> u32 {
        self.swimmers
            .iter()
            .filter(|s| s.state == Fate::Aboard)
            .count() as u32
    }

    fn count(&self, f: Fate) -> usize {
        self.swimmers.iter().filter(|s| s.state == f).count()
    }

    fn nearest(&self) -> Option<usize> {
        let me = self.helm.pos;
        self.swimmers
            .iter()
            .enumerate()
            .filter(|(_, s)| s.state == Fate::Water)
            .min_by(|a, b| dist(me, a.1.pos).total_cmp(&dist(me, b.1.pos)))
            .map(|(i, _)| i)
    }

    fn report(&self) -> Report {
        let saved = self.count(Fate::Safe);
        let n = self.swimmers.len();
        let need = if self.rip.is_some() { 3 } else { 2 };
        let names: Vec<String> = self
            .swimmers
            .iter()
            .filter(|s| s.state == Fate::Safe)
            .map(|s| s.name.to_string())
            .collect();
        let ok = saved >= need;
        let head = if saved == n {
            format!("Everyone home: {}.", crate::words::join_and(&names))
        } else if saved > 0 {
            format!("{} of {n} home: {}.", saved, crate::words::join_and(&names))
        } else {
            "Nobody came home on your boat.".into()
        };
        let mut r = Report::new(ok, head);
        if saved > 0 {
            r = r.stat("rescues", saved as i32);
        }
        if ok {
            r = r.renown(if saved == n { 3 } else { 2 });
        }
        r.salvage = saved as i32 * 3;
        r
    }
}

impl Play for Rescue {
    fn title(&self) -> String {
        match self.contest {
            Contest::Elite(e) => e.name().into(),
            _ => "Rescue".into(),
        }
    }

    fn intro(&self) -> String {
        let rip = if self.rip.is_some() {
            " A rip runs out to sea through the middle of them: it carries swimmers away, and your boat with them."
        } else {
            ""
        };
        format!(
            "{} people in the water, calling. The cold takes them one by one, and their calls fade as it does. Come alongside at a crawl and hold {{Act}} to haul. You have {}; the lifeboat's horn takes them off you.{rip}",
            self.swimmers.len(),
            crate::words::count(self.seats as i64, "seat", "seats")
        )
    }

    fn controls(&self) -> String {
        "Hold {Left} and {Right} to steer, {Up} and {Down} for the throttle. Hold {Act} alongside a swimmer to haul them aboard.".into()
    }

    fn music(&self) -> &'static str {
        "music/heave_to"
    }

    fn begin(&mut self, ctx: &mut Ctx<Saltwake>, _env: &mut Env) {
        self.helm.start(ctx);
        self.horn = ctx.audio.start_at_with(
            "sfx/horn",
            Some(at(self.lifeboat)),
            Bus::EFFECTS,
            Start {
                looping: true,
                volume: 0.35,
                ..Start::ONCE
            },
        );
        if let Some(i) = self.nearest() {
            let w = where_is(self.helm.pos, self.helm.heading, self.swimmers[i].pos);
            call(ctx, Say::Guide, format!("Nearest, {w}."));
        }
    }

    fn tick(&mut self, ctx: &mut Ctx<Saltwake>, env: &mut Env, dt: f32) -> Option<Report> {
        self.clock += dt;
        let in_rip = |p: P, rip: Option<(f32, f32)>| {
            rip.is_some_and(|(a, b)| p.0 > a && p.0 < b && p.1 > -5.0)
        };
        self.helm.drift = if in_rip(self.helm.pos, self.rip) {
            (0.0, 2.2)
        } else {
            (0.0, 0.0)
        };
        self.helm.controls(ctx, env, dt);
        self.helm.step(env, dt);
        self.helm.listen(ctx);
        let me = self.helm.pos;
        let h = self.helm.heading;
        let quick = self.quick;
        for s in self.swimmers.iter_mut().filter(|s| s.state == Fate::Water) {
            let rate = if quick { 0.75 } else { 1.0 };
            s.cold -= dt * rate;
            if in_rip(s.pos, self.rip) {
                s.pos.1 += 1.1 * dt;
            }
            s.call_in -= dt;
            if s.call_in <= 0.0 {
                let warmth = (s.cold / s.cold_max).clamp(0.15, 1.0);
                s.call_in = 2.0 + (1.0 - warmth) * 2.5;
                ctx.audio.start_at_with(
                    "sfx/call",
                    Some(at(s.pos)),
                    Bus::EFFECTS,
                    Start {
                        volume: warmth,
                        pitch: 0.85 + 0.25 * warmth,
                        ..Start::ONCE
                    },
                );
            }
            if s.cold < 20.0 && !s.warned {
                s.warned = true;
                warn(
                    ctx,
                    format!("{} is fading, {}.", s.name, where_is(me, h, s.pos)),
                );
            }
            if s.cold <= 0.0 {
                s.state = Fate::Lost;
                ctx.audio.play_at("sfx/bubbles", at(s.pos), Bus::EFFECTS);
                warn(ctx, format!("{} goes under.", s.name));
            }
        }
        // Hauling: held Space, alongside, slow.
        let slow = self.helm.speed < 2.6;
        let holding = ctx.action_held(Control::Act);
        if let Some((i, t)) = self.hauling {
            let s = &self.swimmers[i];
            if s.state != Fate::Water || dist(me, s.pos) > 6.0 || !slow || !holding {
                self.hauling = None;
                if s.state == Fate::Water {
                    call(ctx, Say::Call, format!("You lose your grip on {}.", s.name));
                }
            } else {
                let need = if self.quick { 0.9 } else { 1.8 } / (1.0 + env.skill("rescue_skill"));
                let t = t + dt;
                if t >= need {
                    self.hauling = None;
                    self.swimmers[i].state = Fate::Aboard;
                    ctx.audio.play("sfx/haul", Bus::EFFECTS);
                    let left = self.seats - self.aboard();
                    let next = if left == 0 {
                        "Seats full. Back to the lifeboat.".to_string()
                    } else {
                        match self.nearest() {
                            Some(j) => format!(
                                "Next, {}, {}.",
                                self.swimmers[j].name,
                                where_is(me, h, self.swimmers[j].pos)
                            ),
                            None => {
                                "That's everyone out of the water. Back to the lifeboat.".into()
                            }
                        }
                    };
                    call(
                        ctx,
                        Say::Call,
                        format!("{} is aboard. {next}", self.swimmers[i].name),
                    );
                } else {
                    self.hauling = Some((i, t));
                }
            }
        }
        // Running someone down.
        for s in self.swimmers.iter_mut().filter(|s| s.state == Fate::Water) {
            if dist(me, s.pos) < 3.0 && self.helm.speed > 5.0 {
                self.helm.knock(0.3);
                s.cold -= 15.0;
                warn(ctx, format!("Too fast! You nearly run {} down.", s.name));
            }
        }
        // The lifeboat takes them off you.
        if dist(me, self.lifeboat) < 12.0 && self.aboard() > 0 {
            let n = self.aboard();
            for s in self.swimmers.iter_mut().filter(|s| s.state == Fate::Aboard) {
                s.state = Fate::Safe;
            }
            ctx.audio.play("sfx/hail", Bus::EFFECTS);
            call(
                ctx,
                Say::Call,
                format!(
                    "The lifeboat takes {} off you.",
                    crate::words::count(n as i64, "person", "people")
                ),
            );
        }
        if self.count(Fate::Water) == 0 && self.aboard() == 0 {
            return Some(self.report());
        }
        None
    }

    fn input(&mut self, ctx: &mut Ctx<Saltwake>, _env: &mut Env, action: Control) {
        if action != Control::Act || self.hauling.is_some() {
            return;
        }
        if self.aboard() >= self.seats {
            answer(ctx, "No seat left. Back to the lifeboat.");
            return;
        }
        let me = self.helm.pos;
        let Some(i) = self.nearest() else { return };
        let s = &self.swimmers[i];
        if dist(me, s.pos) > 6.0 {
            answer(
                ctx,
                format!(
                    "Nobody in reach. {}, {}.",
                    s.name,
                    where_is(me, self.helm.heading, s.pos)
                ),
            );
        } else if self.helm.speed >= 2.6 {
            answer(ctx, "Too fast to haul. Throttle down.");
        } else {
            self.hauling = Some((i, 0.0));
            ctx.audio.play("sfx/stroke", Bus::EFFECTS);
            call(ctx, Say::Call, format!("You reach for {}.", s.name));
        }
    }

    fn status(&self, env: &Env) -> String {
        format!(
            "{} safe, {} aboard of {} seats, {} in the water, {} lost. Hull {}.",
            self.count(Fate::Safe),
            self.aboard(),
            self.seats,
            self.count(Fate::Water),
            self.count(Fate::Lost),
            env.run.hull
        )
    }

    fn compass(&self, _env: &Env) -> String {
        let me = self.helm.pos;
        let h = self.helm.heading;
        let mut s = self.helm.line();
        if let Some(i) = self.nearest() {
            s.push_str(&format!(
                " {}, {}.",
                self.swimmers[i].name,
                where_is(me, h, self.swimmers[i].pos)
            ));
        }
        s.push_str(&format!(
            " The lifeboat, {}.",
            where_is(me, h, self.lifeboat)
        ));
        s
    }

    fn advice(&self, _env: &Env) -> String {
        let me = self.helm.pos;
        if let Some((i, _)) = self.hauling {
            return format!(
                "Keep holding {{Act}} and stay slow: {} is coming aboard.",
                self.swimmers[i].name
            );
        }
        let full = self.aboard() >= self.seats;
        let nearest = self.nearest();
        if full || (nearest.is_none() && self.aboard() > 0) {
            return helm::steer_to(&self.helm, self.lifeboat, "the lifeboat")
                + &format!(
                    " Come within {} and it takes them off you.",
                    crate::words::metres(12.0)
                );
        }
        let Some(i) = nearest else {
            return "Everyone is out of the water.".into();
        };
        let s = &self.swimmers[i];
        let d = dist(me, s.pos);
        if d <= 6.0 {
            if self.helm.speed >= 2.6 {
                format!(
                    "{} is alongside. Hold {{Down}} to slow to a crawl, then hold {{Act}}.",
                    s.name
                )
            } else {
                format!(
                    "{} is alongside and you are slow enough. Hold {{Act}} to haul.",
                    s.name
                )
            }
        } else {
            let mut out = helm::steer_to(&self.helm, s.pos, s.name);
            if d < 25.0 {
                out.push_str(" Throttle down with {Down} as you close, or you will run them down.");
            }
            out
        }
    }

    fn sonar(&mut self, ctx: &mut Ctx<Saltwake>, _env: &mut Env) {
        let me = self.helm.pos;
        let h = self.helm.heading;
        let mut parts: Vec<String> = self
            .swimmers
            .iter()
            .filter(|s| s.state == Fate::Water)
            .map(|s| {
                let state = if s.cold < 20.0 {
                    "fading"
                } else if s.cold < s.cold_max * 0.5 {
                    "cold"
                } else {
                    "strong"
                };
                format!("{}, {state}, {}", s.name, where_is(me, h, s.pos))
            })
            .collect();
        parts.push(format!("the lifeboat, {}", where_is(me, h, self.lifeboat)));
        answer(ctx, crate::words::sentences(&parts));
    }

    fn use_item(&mut self, ctx: &mut Ctx<Saltwake>, _env: &mut Env, item: Item) -> bool {
        if item == Item::Flare {
            for s in self.swimmers.iter_mut().filter(|s| s.state == Fate::Water) {
                s.cold += 25.0;
                s.warned = false;
            }
            ctx.say("The flare goes up. Everyone in the water sees it and finds a little more fight: about 25 seconds each.");
            return true;
        }
        false
    }

    fn end(&mut self, ctx: &mut Ctx<Saltwake>) {
        self.helm.stop(ctx);
        ctx.audio.stop(self.horn, 300);
    }

    fn abandon(&mut self, _env: &mut Env) -> Report {
        let mut r = self.report();
        r.success = false;
        r
    }

    fn draw(&self, _env: &Env, s: &mut Scene) {
        helm::backdrop(s);
        let v = View::around(self.helm.pos, 70.0);
        if let Some((a, b)) = self.rip {
            let p0 = v.pt((a, 300.0));
            let p1 = v.pt((b, -5.0));
            s.rect(p0.0, p0.1, p1.0 - p0.0, p1.1 - p0.1, [26, 70, 100]);
        }
        v.dot(s, self.lifeboat, 12.0, [230, 120, 40]);
        v.tag(s, self.lifeboat, "lifeboat", [230, 120, 40]);
        for sw in &self.swimmers {
            let c = match sw.state {
                Fate::Water if sw.cold < 20.0 => helm::RIVAL,
                Fate::Water => helm::MARK,
                _ => continue,
            };
            v.dot(s, sw.pos, 6.0, c);
            v.tag(s, sw.pos, sw.name, c);
        }
        v.boat(s, self.helm.pos, self.helm.heading, helm::YOU);
    }
}
