//! The game's content, compiled in from `data/`: vessels, regions, Tidings,
//! gear, keepsakes, achievements, the Almanac and the soundtrack's titles.
//! The story corpus is read by `story`.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde::Deserialize;

use crate::story::Requirement;

pub type Modifiers = BTreeMap<String, f32>;

#[derive(Clone, Debug, Deserialize)]
pub struct Vessel {
    pub id: String,
    pub name: String,
    pub description: String,
    pub hull: i32,
    pub grit: i32,
    pub cost: i32,
    #[serde(default)]
    pub modifiers: Modifiers,
    #[serde(default)]
    pub unlock_hint: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Unlock {
    pub renown_level: Option<i32>,
    pub quality: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Region {
    pub id: String,
    pub name: String,
    pub tier: i32,
    pub rows: usize,
    pub difficulty: f32,
    pub description: String,
    #[serde(default)]
    pub node_weights: BTreeMap<String, f32>,
    #[serde(default)]
    pub activities: Vec<String>,
    pub boss: String,
    #[serde(default)]
    pub boss_name: String,
    #[serde(default)]
    pub unlock: Unlock,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Boon {
    pub id: String,
    pub name: String,
    #[serde(default = "common")]
    pub rarity: String,
    pub description: String,
    #[serde(default)]
    pub modifiers: Modifiers,
    #[serde(default)]
    pub tags: Vec<String>,
    /// The elite whose first defeat opens this Tiding; none for those open
    /// from the start.
    #[serde(default)]
    pub unlock: Option<String>,
}

fn common() -> String {
    "common".into()
}

#[derive(Clone, Debug, Deserialize)]
pub struct Gear {
    pub id: String,
    pub name: String,
    pub cost: i32,
    pub description: String,
    #[serde(default)]
    pub modifiers: Modifiers,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Keepsake {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub found: String,
    #[serde(default)]
    pub hint: String,
    pub after: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct AchievementCategory {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Achievement {
    pub id: String,
    pub category: String,
    pub name: String,
    pub description: String,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub requires: Vec<Requirement>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Volume {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Page {
    pub id: String,
    pub volume: String,
    pub title: String,
    #[serde(default)]
    pub text: Vec<String>,
    #[serde(default)]
    pub loose: bool,
    pub after: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct MusicTrack {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub mood: String,
}

pub struct Content {
    pub vessels: Vec<Vessel>,
    pub regions: Vec<Region>,
    pub boons: Vec<Boon>,
    pub gear: Vec<Gear>,
    pub keepsakes: Vec<Keepsake>,
    pub categories: Vec<AchievementCategory>,
    pub achievements: Vec<Achievement>,
    pub volumes: Vec<Volume>,
    pub pages: Vec<Page>,
    pub music: Vec<MusicTrack>,
}

fn list<T: for<'de> Deserialize<'de>>(json: &str, key: &str) -> Vec<T> {
    let value: serde_json::Value =
        serde_json::from_str(json).unwrap_or_else(|e| panic!("data for {key} is not JSON: {e}"));
    serde_json::from_value(value.get(key).cloned().unwrap_or_default())
        .unwrap_or_else(|e| panic!("data for {key} is malformed: {e}"))
}

pub fn content() -> &'static Content {
    static CONTENT: OnceLock<Content> = OnceLock::new();
    CONTENT.get_or_init(|| {
        let ach = include_str!("../data/achievements.json");
        let alm = include_str!("../data/story/almanac_pages.json");
        Content {
            vessels: list(include_str!("../data/vessels.json"), "vessels"),
            regions: list(include_str!("../data/regions.json"), "regions"),
            boons: list(include_str!("../data/boons.json"), "boons"),
            gear: list(include_str!("../data/gear.json"), "gear"),
            keepsakes: list(include_str!("../data/keepsakes.json"), "keepsakes"),
            categories: list(ach, "categories"),
            achievements: list(ach, "achievements"),
            volumes: list(alm, "volumes"),
            pages: list(alm, "pages"),
            music: list(include_str!("../data/music.json"), "tracks"),
        }
    })
}

pub fn vessel(id: &str) -> &'static Vessel {
    let c = content();
    c.vessels
        .iter()
        .find(|v| v.id == id)
        .unwrap_or(&c.vessels[0])
}

pub fn region(id: &str) -> &'static Region {
    let c = content();
    c.regions
        .iter()
        .find(|r| r.id == id)
        .unwrap_or(&c.regions[0])
}

pub fn boon(id: &str) -> Option<&'static Boon> {
    content().boons.iter().find(|b| b.id == id)
}

pub fn gear(id: &str) -> Option<&'static Gear> {
    content().gear.iter().find(|g| g.id == id)
}

pub fn keepsake(id: &str) -> Option<&'static Keepsake> {
    content().keepsakes.iter().find(|k| k.id == id)
}

pub fn page(id: &str) -> Option<&'static Page> {
    content().pages.iter().find(|p| p.id == id)
}

/// The region's music, by its id.
pub fn region_track(id: &str) -> &'static str {
    match id {
        "chop" => "music/the_chop",
        "wreckwater" => "music/wreckwater",
        "glass_squall" => "music/glass_squall",
        _ => "music/the_shallows",
    }
}
