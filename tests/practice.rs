//! Practice at the quay: the lessons lead into a real contest on a
//! throwaway tide, and the "what now" key answers in every contest.

use hearken::{Headless, Key};
mod common;
use common::start;
use saltwake::practice::Practice;
use saltwake::run::{Contest, Kind};
use saltwake::{Saltwake, World};

fn frames(h: &mut Headless<Saltwake>, n: usize) {
    for _ in 0..n {
        h.frame(1.0 / 30.0);
    }
}

fn last_line(h: &Headless<Saltwake>) -> String {
    h.app.ctx.transcript.last().cloned().unwrap_or_default()
}

#[test]
fn dive_lesson_runs_a_practice_dive_and_leaves_nothing_behind() {
    let mut h = Headless::<Saltwake>::new(World::default(), Practice::new());
    frames(&mut h, 2);
    h.press(Key::Down);
    h.press(Key::Down);
    h.press(Key::Return);
    frames(&mut h, 2);
    assert_eq!(h.app.top_name(), "lesson");
    let mut pages = 0;
    while h.app.top_name() == "lesson" && pages < 20 {
        h.press(Key::Return);
        frames(&mut h, 2);
        pages += 1;
    }
    assert_eq!(pages, 7, "the dive lesson has seven pages");
    assert_eq!(h.app.top_name(), "activity");
    h.press(Key::Return);
    frames(&mut h, 120);
    h.press(Key::H);
    frames(&mut h, 1);
    let advice = last_line(&h);
    assert!(
        advice.contains("seconds of breath"),
        "dive advice: {advice}"
    );
    assert!(!advice.contains('{'), "keys are named: {advice}");
    // Break off from the pause menu.
    h.press(Key::Escape);
    frames(&mut h, 2);
    h.press(Key::Down);
    h.press(Key::Return);
    frames(&mut h, 2);
    h.press(Key::Return);
    frames(&mut h, 2);
    assert_eq!(h.app.top_name(), "lesson");
    assert!(
        h.app.ctx.game.run.is_none(),
        "the practice tide is thrown away"
    );
    assert!(h.app.ctx.game.report.is_none());
    assert_eq!(h.app.ctx.game.profile.tides, 0);
    // Enter practises again, straight onto the water.
    h.press(Key::Return);
    frames(&mut h, 2);
    assert_eq!(h.app.top_name(), "activity");
}

#[test]
fn what_now_answers_in_every_contest() {
    let kinds = [
        Kind::Race,
        Kind::Slalom,
        Kind::Dive,
        Kind::Storm,
        Kind::Fishing,
        Kind::Rescue,
        Kind::Salvage,
        Kind::Reef,
    ];
    for kind in kinds {
        let mut h = start(Contest::Plain(kind), "skiff", 7);
        h.press(Key::H);
        frames(&mut h, 1);
        let line = last_line(&h);
        assert!(line.len() > 15, "{kind:?} advice: {line:?}");
        assert!(
            !line.contains('{'),
            "{kind:?} advice names its keys: {line}"
        );
    }
}

#[test]
fn lesson_displays_and_explains_the_players_bindings() {
    use hearken::{Chord, InputEvent, State};
    use saltwake::{practice::Lesson, Control};

    let mut h = Headless::<Saltwake>::new(World::default(), Practice::new());
    let ctx = &mut h.app.ctx;
    ctx.bindings.set_chord(Control::Up, Chord::plain(Key::W));
    ctx.bindings
        .set_chord(Control::Repeat, Chord::plain(Key::Q));
    ctx.bindings.set_chord(Control::Down, Chord::plain(Key::J));
    ctx.bindings.set_chord(Control::Act, Chord::plain(Key::K));
    let mut lesson = Lesson::new(0);
    lesson.handle_input(ctx, &InputEvent::key(Key::Return));
    let lines = lesson.lines(ctx).join(" ");
    assert!(
        lines.contains('W'),
        "lesson should show the bound key: {lines}"
    );
    assert!(
        !lines.contains('{'),
        "lesson should expand control names: {lines}"
    );
    lesson.handle_input(ctx, &InputEvent::key(Key::W));
    assert!(lesson.lines(ctx)[1].starts_with("Page 1 of"));
    lesson.handle_input(ctx, &InputEvent::key(Key::J));
    assert_eq!(lesson.lines(ctx).join(" "), lines);
    lesson.handle_input(ctx, &InputEvent::key(Key::Home));
    lesson.handle_input(ctx, &InputEvent::key(Key::K));
    assert_eq!(lesson.lines(ctx).join(" "), lines);
    assert!(lesson.help(ctx).contains('W') && lesson.help(ctx).contains('J'));
    let help = lesson.help(ctx);
    assert!(
        help.contains('Q'),
        "help should name the repeat binding: {help}"
    );
}

#[test]
fn asking_for_advice_before_launch_explains_when_it_works() {
    use saltwake::practice::Lesson;
    let mut h = Headless::<Saltwake>::new(World::default(), Lesson::new(0));
    h.frame(0.0);
    h.press(Key::H);
    assert!(last_line(&h).contains("next page"));
    for _ in 0..4 {
        h.press(Key::Return);
    }
    h.press(Key::H);
    let line = last_line(&h);
    assert!(
        line.contains("to the start") && line.contains("gives advice"),
        "{line}"
    );
    assert_eq!(h.app.top_name(), "lesson");
}

#[test]
fn starting_rivals_do_not_damage_a_stationary_boat() {
    for seed in 1..=32 {
        let mut h = start(Contest::Plain(Kind::Race), "skiff", seed);
        // The helper advances four seconds, including the 2.1-second countdown.
        // Advance to just before three seconds of racing, without player input.
        frames(&mut h, 30);
        h.press(Key::T);
        let status = last_line(&h);
        assert!(status.contains("Hull 10 of 10"), "seed {seed}: {status}");
    }
}
