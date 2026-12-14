//! Scripted players that play each contest the way a careful listener
//! would: only from what the game says when asked (C, S, T) and the calls
//! it makes. They are not perfect players. The win rates they reach are
//! checked against a floor for everyday contests and a ceiling for the hard
//! ones, so tuning changes that make a contest unwinnable or trivial fail
//! here.

mod common;

use std::collections::{BTreeSet, HashMap, VecDeque};

use hearken::{Headless, InputEvent, Key};
use saltwake::run::{Boss, Contest, Elite, Kind, Sea};
use saltwake::Saltwake;

const DT: f64 = 1.0 / 30.0;

struct Bot {
    h: Headless<Saltwake>,
    held: Vec<Key>,
}

impl Bot {
    fn new(contest: Contest, vessel: &str, seed: u64, region: usize) -> Bot {
        let h = // The bots read distances in metres.
        common::start_with_units(contest, vessel, seed, region, Sea::Chop, false);
        Bot {
            h,
            held: Vec::new(),
        }
    }

    fn done(&self) -> bool {
        self.h.app.top_name() != "activity" || self.h.phase() == Some("done")
    }

    /// Everything said since the last call, events and answers alike.
    fn heard(&mut self) -> Vec<String> {
        let lines: Vec<String> = std::mem::take(&mut self.h.app.ctx.transcript)
            .into_iter()
            .map(|l| l.strip_prefix("[event] ").map(str::to_string).unwrap_or(l))
            .collect();
        if std::env::var("BOT_DEBUG").is_ok() {
            for l in &lines {
                eprintln!("  | {l}");
            }
        }
        lines
    }

    fn hold(&mut self, key: Key, on: bool) {
        let is = self.held.contains(&key);
        if on && !is {
            self.held.push(key);
            self.h.send(InputEvent::key(key));
        } else if !on && is {
            self.held.retain(|k| *k != key);
            self.h.send(InputEvent::key_up(key));
        }
    }

    fn tap(&mut self, key: Key) {
        self.h.send(InputEvent::key(key));
        self.h.send(InputEvent::key_up(key));
    }

    /// Asks with a key and returns the answer.
    fn ask(&mut self, key: Key) -> String {
        self.heard();
        self.tap(key);
        self.h.frame(DT);
        self.heard().join(" ")
    }

    fn run(&mut self, seconds: f64) {
        for _ in 0..(seconds / DT) as usize {
            self.h.frame(DT);
            if self.done() {
                return;
            }
        }
    }

    fn won(&mut self) -> bool {
        if self.h.app.top_name() == "activity" {
            // The report is handed over on Enter.
            self.h.press(Key::Return);
            self.h.frame(DT);
        }
        self.h
            .app
            .ctx
            .game
            .report
            .as_ref()
            .is_some_and(|r| r.success)
    }
}

/// Every "at 2 o'clock, 30 metres" style place in a line, in order, as
/// (hour offset -5 to 6, metres).
fn places(line: &str) -> Vec<(i32, f32)> {
    let mut out = Vec::new();
    let mut rest = line;
    loop {
        let found = [("dead ahead", 0), ("behind you", 6), (" o'clock", 99)]
            .iter()
            .filter_map(|&(pat, h)| rest.find(pat).map(|i| (i, pat, h)))
            .min_by_key(|x| x.0);
        let Some((i, pat, mut hour)) = found else {
            break;
        };
        if hour == 99 {
            let digits: String = rest[..i]
                .chars()
                .rev()
                .take_while(|c| c.is_ascii_digit())
                .collect();
            hour = digits
                .chars()
                .rev()
                .collect::<String>()
                .parse()
                .unwrap_or(0);
        }
        let after = &rest[i + pat.len()..];
        let metres = after
            .trim_start_matches(", ")
            .split(' ')
            .next()
            .and_then(|n| n.parse::<f32>().ok())
            .unwrap_or(0.0);
        out.push((if hour > 6 { hour - 12 } else { hour }, metres));
        rest = after;
    }
    out
}

/// Steers towards an hour offset: hold the side it is on.
fn steer(b: &mut Bot, hour: i32) {
    b.hold(Key::Left, hour < 0);
    b.hold(Key::Right, hour > 0);
}

/// Throttle towards a fraction by tapping up or down against the spoken
/// throttle percentage.
fn throttle(b: &mut Bot, line: &str, want: f32) {
    let pct = line
        .split("throttle ")
        .nth(1)
        .and_then(|s| s.split(' ').next())
        .and_then(|n| n.parse::<f32>().ok())
        .unwrap_or(0.0)
        / 100.0;
    b.hold(Key::Up, pct < want - 0.05);
    b.hold(Key::Down, pct > want + 0.05);
}

/// Races, slaloms, salvage and storms: aim at the place the compass names
/// (`pick` chooses which), at full or careful throttle, and answer calls.
fn helm(
    b: &mut Bot,
    seconds: f64,
    mut on_call: impl FnMut(&mut Bot, &str),
    pick: impl Fn(&[(i32, f32)], &str) -> Option<(i32, f32)>,
    slow_near: f32,
    boost: bool,
) {
    let mut t = 0.0;
    let mut boosted = -10.0;
    while t < seconds && !b.done() {
        let line = b.ask(Key::C);
        let target = pick(&places(&line), &line);
        let mut pulse = 6;
        match target {
            Some((hour, m)) => {
                steer(b, hour);
                // A small correction is a short touch of the rudder.
                pulse = 6;
                let want = if m < slow_near && hour.abs() <= 1 {
                    0.2
                } else if hour.abs() >= 4 {
                    0.5
                } else {
                    1.0
                };
                throttle(b, &line, want);
                if boost && hour == 0 && m > 50.0 && t - boosted > 4.5 {
                    boosted = t;
                    b.tap(Key::Space);
                }
            }
            None => steer(b, 0),
        }
        for f in 0..6 {
            if f == pulse {
                steer(b, 0);
            }
            b.h.frame(DT);
            let calls = b.heard();
            for c in &calls {
                on_call(b, c);
            }
            if b.done() {
                break;
            }
        }
        t += 7.0 * DT;
    }
}

fn last(p: &[(i32, f32)], _: &str) -> Option<(i32, f32)> {
    p.last().copied()
}

fn play_race(b: &mut Bot) {
    helm(b, 300.0, |_, _| {}, last, 0.0, true);
}

fn play_slalom(b: &mut Bot) {
    helm(
        b,
        200.0,
        |b, c| {
            if c.starts_with("Crest") {
                b.tap(Key::Space);
            }
        },
        last,
        0.0,
        false,
    );
}

fn play_salvage(b: &mut Bot) {
    helm(b, 200.0, |_, _| {}, last, 18.0, false);
}

fn play_storm(b: &mut Bot) {
    // Head for the goal, but turn to meet each swell and brace as it lands.
    let mut swell: Option<(i32, f64)> = None;
    let mut t = 0.0;
    while t < 400.0 && !b.done() {
        let line = b.ask(Key::C);
        let p = places(&line);
        // The compass names the goal first, then a swell coming.
        let goal = p.first().copied();
        match line
            .split("Swell coming ")
            .nth(1)
            .and_then(|s| places(s).first().copied())
        {
            Some((h, _)) => swell = Some((h, swell.map_or(t, |s| s.1))),
            None => swell = None,
        }
        // Meet a swell on the bow or the beam; one from astern, ride out.
        let mut aim = match swell {
            Some((hour, _)) if hour.abs() <= 4 => Some((hour, 0.0)),
            _ => goal,
        };
        // Listen for rocks close ahead and steer off them.
        let around = b.ask(Key::S);
        for part in around.split(". ") {
            let lower = part.to_lowercase();
            if lower.starts_with("rocks")
                || lower.starts_with("the spout")
                || lower.starts_with("the undertow")
            {
                if let Some(&(h, m)) = places(part).first() {
                    let near = if lower.starts_with("rocks") {
                        25.0
                    } else {
                        45.0
                    };
                    if m < near && h.abs() <= 2 {
                        aim = Some((if h <= 0 { 3 } else { -3 }, 0.0));
                    }
                }
            }
        }
        if let Some((hour, _)) = aim {
            steer(b, hour);
            throttle(b, &line, if swell.is_some() { 0.4 } else { 0.8 });
        }
        for _ in 0..4 {
            b.h.frame(DT);
            for c in b.heard() {
                if c.starts_with("Swell") || c.starts_with("Big swell") {
                    let h = places(&c).first().map(|x| x.0).unwrap_or(0);
                    swell = Some((h, t));
                }
                if c.starts_with("Over the top")
                    || c.starts_with("Broadside")
                    || c.starts_with("Pooped")
                {
                    swell = None;
                }
            }
            if let Some((h, since)) = swell {
                // Re-read the swell's side as the boat turns.
                if t - since > 1.6 {
                    b.tap(Key::Space);
                }
                let _ = h;
            }
            if b.done() {
                break;
            }
        }
        t += 6.0 * DT;
    }
}

fn play_rescue(b: &mut Bot) {
    let mut t = 0.0;
    while t < 400.0 && !b.done() {
        let status = b.ask(Key::T);
        let full = status
            .split(" aboard of ")
            .next()
            .and_then(|s| s.rsplit(' ').next())
            .and_then(|n| n.parse::<u32>().ok())
            .zip(
                status
                    .split(" aboard of ")
                    .nth(1)
                    .and_then(|s| s.split(' ').next())
                    .and_then(|n| n.parse::<u32>().ok()),
            )
            .is_some_and(|(a, s)| a >= s);
        let in_water = !status.contains(", 0 in the water");
        let line = b.ask(Key::C);
        let p = places(&line);
        let target = if full || !in_water || p.len() < 2 {
            p.last().copied()
        } else {
            p.first().copied()
        };
        if let Some((hour, m)) = target {
            steer(b, hour);
            let knots: f32 = line
                .split(" knots")
                .next()
                .and_then(|s| s.rsplit(' ').next())
                .and_then(|n| n.parse().ok())
                .unwrap_or(0.0);
            let hauling = !full && in_water && m <= 5.0;
            if hauling {
                b.hold(Key::Up, false);
                b.hold(Key::Down, knots >= 4.0);
                b.hold(Key::Space, knots < 4.0);
            } else {
                b.hold(Key::Space, false);
                let want = if !full && in_water && m < 20.0 {
                    0.15
                } else if hour.abs() >= 4 {
                    0.4
                } else {
                    0.9
                };
                throttle(b, &line, want);
            }
        }
        b.run(5.0 * DT);
        t += 7.0 * DT;
    }
}

fn play_fishing(b: &mut Bot) {
    let mut t = 0.0;
    let mut run: i32 = 0;
    while t < 240.0 && !b.done() {
        // Point the rod at the nearest school.
        let line = b.ask(Key::C);
        let mut best: Option<(f32, f32)> = None;
        for part in line.split(". ") {
            let deg = if part.contains("straight down the rod") {
                Some(0.0)
            } else {
                part.split(" degrees ")
                    .next()
                    .and_then(|s| s.rsplit(' ').next())
                    .and_then(|n| n.parse::<f32>().ok())
                    .map(|d| if part.contains("degrees left") { -d } else { d })
            };
            let m = part
                .split(", ")
                .last()
                .and_then(|s| s.split(' ').next())
                .and_then(|n| n.parse::<f32>().ok());
            if let (Some(d), Some(m)) = (deg, m) {
                if best.is_none_or(|b| m < b.1) {
                    best = Some((d, m));
                }
            }
        }
        let Some((deg, metres)) = best else { break };
        if deg.abs() > 8.0 {
            let key = if deg > 0.0 { Key::Right } else { Key::Left };
            b.hold(key, true);
            b.run((deg.abs() / 70.0) as f64);
            b.hold(key, false);
            t += (deg.abs() / 70.0) as f64;
            continue;
        }
        // Cast: 8 metres plus 40 per second-and-a-third held.
        let hold = (((metres - 8.0) / 40.0).clamp(0.0, 1.0) * 1.3) as f64;
        b.hold(Key::Space, true);
        b.run(hold);
        b.hold(Key::Space, false);
        b.run(DT * 2.0);
        // Wait for the bite.
        let mut hooked = false;
        for _ in 0..(25.0 / DT) as usize {
            b.h.frame(DT);
            t += DT;
            if b.heard().iter().any(|c| c.starts_with("Bite")) {
                b.run(0.15);
                b.tap(Key::Space);
                b.h.frame(DT);
                hooked = b
                    .heard()
                    .iter()
                    .any(|c| c.contains("Hooked") || c.contains("It is him"));
                break;
            }
        }
        if !hooked {
            continue;
        }
        // The fight.
        for _ in 0..(90.0 / DT / 6.0) as usize {
            let s = b.ask(Key::T);
            if !s.starts_with("Fighting") {
                break;
            }
            let tension: f32 = s
                .split("tension ")
                .nth(1)
                .and_then(|x| x.split(' ').next())
                .and_then(|n| n.parse().ok())
                .unwrap_or(50.0);
            b.hold(Key::Up, tension < 75.0);
            b.hold(Key::Down, tension > 90.0);
            b.hold(Key::Left, run > 0);
            b.hold(Key::Right, run < 0);
            for _ in 0..5 {
                b.h.frame(DT);
                for c in b.heard() {
                    if c.starts_with("Runs left") {
                        run = -1;
                    } else if c.starts_with("Runs right") {
                        run = 1;
                    } else if c.starts_with("Runs deep") {
                        run = 0;
                    } else if c.starts_with("Line creaking") {
                        b.hold(Key::Up, false);
                        b.hold(Key::Down, true);
                    }
                }
            }
            t += 6.0 * DT;
            if b.done() {
                break;
            }
        }
        for k in [Key::Up, Key::Down, Key::Left, Key::Right] {
            b.hold(k, false);
        }
        run = 0;
    }
}

/// The dive: map each deck from the exits Space reads, and head for the
/// compass's hatch (or the sonar's strongbox) through what is known.
fn play_dive(b: &mut Bot) {
    type Cell = (i32, i32);
    let dirs: [(Key, (i32, i32), &str); 4] = [
        (Key::Up, (0, 1), "north"),
        (Key::Right, (1, 0), "east"),
        (Key::Down, (0, -1), "south"),
        (Key::Left, (-1, 0), "west"),
    ];
    let offset = |s: &str| -> Option<Cell> {
        let s = s
            .split(['.', ','])
            .find(|p| !p.trim().is_empty())
            .unwrap_or("");
        if s.trim_start().starts_with("right here") {
            return Some((0, 0));
        }
        let mut c = (0, 0);
        let mut any = false;
        for part in s.split(" and ") {
            let mut w = part.split_whitespace();
            let (Some(n), Some(d)) = (w.next().and_then(|n| n.parse::<i32>().ok()), w.next())
            else {
                continue;
            };
            any = true;
            match d.trim_end_matches(['.', ',']) {
                "north" => c.1 += n,
                "south" => c.1 -= n,
                "east" => c.0 += n,
                "west" => c.0 -= n,
                _ => {}
            }
        }
        any.then_some(c)
    };
    let mut deck = 0;
    let mut me: Cell = (0, 0);
    let mut open: HashMap<Cell, Vec<usize>> = HashMap::new();
    let mut carrying = false;
    let mut blocked: BTreeSet<(Cell, usize)> = BTreeSet::new();
    let mut steps = 0;
    while steps < 600 && !b.done() {
        steps += 1;
        let feel = b.ask(Key::Space);
        let now_deck: usize = feel
            .split("Deck ")
            .nth(1)
            .and_then(|s| s.split(' ').next())
            .and_then(|n| n.parse().ok())
            .unwrap_or(deck + 1)
            - 1;
        if now_deck != deck {
            deck = now_deck;
            open.clear();
            blocked.clear();
            me = (0, 0);
        }
        let exits: Vec<usize> = (0..4).filter(|&i| feel.contains(dirs[i].2)).collect();
        let status = b.ask(Key::T);
        carrying |= status.contains("Carrying the strongbox");
        let compass = b.ask(Key::C);
        let sonar = b.ask(Key::S);
        // Where you are, from the way back up: the line or hatch is fixed.
        let up_name = if deck == 0 {
            "The anchor line"
        } else {
            "The hatch up"
        };
        if let Some(o) = compass
            .split(up_name)
            .nth(1)
            .and_then(|s| offset(s.trim_start_matches(", ")))
        {
            me = (-o.0, -o.1);
        }
        let ex: Vec<usize> = exits
            .into_iter()
            .filter(|&i| !blocked.contains(&(me, i)))
            .collect();
        open.insert(me, ex);
        let air = status
            .split("Breath ")
            .nth(1)
            .and_then(|s| s.split(' ').next())
            .and_then(|n| n.parse::<f32>().ok())
            .unwrap_or(99.0);
        // Where to go: up when carrying, the strongbox when it is here, an
        // air pocket when low, else the hatch down.
        let find = |text: &str, what: &str| {
            text.to_lowercase()
                .split(&what.to_lowercase())
                .nth(1)
                .and_then(|s| offset(s.trim_start_matches(", ")))
        };
        let goal = if carrying {
            find(
                &compass,
                if deck == 0 {
                    "The anchor line"
                } else {
                    "The hatch up"
                },
            )
        } else if let Some(c) = find(&sonar, "the strongbox") {
            Some(c)
        } else if air < 30.0 && sonar.to_lowercase().contains("air, ") {
            find(&sonar, "air")
        } else {
            find(&compass, "The hatch down")
        };
        let Some(goal) = goal else { break };
        let goal = (me.0 + goal.0, me.1 + goal.1);
        if goal == me {
            if carrying {
                b.tap(Key::PageUp);
            } else {
                b.tap(Key::PageDown);
            }
            b.run(0.4);
            continue;
        }
        // Breadth-first through known passages to the goal, or to the
        // unexplored place nearest it.
        let mut prev: HashMap<Cell, (Cell, usize)> = HashMap::new();
        let mut q = VecDeque::from([me]);
        let mut seen = BTreeSet::from([me]);
        let mut best = (me, i32::MAX);
        while let Some(c) = q.pop_front() {
            let d = (c.0 - goal.0).abs() + (c.1 - goal.1).abs();
            let explored = open.contains_key(&c);
            if c == goal || (!explored && d < best.1) {
                best = (c, if c == goal { -1 } else { d });
                if c == goal {
                    break;
                }
            }
            if let Some(ex) = open.get(&c) {
                for &i in ex {
                    let n = (c.0 + dirs[i].1 .0, c.1 + dirs[i].1 .1);
                    if seen.insert(n) {
                        prev.insert(n, (c, i));
                        q.push_back(n);
                    }
                }
            }
        }
        let mut c = best.0;
        let mut first = None;
        while c != me {
            let (p, i) = prev[&c];
            first = Some(i);
            c = p;
        }
        let Some(i) = first else { break };
        if std::env::var("BOT_DEBUG").is_ok() {
            eprintln!(
                "  * at {me:?} goal {goal:?} via {:?} going {}",
                best.0, dirs[i].2
            );
        }
        b.tap(dirs[i].0);
        b.h.frame(DT);
        let said = b.heard().join(" ");
        if said.contains("An eel holds") {
            // Treat the way as closed.
            blocked.insert((me, i));
            if let Some(ex) = open.get_mut(&me) {
                ex.retain(|&x| x != i);
            }
        }
        b.run(0.65);
    }
}

fn play(contest: Contest, b: &mut Bot) {
    match contest.kind() {
        Kind::Race => play_race(b),
        Kind::Slalom => play_slalom(b),
        Kind::Dive => play_dive(b),
        Kind::Storm | Kind::Reef => play_storm(b),
        Kind::Fishing => play_fishing(b),
        Kind::Rescue => play_rescue(b),
        Kind::Salvage => play_salvage(b),
    }
    b.run(600.0);
}

fn rate(contest: Contest, vessel: &str, region: usize, n: u64) -> f32 {
    let mut wins = 0;
    for seed in 0..n {
        let mut b = Bot::new(contest, vessel, 1000 + seed, region);
        play(contest, &mut b);
        assert!(
            b.done(),
            "{contest:?} never ended for the bot: top {} phase {:?}: {:?}",
            b.h.app.top_name(),
            b.h.phase(),
            b.h.app
                .ctx
                .transcript
                .iter()
                .rev()
                .take(5)
                .collect::<Vec<_>>()
        );
        if b.won() {
            wins += 1;
        }
    }
    wins as f32 / n as f32
}

#[test]
fn win_rates() {
    let mut report = Vec::new();
    let everyday = [
        Kind::Race,
        Kind::Slalom,
        Kind::Dive,
        Kind::Storm,
        Kind::Fishing,
        Kind::Rescue,
        Kind::Salvage,
        Kind::Reef,
    ];
    let mut low = Vec::new();
    let mut never = Vec::new();
    for k in everyday {
        let r = rate(Contest::Plain(k), "skiff", 0, 8);
        report.push(format!("{k:?}: {:.0}%", r * 100.0));
        if r < 0.25 {
            low.push(k);
        }
    }
    let hard: Vec<(Contest, usize)> = vec![
        (Contest::Elite(Elite::CassMatch), 0),
        (Contest::Elite(Elite::SandbarShark), 0),
        (Contest::Elite(Elite::Crosscurrent), 1),
        (Contest::Elite(Elite::Riptide), 1),
        (Contest::Elite(Elite::OldGnasher), 2),
        (Contest::Elite(Elite::CollapsingHulk), 2),
        (Contest::Elite(Elite::Waterspout), 3),
        (Contest::Elite(Elite::FogRegatta), 3),
        (Contest::Boss(Boss::Regatta), 0),
        (Contest::Boss(Boss::PaleFerry), 1),
        (Contest::Boss(Boss::Leviathan), 2),
        (Contest::Boss(Boss::Undertow), 3),
    ];
    // Each hard contest with the starting skiff, and with the hull a
    // player is likely to have by then.
    for (c, region) in hard {
        let later = ["skiff", "wavecutter", "pelican", "lantern_jane"][region];
        let r = rate(c, "skiff", region, 6);
        let r2 = rate(c, later, region, 6);
        report.push(format!(
            "{c:?}: {:.0}% in the skiff, {:.0}% in the {later}",
            r * 100.0,
            r2 * 100.0
        ));
        if r.max(r2) == 0.0 {
            never.push(c);
        }
    }
    eprintln!("{}", report.join("\n"));
    assert!(
        never.is_empty(),
        "elites or wardens the bot never wins: {never:?}\n{}",
        report.join("\n")
    );
    assert!(
        low.is_empty(),
        "everyday contests the bot almost never wins: {low:?}\n{}",
        report.join("\n")
    );
}

/// One contest with the bot's ears printed: `BOT=Dive cargo test --test
/// balance one -- --ignored --nocapture` with BOT_DEBUG set.
#[test]
#[ignore]
fn one() {
    let name = std::env::var("BOT").unwrap_or_default();
    let contest = match name.as_str() {
        "Race" => Contest::Plain(Kind::Race),
        "Slalom" => Contest::Plain(Kind::Slalom),
        "Dive" => Contest::Plain(Kind::Dive),
        "Storm" => Contest::Plain(Kind::Storm),
        "Fishing" => Contest::Plain(Kind::Fishing),
        "Rescue" => Contest::Plain(Kind::Rescue),
        "Salvage" => Contest::Plain(Kind::Salvage),
        "Reef" => Contest::Plain(Kind::Reef),
        "Gnasher" => Contest::Elite(Elite::OldGnasher),
        "Shark" => Contest::Elite(Elite::SandbarShark),
        "Ferry" => Contest::Boss(Boss::PaleFerry),
        "Cass" => Contest::Elite(Elite::CassMatch),
        "Hulk" => Contest::Elite(Elite::CollapsingHulk),
        "Fog" => Contest::Elite(Elite::FogRegatta),
        "Regatta" => Contest::Boss(Boss::Regatta),
        "Undertow" => Contest::Boss(Boss::Undertow),
        "Spout" => Contest::Elite(Elite::Waterspout),
        "Leviathan" => Contest::Boss(Boss::Leviathan),
        _ => Contest::Plain(Kind::Race),
    };
    let region = std::env::var("REGION")
        .ok()
        .and_then(|r| r.parse().ok())
        .unwrap_or(0);
    let seed = std::env::var("SEED")
        .ok()
        .and_then(|r| r.parse().ok())
        .unwrap_or(1000);
    let mut b = Bot::new(contest, "skiff", seed, region);
    play(contest, &mut b);
    let won = b.won();
    eprintln!("won: {won}");
}

/// Cheap wins the game must not allow: sitting still never wins anything,
/// and every contest left alone still ends.
#[test]
fn doing_nothing_never_wins() {
    let mut all: Vec<Contest> = [
        Kind::Race,
        Kind::Slalom,
        Kind::Dive,
        Kind::Storm,
        Kind::Fishing,
        Kind::Rescue,
        Kind::Salvage,
        Kind::Reef,
    ]
    .iter()
    .map(|&k| Contest::Plain(k))
    .collect();
    all.push(Contest::Elite(Elite::SandbarShark));
    all.push(Contest::Boss(Boss::Leviathan));
    for c in all {
        let mut b = Bot::new(c, "skiff", 7, 0);
        b.run(900.0);
        assert!(b.done(), "{c:?} never ends if the player does nothing");
        assert!(!b.won(), "{c:?} can be won by doing nothing");
    }
}

/// Holding the throttle open and mashing Space (boost, brace, jump, haul)
/// with no steering wins nothing that needs skill.
#[test]
fn mashing_without_steering_never_wins() {
    for k in [
        Kind::Race,
        Kind::Slalom,
        Kind::Storm,
        Kind::Rescue,
        Kind::Reef,
    ] {
        let mut b = Bot::new(Contest::Plain(k), "skiff", 11, 0);
        b.hold(Key::Up, true);
        for _ in 0..(600.0 / DT / 10.0) as usize {
            b.tap(Key::Space);
            b.run(10.0 * DT);
            if b.done() {
                break;
            }
        }
        b.run(600.0);
        assert!(b.done(), "{k:?} never ends");
        assert!(
            !b.won(),
            "{k:?} won by holding full throttle and mashing Space"
        );
    }
}
