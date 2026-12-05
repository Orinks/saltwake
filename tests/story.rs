//! The story and content data hold together.

use std::collections::BTreeSet;

use saltwake::data::content;
use saltwake::run::{Boss, Elite};
use saltwake::story::story;

#[test]
fn storylet_ids_are_unique_and_every_goto_lands() {
    let s = story();
    let mut ids = BTreeSet::new();
    for st in &s.storylets {
        assert!(ids.insert(st.id.as_str()), "duplicate storylet {}", st.id);
    }
    for st in &s.storylets {
        for c in &st.choices {
            if let Some(g) = &c.goto {
                assert!(s.get(g).is_some(), "{} goes to missing {g}", st.id);
            }
        }
    }
}

#[test]
fn every_warden_and_elite_has_a_storylet() {
    let hooks: BTreeSet<&str> = story().storylets.iter().map(|s| s.hook.as_str()).collect();
    for b in [
        Boss::Regatta,
        Boss::PaleFerry,
        Boss::Leviathan,
        Boss::Undertow,
    ] {
        assert!(hooks.contains(format!("boss_{}", b.id()).as_str()), "{b:?}");
    }
    for e in [
        Elite::CassMatch,
        Elite::SandbarShark,
        Elite::Crosscurrent,
        Elite::Riptide,
        Elite::OldGnasher,
        Elite::CollapsingHulk,
        Elite::Waterspout,
        Elite::FogRegatta,
    ] {
        assert!(
            hooks.contains(format!("elite_{}", e.id()).as_str()),
            "{e:?}"
        );
    }
    for h in [
        "embark",
        "beacon",
        "wreck",
        "homecoming",
        "victory",
        "quay_arrival",
        "sea_event",
    ] {
        assert!(hooks.contains(h), "{h}");
    }
}

#[test]
fn every_almanac_page_can_be_found() {
    let c = content();
    let mut granted = BTreeSet::new();
    for st in &story().storylets {
        if let Some(p) = &st.effects.almanac {
            granted.insert(p.clone());
        }
        for ch in &st.choices {
            if let Some(p) = &ch.effects.almanac {
                granted.insert(p.clone());
            }
        }
    }
    for p in &c.pages {
        assert!(
            p.loose || granted.contains(&p.id),
            "page {} can never be found",
            p.id
        );
    }
}

#[test]
fn elite_tidings_name_real_elites() {
    let elites: BTreeSet<&str> = [
        Elite::CassMatch,
        Elite::SandbarShark,
        Elite::Crosscurrent,
        Elite::Riptide,
        Elite::OldGnasher,
        Elite::CollapsingHulk,
        Elite::Waterspout,
        Elite::FogRegatta,
    ]
    .iter()
    .map(|e| e.id())
    .collect();
    for b in &content().boons {
        if let Some(u) = &b.unlock {
            assert!(
                elites.contains(u.as_str()),
                "{} unlocks from unknown {u}",
                b.id
            );
        }
    }
}
