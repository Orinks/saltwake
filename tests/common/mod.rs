//! Shared helpers for the headless tests.
#![allow(dead_code)]

use hearken::{Headless, Key};
use saltwake::activity::ActivityScreen;
use saltwake::rng::Rng;
use saltwake::run::{Contest, Sea};
use saltwake::{Profile, Run, Saltwake, Title, World};

/// Starts `contest` in a fresh world with `vessel`, past its intro and
/// countdown.
pub fn start(contest: Contest, vessel: &str, seed: u64) -> Headless<Saltwake> {
    start_in(contest, vessel, seed, 0, Sea::Chop)
}

/// Starts `contest` in reach `region` (0 to 3) under `sea`.
pub fn start_in(
    contest: Contest,
    vessel: &str,
    seed: u64,
    region: usize,
    sea: Sea,
) -> Headless<Saltwake> {
    start_with_units(contest, vessel, seed, region, sea, true)
}

/// As [`start_in`], saying distances in feet or, with `feet` off, metres.
pub fn start_with_units(
    contest: Contest,
    vessel: &str,
    seed: u64,
    region: usize,
    sea: Sea,
    feet: bool,
) -> Headless<Saltwake> {
    let mut h = Headless::<Saltwake>::new(World::default(), Title::new());
    h.app.ctx.settings.game.feet = feet;
    let mut profile = Profile::default();
    profile.unlocked_vessels.push(vessel.to_string());
    profile.active_vessel = vessel.to_string();
    let regions = vec![
        "shallows".into(),
        "chop".into(),
        "wreckwater".into(),
        "glass_squall".into(),
    ];
    let ctx = &mut h.app.ctx;
    let mut run = Run::new(&profile, regions, Rng::new(seed));
    assert_eq!(run.vessel_id, vessel);
    run.region_index = region;
    run.sea = sea;
    ctx.game.run = Some(run);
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
