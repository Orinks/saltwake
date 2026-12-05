//! Every contest, elite and warden runs to an end under a restless player
//! without panicking, and leaves the tide in the world when it closes.

use hearken::{Headless, InputEvent, Key};
use saltwake::activity::ActivityScreen;
use saltwake::rng::Rng;
use saltwake::run::{Boss, Contest, Elite, Kind};
use saltwake::{Profile, Run, Saltwake, Title, World};

const KINDS: [Kind; 8] = [
    Kind::Race,
    Kind::Slalom,
    Kind::Dive,
    Kind::Storm,
    Kind::Fishing,
    Kind::Rescue,
    Kind::Salvage,
    Kind::Reef,
];
const ELITES: [Elite; 8] = [
    Elite::CassMatch,
    Elite::SandbarShark,
    Elite::Crosscurrent,
    Elite::Riptide,
    Elite::OldGnasher,
    Elite::CollapsingHulk,
    Elite::Waterspout,
    Elite::FogRegatta,
];
const BOSSES: [Boss; 4] = [Boss::Regatta, Boss::PaleFerry, Boss::Leviathan, Boss::Undertow];
const VESSELS: [&str; 6] = ["skiff", "wavecutter", "pelican", "dredger", "swift", "lantern_jane"];
const KEYS: [Key; 9] = [
    Key::Up,
    Key::Down,
    Key::Left,
    Key::Right,
    Key::Space,
    Key::PageDown,
    Key::PageUp,
    Key::S,
    Key::C,
];

fn contests() -> Vec<Contest> {
    let mut all: Vec<Contest> = KINDS.iter().map(|&k| Contest::Plain(k)).collect();
    all.extend(ELITES.iter().map(|&e| Contest::Elite(e)));
    all.extend(BOSSES.iter().map(|&b| Contest::Boss(b)));
    all
}

/// Starts `contest` in a fresh world with `vessel`, past its intro and
/// countdown.
fn start(contest: Contest, vessel: &str, seed: u64) -> Headless<Saltwake> {
    let mut h = Headless::<Saltwake>::new(World::default(), Title::new());
    let mut profile = Profile::default();
    profile.active_vessel = vessel.to_string();
    let regions = vec!["shallows".into(), "chop".into(), "wreckwater".into(), "glass_squall".into()];
    let ctx = &mut h.app.ctx;
    ctx.game.run = Some(Run::new(&profile, regions, Rng::new(seed)));
    let screen = ActivityScreen::new(ctx, contest).expect("a tide to play");
    ctx.push(screen);
    h.frame(1.0 / 30.0);
    assert_eq!(h.app.top_name(), "activity");
    h.press(Key::Return);
    for _ in 0..120 {
        h.frame(1.0 / 30.0);
    }
    h
}

/// Plays for up to `seconds` of game time, holding keys at random.
fn thrash(h: &mut Headless<Saltwake>, seed: u64, seconds: f64) -> bool {
    let mut rng = Rng::new(seed);
    let mut held: Option<Key> = None;
    let frames = (seconds * 30.0) as usize;
    for i in 0..frames {
        if i % 20 == 0 {
            if let Some(k) = held.take() {
                h.send(InputEvent::key_up(k));
            }
            let k = KEYS[rng.below(KEYS.len())];
            h.send(InputEvent::key(k));
            held = Some(k);
        }
        h.frame(1.0 / 30.0);
        if h.phase() == Some("done") {
            return true;
        }
    }
    if let Some(k) = held {
        h.send(InputEvent::key_up(k));
    }
    false
}

#[test]
fn every_contest_survives_a_restless_player() {
    for (i, contest) in contests().into_iter().enumerate() {
        for (j, vessel) in VESSELS.iter().enumerate() {
            let seed = 1 + (i * 10 + j) as u64;
            let mut h = start(contest, vessel, seed);
            assert_eq!(h.phase(), Some("playing"), "{contest:?} in the {vessel}");
            thrash(&mut h, seed, 60.0);
        }
    }
}

#[test]
fn every_contest_ends_and_hands_the_tide_back() {
    for (i, contest) in contests().into_iter().enumerate() {
        let mut h = start(contest, "skiff", 100 + i as u64);
        if !thrash(&mut h, i as u64, 400.0) {
            // Still going after all that: break it off from the pause menu.
            h.press(Key::Escape);
            h.press(Key::Down);
            h.press(Key::Return);
            h.frame(1.0 / 30.0);
        }
        assert_eq!(h.phase(), Some("done"), "{contest:?} reached a result");
        h.press(Key::Return);
        h.frame(1.0 / 30.0);
        let w = &h.app.ctx.game;
        assert!(w.run.is_some(), "{contest:?} gave the tide back");
        let report = w.report.as_ref().expect("a report for the chart");
        assert_eq!(report.contest, contest);
    }
}

#[test]
fn intros_name_the_players_keys() {
    let mut h = Headless::<Saltwake>::new(World::default(), Title::new());
    let profile = Profile::default();
    let ctx = &mut h.app.ctx;
    ctx.game.run = Some(Run::new(&profile, vec!["shallows".into()], Rng::new(5)));
    let screen = ActivityScreen::new(ctx, Contest::Plain(Kind::Dive)).unwrap();
    ctx.push(screen);
    h.clear();
    h.frame(1.0 / 30.0);
    let said = h.spoken().join(" ");
    assert!(!said.contains('{'), "{said}");
    assert!(said.contains("Page Down") || said.contains("Page down"), "{said}");
}
