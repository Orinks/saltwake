//! Wreck dive: down the anchor line into a sunken hull, deck by deck.
//!
//! Each deck is a small maze of compartments. Arrows swim one compartment
//! north, east, south or west, always by the compass: north is towards the
//! bow. Page Down goes through a hatch, Page Up comes back up, and at the
//! anchor line Page Up surfaces. Breath runs down the whole time; air
//! pockets fill it again. The strongbox sits on the deepest deck.

use hearken::audio::Start;
use hearken::visuals::Scene;
use hearken::{Bus, Ctx, Sound, Vec3};

use super::helm::{self, View, P};
use super::{answer, call, warn, Env, Play, Report};
use crate::rng::Rng;
use crate::run::{Boss, Contest, Elite, Item};
use crate::{Control, Saltwake, Say};

const W: i32 = 6;
const H: i32 = 6;
/// Metres between compartments, for positioning sound.
const SPACING: f32 = 5.0;
const DIRS: [(i32, i32, &str); 4] = [
    (0, 1, "north"),
    (1, 0, "east"),
    (0, -1, "south"),
    (-1, 0, "west"),
];

type Cell = (i32, i32);

fn idx(c: Cell) -> usize {
    (c.1 * W + c.0) as usize
}

fn pos(c: Cell) -> P {
    (c.0 as f32 * SPACING, c.1 as f32 * SPACING)
}

fn spot(c: Cell) -> Vec3 {
    helm::at(pos(c))
}

/// "2 north and 1 east", or "right here".
fn offset(from: Cell, to: Cell) -> String {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let mut parts = Vec::new();
    if dy != 0 {
        parts.push(format!(
            "{} {}",
            dy.abs(),
            if dy > 0 { "north" } else { "south" }
        ));
    }
    if dx != 0 {
        parts.push(format!(
            "{} {}",
            dx.abs(),
            if dx > 0 { "east" } else { "west" }
        ));
    }
    if parts.is_empty() {
        "right here".into()
    } else {
        parts.join(" and ")
    }
}

struct Deck {
    /// Open passages from each compartment: north, east, south, west.
    open: Vec<[bool; 4]>,
    /// Narrow compartments: slow to squeeze through, too tight for anything big.
    tight: Vec<bool>,
    /// Where the hatch or anchor line up is.
    up: Cell,
    /// The hatch down, if there is a deck below.
    down: Option<Cell>,
    caches: Vec<(Cell, i32)>,
    pockets: Vec<Cell>,
    eels: Vec<Cell>,
    strongbox: Option<Cell>,
}

impl Deck {
    fn inside(c: Cell) -> bool {
        c.0 >= 0 && c.1 >= 0 && c.0 < W && c.1 < H
    }

    fn can(&self, c: Cell, d: usize) -> bool {
        self.open[idx(c)][d]
    }

    fn exits(&self, c: Cell) -> Vec<usize> {
        (0..4).filter(|&d| self.can(c, d)).collect()
    }

    fn set(&mut self, c: Cell, d: usize, v: bool) {
        let n = (c.0 + DIRS[d].0, c.1 + DIRS[d].1);
        self.open[idx(c)][d] = v;
        self.open[idx(n)][(d + 2) % 4] = v;
    }

    /// Steps from `from` to every compartment, through open passages.
    /// `avoid_tight` keeps out of the narrow ones.
    fn distances(&self, from: Cell, avoid_tight: bool) -> Vec<i32> {
        let mut dist = vec![-1; (W * H) as usize];
        dist[idx(from)] = 0;
        let mut queue = std::collections::VecDeque::from([from]);
        while let Some(c) = queue.pop_front() {
            for (d, &(dx, dy, _)) in DIRS.iter().enumerate() {
                if !self.can(c, d) {
                    continue;
                }
                let n = (c.0 + dx, c.1 + dy);
                if dist[idx(n)] >= 0 || (avoid_tight && self.tight[idx(n)]) {
                    continue;
                }
                dist[idx(n)] = dist[idx(c)] + 1;
                queue.push_back(n);
            }
        }
        dist
    }

    fn farthest(&self, from: Cell, taken: &[Cell]) -> Cell {
        let d = self.distances(from, false);
        let mut best = from;
        for y in 0..H {
            for x in 0..W {
                let c = (x, y);
                if !taken.contains(&c) && d[idx(c)] > d[idx(best)] {
                    best = c;
                }
            }
        }
        best
    }

    fn connected(&self) -> bool {
        self.distances((0, 0), false).iter().all(|&d| d >= 0)
    }

    /// The way from `from` to `to` on this deck: how many compartments,
    /// and which way the first stroke goes. None when there is no way.
    fn route(&self, from: Cell, to: Cell) -> Option<(i32, usize)> {
        let d = self.distances(to, false);
        let steps = d[idx(from)];
        if steps < 0 {
            return None;
        }
        if steps == 0 {
            return Some((0, 0));
        }
        let first = (0..4).find(|&k| {
            self.can(from, k) && {
                let n = (from.0 + DIRS[k].0, from.1 + DIRS[k].1);
                d[idx(n)] == steps - 1 && !self.eels.contains(&n)
            }
        })?;
        Some((steps, first))
    }

    fn special(&self, c: Cell) -> bool {
        c == self.up || Some(c) == self.down || Some(c) == self.strongbox
    }

    fn generate(rng: &mut Rng, up: Cell, last: bool, eels: usize) -> Deck {
        let n = (W * H) as usize;
        let mut deck = Deck {
            open: vec![[false; 4]; n],
            tight: vec![false; n],
            up,
            down: None,
            caches: Vec::new(),
            pockets: Vec::new(),
            eels: Vec::new(),
            strongbox: None,
        };
        // A maze by random depth-first carving, then a few extra openings
        // so there is more than one way round.
        let mut seen = vec![false; n];
        let mut stack = vec![up];
        seen[idx(up)] = true;
        while let Some(&c) = stack.last() {
            let options: Vec<usize> = (0..4)
                .filter(|&d| {
                    let nb = (c.0 + DIRS[d].0, c.1 + DIRS[d].1);
                    Deck::inside(nb) && !seen[idx(nb)]
                })
                .collect();
            match rng.pick(&options) {
                Some(&d) => {
                    let nb = (c.0 + DIRS[d].0, c.1 + DIRS[d].1);
                    deck.set(c, d, true);
                    seen[idx(nb)] = true;
                    stack.push(nb);
                }
                None => {
                    stack.pop();
                }
            }
        }
        for _ in 0..8 {
            let c = (rng.int(0, W - 1), rng.int(0, H - 1));
            let d = rng.below(4);
            let nb = (c.0 + DIRS[d].0, c.1 + DIRS[d].1);
            if Deck::inside(nb) {
                deck.set(c, d, true);
            }
        }
        let far = deck.farthest(up, &[]);
        if last {
            deck.strongbox = Some(far);
        } else {
            deck.down = Some(far);
        }
        let mut free: Vec<Cell> = (0..H)
            .flat_map(|y| (0..W).map(move |x| (x, y)))
            .filter(|&c| !deck.special(c))
            .collect();
        // Eels keep to dead ends, so they never block the only way on.
        let mut ends: Vec<Cell> = free
            .iter()
            .copied()
            .filter(|&c| deck.exits(c).len() == 1)
            .collect();
        for _ in 0..eels {
            if ends.is_empty() {
                break;
            }
            let c = ends.remove(rng.below(ends.len()));
            deck.eels.push(c);
            free.retain(|&x| x != c);
        }
        for _ in 0..rng.int(2, 3) {
            if free.is_empty() {
                break;
            }
            let c = free.remove(rng.below(free.len()));
            deck.caches.push((c, rng.int(3, 6)));
        }
        for _ in 0..rng.int(1, 2) {
            if free.is_empty() {
                break;
            }
            let c = free.remove(rng.below(free.len()));
            deck.pockets.push(c);
        }
        for c in free {
            if rng.chance(0.2) {
                deck.tight[idx(c)] = true;
            }
        }
        deck
    }
}

/// A timber about to come down across a passage.
struct Creak {
    cell: Cell,
    dir: usize,
    left: f32,
}

pub struct Dive {
    contest: Contest,
    decks: Vec<Deck>,
    deck: usize,
    me: Cell,
    breath: f32,
    breath_max: f32,
    /// Seconds until the next stroke can start.
    stroke: f32,
    carrying: bool,
    haul: i32,
    caches: i32,
    deepest: usize,
    sounds: Vec<Sound>,
    heart: f32,
    /// An eel about to strike: its compartment and the seconds left.
    lunge: Option<(Cell, f32)>,
    shark: Option<Cell>,
    shark_sound: Sound,
    shark_in: f32,
    creak: Option<Creak>,
    collapse_in: f32,
    leviathan_in: f32,
    /// Seconds of warning left before the leviathan passes.
    pass: f32,
    hazard_sense: bool,
    shark_skin: bool,
}

impl Dive {
    pub fn new(contest: Contest, env: &mut Env) -> Dive {
        let decks_n = match contest {
            Contest::Boss(Boss::Leviathan) => 3,
            Contest::Elite(Elite::CollapsingHulk) => 2,
            _ if env.difficulty > 1.25 => 3,
            _ => 2,
        };
        let eels = (env.difficulty * 1.2).round() as usize;
        let breath_max = (90.0 + env.skill("breath") * 5.0 + env.skill("dive_skill") * 50.0)
            / env.difficulty.powf(0.25);
        let rng = &mut env.run.rng;
        let mut decks = Vec::new();
        let mut up = (rng.int(1, W - 2), 0);
        for d in 0..decks_n {
            let deck = Deck::generate(rng, up, d + 1 == decks_n, eels);
            up = deck.down.unwrap_or(up);
            decks.push(deck);
        }
        let shark = contest == Contest::Elite(Elite::SandbarShark);
        Dive {
            contest,
            me: decks[0].up,
            decks,
            deck: 0,
            breath: breath_max,
            breath_max,
            stroke: 0.0,
            carrying: false,
            haul: 0,
            caches: 0,
            deepest: 0,
            sounds: Vec::new(),
            heart: 0.0,
            lunge: None,
            shark: None,
            shark_sound: Sound::NONE,
            shark_in: if shark { 6.0 } else { f32::MAX },
            creak: None,
            collapse_in: if contest == Contest::Elite(Elite::CollapsingHulk) {
                9.0
            } else {
                f32::MAX
            },
            leviathan_in: if contest == Contest::Boss(Boss::Leviathan) {
                20.0
            } else {
                f32::MAX
            },
            pass: 0.0,
            hazard_sense: env.run.has_tag("hazard_sense"),
            shark_skin: env.run.has_tag("shark_skin"),
        }
    }

    fn here(&self) -> &Deck {
        &self.decks[self.deck]
    }

    fn loop_at(ctx: &mut Ctx<Saltwake>, key: &str, c: Cell, volume: f32) -> Sound {
        ctx.audio.start_at_with(
            key,
            Some(spot(c)),
            Bus::EFFECTS,
            Start {
                looping: true,
                volume,
                ..Start::ONCE
            },
        )
    }

    /// Starts the sounds of the deck you are on and silences the rest.
    fn sound_deck(&mut self, ctx: &mut Ctx<Saltwake>) {
        for s in self.sounds.drain(..) {
            ctx.audio.stop(s, 300);
        }
        let d = &self.decks[self.deck];
        let mut s = Vec::new();
        for &(c, _) in &d.caches {
            s.push(Self::loop_at(ctx, "sfx/glint", c, 0.6));
        }
        for &c in &d.pockets {
            s.push(Self::loop_at(ctx, "sfx/bubbles", c, 0.7));
        }
        for &c in &d.eels {
            s.push(Self::loop_at(ctx, "sfx/eel", c, 0.5));
        }
        if self.deck == 0 {
            s.push(Self::loop_at(ctx, "sfx/anchor_line", d.up, 0.8));
        }
        if let Some(c) = d.down {
            s.push(Self::loop_at(ctx, "sfx/hatch", c, 0.6));
        }
        if let Some(c) = d.strongbox {
            if !self.carrying {
                s.push(Self::loop_at(ctx, "sfx/glint", c, 1.0));
            }
        }
        self.sounds = s;
        if self.shark.is_some() {
            let far = self.decks[self.deck].farthest(self.me, &[]);
            self.shark = Some(far);
            ctx.audio.set_position(self.shark_sound, Some(spot(far)));
        }
        ctx.audio.set_listener(spot(self.me), 0.0);
    }

    fn exits_line(&self) -> String {
        let names: Vec<String> = self
            .here()
            .exits(self.me)
            .iter()
            .map(|&d| DIRS[d].2.to_string())
            .collect();
        format!("Open {}.", crate::words::join_and(&names))
    }

    fn lose_breath(&mut self, s: f32) {
        self.breath = (self.breath - s).max(0.0);
    }

    fn swim(&mut self, ctx: &mut Ctx<Saltwake>, env: &mut Env, d: usize) {
        let deck = &self.decks[self.deck];
        if !deck.can(self.me, d) {
            ctx.audio.play("sfx/bump", Bus::EFFECTS);
            self.stroke = 0.35;
            return;
        }
        let to = (self.me.0 + DIRS[d].0, self.me.1 + DIRS[d].1);
        if deck.eels.contains(&to) {
            ctx.audio.play_at("sfx/eel", spot(to), Bus::EFFECTS);
            warn(ctx, format!("An eel holds the way {}.", DIRS[d].2));
            self.stroke = 0.5;
            return;
        }
        let tight = deck.tight[idx(to)];
        let mut t = 0.55 / (1.0 + env.skill("dive_skill"));
        if tight {
            t *= 1.6;
        }
        if self.carrying && !env.handling.winch {
            t *= 1.4;
        }
        self.stroke = t;
        self.me = to;
        ctx.audio.play("sfx/swim", Bus::EFFECTS);
        ctx.audio.set_listener(spot(to), 0.0);
        self.arrive(ctx, env, tight);
    }

    fn arrive(&mut self, ctx: &mut Ctx<Saltwake>, env: &mut Env, tight: bool) {
        let me = self.me;
        let deck = &mut self.decks[self.deck];
        let mut found = Vec::new();
        if let Some(i) = deck.caches.iter().position(|&(c, _)| c == me) {
            let (_, v) = deck.caches.remove(i);
            let v = if env.handling.winch { v + 1 } else { v };
            self.haul += v;
            self.caches += 1;
            ctx.audio.play("sfx/pickup", Bus::EFFECTS);
            found.push(format!("Salvage, worth {v}."));
        }
        if let Some(i) = deck.pockets.iter().position(|&c| c == me) {
            deck.pockets.remove(i);
            self.breath = self.breath_max;
            ctx.audio.play("sfx/air", Bus::EFFECTS);
            found.push("An air pocket. You breathe deep.".into());
        }
        if deck.strongbox == Some(me) && !self.carrying {
            self.carrying = true;
            ctx.audio.play("sfx/haul", Bus::EFFECTS);
            found.push(if env.handling.winch {
                "The strongbox. You clip it to the winch line; it rides up with you, weightless."
                    .into()
            } else {
                "The strongbox! Heavy. You will swim slower with it.".into()
            });
        }
        let up_here = deck.up == me;
        let down_here = deck.down == Some(me);
        let eel_near = deck.eels.iter().copied().find(|&e| {
            (0..4).any(|d| deck.open[idx(me)][d] && (me.0 + DIRS[d].0, me.1 + DIRS[d].1) == e)
        });
        if !found.is_empty() {
            // Rebuild the deck's sounds so taken things fall silent.
            self.sound_deck(ctx);
            call(ctx, Say::Find, found.join(" "));
        }
        if up_here {
            call(
                ctx,
                Say::Find,
                if self.deck == 0 {
                    "The anchor line. {Ascend} surfaces."
                } else {
                    "The hatch up."
                },
            );
        }
        if down_here {
            call(ctx, Say::Find, "A hatch down. {Descend} goes through.");
        }
        if tight {
            call(ctx, Say::Guide, "A tight squeeze.");
        }
        if let Some(e) = eel_near {
            if self.lunge.is_none() {
                self.lunge = Some((e, 0.9 * env.time));
                ctx.audio.play_at("sfx/eel", spot(e), Bus::EFFECTS);
            }
        }
        let exits = self.exits_line();
        call(ctx, Say::Guide, exits);
    }

    fn change_deck(&mut self, ctx: &mut Ctx<Saltwake>, down: bool) {
        self.deck = if down { self.deck + 1 } else { self.deck - 1 };
        self.deepest = self.deepest.max(self.deck);
        self.lunge = None;
        ctx.audio.play("sfx/hatch", Bus::EFFECTS);
        self.sound_deck(ctx);
        let last = self.deck + 1 == self.decks.len();
        let mut line = format!("Deck {} of {}.", self.deck + 1, self.decks.len());
        if down && last && !self.carrying {
            line.push_str(" The strongbox is somewhere on this deck.");
        }
        call(ctx, Say::Call, line);
        let exits = self.exits_line();
        call(ctx, Say::Guide, exits);
    }

    fn surface(&mut self, ctx: &mut Ctx<Saltwake>, env: &Env) -> Report {
        ctx.audio.play("sfx/splash", Bus::EFFECTS);
        let deepest = self.deepest as i64 + 1;
        let boss = matches!(self.contest, Contest::Boss(_) | Contest::Elite(_));
        if self.carrying {
            let mut r = Report::new(
                true,
                "You break the surface with the strongbox in your arms.",
            )
            .detail(format!(
                "{} caches besides, from {} decks down.",
                self.caches, deepest
            ))
            .renown(2)
            .stat("dives_completed", 1)
            .best("deepest_dive", deepest, false);
            r.salvage = self.haul + (10.0 * env.difficulty).round() as i32;
            return r;
        }
        if !boss && self.caches >= 2 {
            let mut r = Report::new(
                true,
                format!("Up the line with {} caches. A fair haul.", self.caches),
            )
            .renown(1)
            .stat("dives_completed", 1)
            .best("deepest_dive", deepest, false);
            r.salvage = self.haul;
            return r;
        }
        let mut r = Report::new(false, "You surface light-handed.");
        r.salvage = self.haul;
        r
    }

    fn step_shark(&mut self, ctx: &mut Ctx<Saltwake>, env: &mut Env, dt: f32) {
        self.shark_in -= dt;
        if self.shark_in > 0.0 {
            return;
        }
        let Some(at) = self.shark else {
            let far = self.here().farthest(self.me, &[]);
            self.shark = Some(far);
            self.shark_sound = Self::loop_at(ctx, "sfx/swim", far, 1.0);
            warn(ctx, "A long shape slides into the wreck behind you.");
            self.shark_in = 1.6;
            return;
        };
        self.shark_in = (1.5 / env.difficulty).max(0.8);
        let deck = &self.decks[self.deck];
        if deck.tight[idx(self.me)] {
            // It cannot follow; it circles where it is.
            return;
        }
        // One step along the shortest open way to you.
        let from_me = deck.distances(self.me, true);
        let next = (0..4)
            .filter(|&d| deck.can(at, d))
            .map(|d| (at.0 + DIRS[d].0, at.1 + DIRS[d].1))
            .filter(|&n| from_me[idx(n)] >= 0 && !deck.tight[idx(n)])
            .min_by_key(|&n| from_me[idx(n)]);
        if let Some(n) = next {
            self.shark = Some(n);
            ctx.audio.set_position(self.shark_sound, Some(spot(n)));
            if n == self.me {
                ctx.audio.play("sfx/bite", Bus::EFFECTS);
                env.hit(ctx, 1.0);
                if self.shark_skin {
                    warn(ctx, "The shark strikes and slides off your shark skin.");
                } else {
                    self.lose_breath(8.0);
                    warn(ctx, "The shark hits you. You lose air in a burst.");
                }
                let far = self.here().farthest(self.me, &[]);
                self.shark = Some(far);
                ctx.audio.set_position(self.shark_sound, Some(spot(far)));
                self.shark_in = 4.0;
            }
        }
    }

    fn step_collapse(&mut self, ctx: &mut Ctx<Saltwake>, env: &mut Env, dt: f32) {
        if let Some(cr) = &mut self.creak {
            cr.left -= dt;
            if cr.left > 0.0 {
                return;
            }
            let (cell, dir) = (cr.cell, cr.dir);
            self.creak = None;
            let other = (cell.0 + DIRS[dir].0, cell.1 + DIRS[dir].1);
            let p = (
                (pos(cell).0 + pos(other).0) / 2.0,
                (pos(cell).1 + pos(other).1) / 2.0,
            );
            ctx.audio.play_at("sfx/collapse", helm::at(p), Bus::EFFECTS);
            ctx.rumble(hearken::rumble::Effect::thump(0.5));
            let deck = &mut self.decks[self.deck];
            deck.set(cell, dir, false);
            if !deck.connected() {
                deck.set(cell, dir, true);
            }
            if self.me == cell || self.me == other {
                env.hit(ctx, 2.0);
                self.lose_breath(5.0);
                warn(ctx, "Timber comes down across you.");
            }
            return;
        }
        self.collapse_in -= dt;
        if self.collapse_in > 0.0 {
            return;
        }
        self.collapse_in = (11.0 / env.difficulty).max(6.0);
        // A passage near you that can fall without sealing anything off.
        let deck = &self.decks[self.deck];
        let mut options = Vec::new();
        for y in 0..H {
            for x in 0..W {
                let c = (x, y);
                if (c.0 - self.me.0).abs() + (c.1 - self.me.1).abs() > 3 {
                    continue;
                }
                for d in [0, 1] {
                    if deck.can(c, d) {
                        options.push((c, d));
                    }
                }
            }
        }
        let i = env.run.rng.below(options.len());
        if let Some(&(cell, dir)) = options.get(i) {
            let other = (cell.0 + DIRS[dir].0, cell.1 + DIRS[dir].1);
            ctx.audio.play_at("sfx/creak", spot(other), Bus::EFFECTS);
            self.creak = Some(Creak {
                cell,
                dir,
                left: 3.0 * env.time,
            });
            if self.me == cell || self.me == other {
                warn(ctx, "The timbers right over you groan. Move!");
            } else if self.hazard_sense {
                call(
                    ctx,
                    Say::Warn,
                    format!("Timbers failing, {}.", offset(self.me, other)),
                );
            }
        }
    }

    fn step_leviathan(&mut self, ctx: &mut Ctx<Saltwake>, env: &mut Env, dt: f32) {
        if self.pass > 0.0 {
            self.pass -= dt;
            if self.pass <= 0.0 {
                ctx.rumble(hearken::rumble::Effect::thump(1.0));
                if self.here().tight[idx(self.me)] {
                    call(
                        ctx,
                        Say::Call,
                        "It passes. The wreck shudders, but the narrow space held you.",
                    );
                } else {
                    env.hit(ctx, 3.0);
                    self.lose_breath(10.0);
                    warn(
                        ctx,
                        "The leviathan rolls the wreck. You are thrown against the hull.",
                    );
                }
            }
            return;
        }
        self.leviathan_in -= dt;
        if self.leviathan_in > 0.0 {
            return;
        }
        self.leviathan_in = (26.0 / env.difficulty).max(14.0);
        self.pass = 5.0 * env.time;
        let side = if env.run.rng.chance(0.5) { -20.0 } else { 45.0 };
        ctx.audio
            .play_at("sfx/leviathan", Vec3::new(side, 15.0, 0.0), Bus::EFFECTS);
        warn(ctx, "The leviathan is turning back. Find a tight space.");
    }
}

impl Play for Dive {
    fn title(&self) -> String {
        match self.contest {
            Contest::Elite(e) => e.name().into(),
            Contest::Boss(b) => b.title().into(),
            _ => "Wreck dive".into(),
        }
    }

    fn intro(&self) -> String {
        let extra = match self.contest {
            Contest::Elite(Elite::SandbarShark) => {
                " A shark hunts the wreck. It cannot follow you into tight squeezes, and it will come at you through the open compartments."
            }
            Contest::Elite(Elite::CollapsingHulk) => {
                " The hulk is falling in. Timbers creak before they fall: get out from under them, and expect passages to close."
            }
            Contest::Boss(Boss::Leviathan) => {
                " The leviathan nests in this wreck. When it turns back, get into a tight squeeze before it rolls the hull. You need the strongbox."
            }
            _ => " Bring up the strongbox, or at least two caches.",
        };
        format!(
            "A wreck of {} decks. Salvage glints, air pockets bubble, eels hiss from dead ends, and the hatch down knocks. Your breath runs out in about {:.0} seconds; air pockets fill it.{extra}",
            self.decks.len(),
            self.breath_max
        )
    }

    fn controls(&self) -> String {
        "{Up}, {Right}, {Down} and {Left} swim one compartment north, east, south or west; north is towards the bow. {Descend} goes through a hatch. {Ascend} goes back up, or surfaces at the anchor line. {Act} feels around.".into()
    }

    fn music(&self) -> &'static str {
        match self.contest {
            Contest::Boss(b) => b.music(),
            _ => "music/beneath",
        }
    }

    fn bed(&self) -> &'static str {
        "amb/underwater"
    }

    fn begin(&mut self, ctx: &mut Ctx<Saltwake>, _env: &mut Env) {
        self.sound_deck(ctx);
        call(
            ctx,
            Say::Call,
            format!("Down the line. Deck 1 of {}.", self.decks.len()),
        );
        let exits = self.exits_line();
        call(ctx, Say::Guide, exits);
    }

    fn input(&mut self, ctx: &mut Ctx<Saltwake>, env: &mut Env, action: Control) {
        match action {
            Control::Act => {
                let mut parts = vec![format!("Deck {} of {}.", self.deck + 1, self.decks.len())];
                if self.here().tight[idx(self.me)] {
                    parts.push("A tight squeeze.".into());
                }
                parts.push(self.exits_line());
                answer(ctx, parts.join(" "));
            }
            Control::Descend => {
                if self.here().down == Some(self.me) {
                    self.change_deck(ctx, true);
                } else {
                    answer(ctx, "No hatch down here.");
                }
            }
            Control::Ascend => {
                if self.here().up != self.me {
                    answer(ctx, "No way up here.");
                } else if self.deck > 0 {
                    self.change_deck(ctx, false);
                } else {
                    // Surfacing ends the dive on the next frame.
                    self.breath = -1.0;
                }
            }
            a => {
                let d = match a {
                    Control::Up => 0,
                    Control::Right => 1,
                    Control::Down => 2,
                    Control::Left => 3,
                    _ => return,
                };
                if self.stroke <= 0.0 {
                    self.swim(ctx, env, d);
                }
            }
        }
    }

    fn tick(&mut self, ctx: &mut Ctx<Saltwake>, env: &mut Env, dt: f32) -> Option<Report> {
        if self.breath < 0.0 {
            return Some(self.surface(ctx, env));
        }
        self.stroke -= dt;
        if self.stroke <= 0.0 {
            let held = [Control::Up, Control::Right, Control::Down, Control::Left]
                .iter()
                .position(|&c| ctx.action_held(c));
            if let Some(d) = held {
                self.swim(ctx, env, d);
            }
        }
        let rate = if self.carrying && !env.handling.winch {
            1.25
        } else {
            1.0
        };
        self.lose_breath(dt * rate);
        if let Some((e, t)) = &mut self.lunge {
            *t -= dt;
            if *t <= 0.0 {
                let e = *e;
                self.lunge = None;
                let deck = &self.decks[self.deck];
                let adjacent = (0..4).any(|d| {
                    deck.can(self.me, d) && (self.me.0 + DIRS[d].0, self.me.1 + DIRS[d].1) == e
                });
                if adjacent {
                    ctx.audio.play_at("sfx/bite_eel", spot(e), Bus::EFFECTS);
                    if self.shark_skin {
                        call(ctx, Say::Call, "The eel's teeth skid off your shark skin.");
                    } else {
                        self.lose_breath(6.0);
                        warn(ctx, "The eel bites. You gasp out air.");
                    }
                }
            }
        }
        if self.shark_in < f32::MAX {
            self.step_shark(ctx, env, dt);
        }
        if self.collapse_in < f32::MAX {
            self.step_collapse(ctx, env, dt);
        }
        if self.leviathan_in < f32::MAX {
            self.step_leviathan(ctx, env, dt);
        }
        if self.breath < 15.0 {
            self.heart -= dt;
            if self.heart <= 0.0 {
                ctx.audio.play("sfx/heartbeat", Bus::EFFECTS);
                self.heart = 0.4 + self.breath / 15.0 * 0.6;
            }
            if self.breath + dt >= 15.0 {
                warn(ctx, "Breath running out.");
            }
        }
        if self.breath <= 0.0 {
            env.hit(ctx, 2.0);
            let mut r = Report::new(
                false,
                "The dark closes in. Your crew hauls you up the line, blue-lipped.",
            )
            .detail("Half of what you carried slipped away.");
            r.salvage = self.haul / 2;
            return Some(r);
        }
        None
    }

    fn status(&self, env: &Env) -> String {
        format!(
            "Deck {} of {}. Breath {:.0} seconds. {} caches, worth {}.{} Hull {}.",
            self.deck + 1,
            self.decks.len(),
            self.breath.max(0.0),
            self.caches,
            self.haul,
            if self.carrying {
                " Carrying the strongbox."
            } else {
                ""
            },
            env.run.hull
        )
    }

    fn compass(&self, _env: &Env) -> String {
        let d = self.here();
        let mut parts = vec![self.exits_line()];
        let up = if self.deck == 0 {
            "The anchor line"
        } else {
            "The hatch up"
        };
        parts.push(format!("{up}, {}.", offset(self.me, d.up)));
        if let Some(c) = d.down {
            parts.push(format!("The hatch down, {}.", offset(self.me, c)));
        }
        parts.join(" ")
    }

    fn advice(&self, env: &Env) -> String {
        let d = self.here();
        let me = self.me;
        // Seconds a stroke takes, and breath spent on each.
        let slow = self.carrying && !env.handling.winch;
        let stroke = 0.55 / (1.0 + env.skill("dive_skill")) * if slow { 1.4 } else { 1.0 };
        let rate = if slow { 1.25 } else { 1.0 };
        // Compartments back to the anchor line, through every deck above.
        let mut home = d.route(me, d.up).map_or(99, |r| r.0);
        for k in 0..self.deck {
            let above = &self.decks[k];
            if let Some(down) = above.down {
                home += above.route(down, above.up).map_or(99, |r| r.0);
            }
        }
        let need = home as f32 * stroke * rate * 1.3 + 4.0;
        let way = |what: &str, to: Cell| -> String {
            match d.route(me, to) {
                Some((0, _)) => format!("You are at {what}."),
                Some((n, k)) => format!(
                    "{} is {} away. Swim {} first.",
                    crate::words::sentence(what),
                    crate::words::count(n as i64, "compartment", "compartments"),
                    DIRS[k].2
                ),
                None => format!("No open way to {what} from here."),
            }
        };
        let up_name = if self.deck == 0 {
            "the anchor line"
        } else {
            "the hatch up"
        };
        let up_key = if d.up == me {
            if self.deck == 0 {
                " {Ascend} surfaces."
            } else {
                " {Ascend} climbs."
            }
        } else {
            ""
        };
        let breath = format!("{:.0} seconds of breath.", self.breath.max(0.0));
        if self.breath < need {
            let pocket = d
                .pockets
                .iter()
                .filter_map(|&c| d.route(me, c).map(|r| (r.0, c)))
                .min_by_key(|r| r.0);
            if let Some((n, c)) = pocket {
                if n < d.route(me, d.up).map_or(99, |r| r.0) {
                    return format!(
                        "{breath} Not enough to get home. {}",
                        way("the nearest air pocket", c)
                    );
                }
            }
            return format!("{breath} Head home now. {}{up_key}", way(up_name, d.up));
        }
        if self.carrying {
            return format!(
                "{breath} You have the strongbox: take it home. {}{up_key}",
                way(up_name, d.up)
            );
        }
        if let Some(c) = d.strongbox {
            return format!(
                "{breath} The strongbox is on this deck. {}",
                way("the strongbox", c)
            );
        }
        if let Some(c) = d.down {
            let mut s = format!(
                "{breath} The strongbox is deeper. {}",
                way("the hatch down", c)
            );
            if d.down == Some(me) {
                s.push_str(" {Descend} goes through.");
            }
            return s;
        }
        format!("{breath} {}{up_key}", way(up_name, d.up))
    }

    fn sonar(&mut self, ctx: &mut Ctx<Saltwake>, env: &mut Env) {
        ctx.audio.play("sfx/ping", Bus::EFFECTS);
        let d = self.here();
        let me = self.me;
        let mut parts = Vec::new();
        if let Some(c) = d.strongbox {
            if !self.carrying {
                parts.push(format!("the strongbox, {}", offset(me, c)));
            }
        }
        for &(c, _) in &d.caches {
            parts.push(format!("salvage, {}", offset(me, c)));
        }
        for &c in &d.pockets {
            parts.push(format!("air, {}", offset(me, c)));
        }
        if self.hazard_sense || env.flare > 0.0 {
            for &c in &d.eels {
                parts.push(format!("an eel, {}", offset(me, c)));
            }
        }
        if let Some(s) = self.shark {
            parts.push(format!("the shark, {}", offset(me, s)));
        }
        if parts.is_empty() {
            answer(ctx, "Nothing left on this deck but water.");
        } else {
            answer(ctx, crate::words::sentence(&crate::words::join_and(&parts)));
        }
    }

    fn use_item(&mut self, ctx: &mut Ctx<Saltwake>, env: &mut Env, item: Item) -> bool {
        match item {
            Item::AirBladder => {
                self.breath = (self.breath + 12.0).min(self.breath_max + 12.0);
                ctx.say(format!(
                    "You breathe from the bladder. {:.0} seconds of breath.",
                    self.breath
                ));
                true
            }
            Item::Flare => {
                env.flare = 30.0;
                ctx.say("The flare lights the deck red. Every eel shows on your listen for half a minute.");
                true
            }
            _ => false,
        }
    }

    fn end(&mut self, ctx: &mut Ctx<Saltwake>) {
        for s in self.sounds.drain(..) {
            ctx.audio.stop(s, 300);
        }
        ctx.audio.stop(self.shark_sound, 300);
    }

    fn draw(&self, _env: &Env, s: &mut Scene) {
        s.rect(0.0, 0.0, 1000.0, 600.0, [8, 24, 40]);
        let v = View::fit(&[pos((0, 0)), pos((W - 1, H - 1))], SPACING);
        let d = self.here();
        let half = SPACING / 2.0;
        let wall = [90, 110, 120];
        for y in 0..H {
            for x in 0..W {
                let c = (x, y);
                let p = pos(c);
                if d.tight[idx(c)] {
                    v.dot(s, p, 4.0, helm::ROCK);
                }
                // North and east walls of each compartment; the edges of
                // the deck close the rest.
                if !d.can(c, 0) {
                    s.line(
                        v.pt((p.0 - half, p.1 + half)),
                        v.pt((p.0 + half, p.1 + half)),
                        3.0,
                        wall,
                    );
                }
                if !d.can(c, 1) {
                    s.line(
                        v.pt((p.0 + half, p.1 - half)),
                        v.pt((p.0 + half, p.1 + half)),
                        3.0,
                        wall,
                    );
                }
                if y == 0 {
                    s.line(
                        v.pt((p.0 - half, p.1 - half)),
                        v.pt((p.0 + half, p.1 - half)),
                        3.0,
                        wall,
                    );
                }
                if x == 0 {
                    s.line(
                        v.pt((p.0 - half, p.1 - half)),
                        v.pt((p.0 - half, p.1 + half)),
                        3.0,
                        wall,
                    );
                }
            }
        }
        for &(c, _) in &d.caches {
            v.dot(s, pos(c), 7.0, helm::MARK);
        }
        for &c in &d.pockets {
            v.dot(s, pos(c), 7.0, [170, 220, 255]);
        }
        for &c in &d.eels {
            v.dot(s, pos(c), 7.0, helm::RIVAL);
        }
        if let Some(c) = d.strongbox {
            if !self.carrying {
                v.dot(s, pos(c), 11.0, helm::MARK);
                v.tag(s, pos(c), "strongbox", helm::MARK);
            }
        }
        v.tag(
            s,
            pos(d.up),
            if self.deck == 0 { "line" } else { "up" },
            helm::GOOD,
        );
        if let Some(c) = d.down {
            v.tag(s, pos(c), "down", helm::GOOD);
        }
        if let Some(c) = self.shark {
            v.dot(s, pos(c), 10.0, helm::RIVAL);
        }
        v.dot(s, pos(self.me), 9.0, helm::YOU);
        let bar = (self.breath / self.breath_max).clamp(0.0, 1.0);
        s.rect(20.0, 570.0, 300.0 * bar, 12.0, helm::GOOD);
    }
}
