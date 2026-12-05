#![cfg_attr(windows, windows_subsystem = "windows")]
//! `saltwake`: the game's entry point.

fn main() {
    std::process::exit(hearken::run::<saltwake::Saltwake>(
        saltwake::World::default(),
        || Box::new(saltwake::Title::new()),
    ));
}
