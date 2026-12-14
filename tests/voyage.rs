//! A whole tide, played by a careless bot from the title screen: it must
//! always reach the tide's end, through every menu and storylet on the way.

use hearken::{Headless, InputEvent, Key};
use saltwake::rng::Rng;
use saltwake::{Saltwake, Title, World};

const PLAY_KEYS: [Key; 7] = [
    Key::Up,
    Key::Down,
    Key::Left,
    Key::Right,
    Key::Space,
    Key::PageDown,
    Key::PageUp,
];

fn frames(h: &mut Headless<Saltwake>, n: usize) {
    for _ in 0..n {
        h.frame(1.0 / 30.0);
    }
}

fn play(h: &mut Headless<Saltwake>, rng: &mut Rng) {
    for _ in 0..(30 * 30 / 15) {
        if h.app.top_name() != "activity" || h.phase() != Some("playing") {
            return;
        }
        let k = PLAY_KEYS[rng.below(PLAY_KEYS.len())];
        h.send(InputEvent::key(k));
        frames(h, 15);
        h.send(InputEvent::key_up(k));
    }
    if h.app.top_name() == "activity" && h.phase() == Some("playing") {
        // Long enough: break off.
        h.press(Key::Escape);
        h.press(Key::Down);
        h.press(Key::Return);
        frames(h, 1);
    }
}

/// Plays one tide from wherever the bot is. Returns the screens it saw.
fn tide(h: &mut Headless<Saltwake>, rng: &mut Rng) -> Vec<&'static str> {
    let mut seen = Vec::new();
    let mut same = 0;
    let mut last = "";
    for _ in 0..3000 {
        let top = h.app.top_name();
        if !seen.contains(&top) {
            seen.push(top);
        }
        same = if top == last { same + 1 } else { 0 };
        last = top;
        match top {
            "tide end" => return seen,
            "title" => {
                h.press(Key::Return);
            }
            "quay" => {
                h.press(Key::Home);
                h.press(Key::Return);
            }
            "activity" => match h.phase() {
                Some("intro") => {
                    h.press(Key::Return);
                    frames(h, 100);
                }
                Some("playing") => play(h, rng),
                Some("done") => h.press(Key::Return),
                _ => frames(h, 10),
            },
            "storylet" | "reader" => h.press(Key::Return),
            _ => {
                if same > 12 {
                    h.press(Key::Escape);
                } else {
                    for _ in 0..rng.below(3) {
                        h.press(Key::Down);
                    }
                    h.press(Key::Return);
                }
            }
        }
        frames(h, 2);
    }
    panic!("the tide never ended; last on {last}, saw {seen:?}");
}

#[test]
fn careless_tides_always_come_to_an_end() {
    for seed in 1..=6 {
        let mut h = Headless::<Saltwake>::new(World::default(), Title::new());
        let mut rng = Rng::new(seed);
        for n in 0..3 {
            let seen = tide(&mut h, &mut rng);
            assert!(seen.contains(&"voyage"), "seed {seed} tide {n}: {seen:?}");
            let p = &h.app.ctx.game.profile;
            assert_eq!(p.tides as usize, n + 1);
            assert!(h.app.ctx.game.run.is_none() || h.app.top_name() == "tide end");
            // Back to the quay.
            h.press(Key::Home);
            h.press(Key::Return);
            frames(&mut h, 2);
            while h.app.top_name() == "storylet" || h.app.top_name() == "reader" {
                h.press(Key::Return);
                frames(&mut h, 2);
            }
        }
    }
}

#[test]
fn completed_reach_survives_save_and_continue() {
    use saltwake::{Profile, Run, Voyage};
    let mut run = Run::new(
        &Profile::default(),
        vec!["shallows".into(), "chop".into()],
        Rng::new(5),
    );
    run.row_index = run.chart.len() - 1;
    run.region_complete = true;
    run.salvage = 42;
    let world = World {
        run: Some(run),
        ..World::default()
    };
    let mut h = Headless::<Saltwake>::new(world, Voyage::new());
    frames(&mut h, 2);
    assert_eq!(h.app.top_name(), "voyage");
    h.press(Key::Escape);
    h.press(Key::Down);
    h.press(Key::Down);
    h.press(Key::Down);
    h.press(Key::Return);
    frames(&mut h, 2);
    assert_eq!(h.app.top_name(), "title");
    h.press(Key::Return);
    frames(&mut h, 2);
    assert_eq!(
        h.app.top_name(),
        "voyage",
        "continuing must not restart the warden"
    );
    let run = h.app.ctx.game.run.as_ref().unwrap();
    assert!(run.region_complete);
    assert_eq!(run.salvage, 42);
    h.press(Key::Return);
    frames(&mut h, 2);
    let run = h.app.ctx.game.run.as_ref().unwrap();
    assert_eq!(run.region_index, 1);
    assert!(!run.region_complete);
}

#[test]
fn older_saved_tide_defaults_to_an_unfinished_reach() {
    use saltwake::{Profile, Run};
    let run = Run::new(&Profile::default(), vec!["shallows".into()], Rng::new(7));
    let mut saved = serde_json::to_value(run).unwrap();
    saved.as_object_mut().unwrap().remove("region_complete");
    let restored: Run = serde_json::from_value(saved).unwrap();
    assert!(!restored.region_complete);
}
