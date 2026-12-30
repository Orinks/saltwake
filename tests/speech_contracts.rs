//! Headless speech-routing and silence-key contract tests using Hearken's
//! shared `Headless` contract helpers.

mod common;

use hearken::{Headless, Key};
use saltwake::run::{Contest, Kind};
use saltwake::{Saltwake, Title, World};

#[test]
fn title_silence_key_and_transition_contract() {
    let mut h = Headless::<Saltwake>::new(World::default(), Title::new());
    h.assert_silence_key();

    // Entering the first title row transitions to quay or storylet and speaks.
    h.assert_transition_speaks(|app| app.press(Key::Return));
    h.assert_silence_key();
}

#[test]
fn gameplay_event_speech_routing_and_silence_contract() {
    let mut h = common::start(Contest::Plain(Kind::Race), "skiff", 1);
    h.assert_silence_key();
    h.assert_event_speech_routing();
}
