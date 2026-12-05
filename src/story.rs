//! The storylet engine: story as data, picked by priority and gated on
//! qualities, the way Sunless Sea and Hades tell theirs.
//!
//! A storylet sits at a hook (`where`: the tavern, an embark, a wreck, a
//! sea event, a boss) and holds pages, effects and choices. The engine
//! picks the highest-priority unseen storylet whose requirements hold;
//! ties are broken by weight. Requirements read integer qualities from a
//! context built from the profile and the run (`Profile::context`).

use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde::de::{self, Deserializer};
use serde::Deserialize;
use serde_json::Value;

use crate::rng::Rng;

/// One requirement. All of a list must hold; `Any` and `All` nest.
#[derive(Clone, Debug, PartialEq)]
pub enum Requirement {
    Any(Vec<Requirement>),
    All(Vec<Requirement>),
    Seen(String),
    NotSeen(String),
    /// A quality compared with each listed bound.
    Quality {
        name: String,
        checks: Vec<(Cmp, i64)>,
    },
    Always,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cmp {
    Eq,
    Ne,
    Gt,
    Gte,
    Lt,
    Lte,
}

impl Requirement {
    fn from_value(v: &Value) -> Result<Requirement, String> {
        let obj = v.as_object().ok_or("a requirement must be an object")?;
        let nested = |key: &str| -> Result<Vec<Requirement>, String> {
            obj[key]
                .as_array()
                .ok_or(format!("{key} must be a list"))?
                .iter()
                .map(Requirement::from_value)
                .collect()
        };
        if obj.contains_key("any") {
            return Ok(Requirement::Any(nested("any")?));
        }
        if obj.contains_key("all") {
            return Ok(Requirement::All(nested("all")?));
        }
        if let Some(id) = obj.get("seen").and_then(Value::as_str) {
            return Ok(Requirement::Seen(id.to_string()));
        }
        if let Some(id) = obj.get("not_seen").and_then(Value::as_str) {
            return Ok(Requirement::NotSeen(id.to_string()));
        }
        if let Some(name) = obj.get("q").and_then(Value::as_str) {
            let mut checks = Vec::new();
            for (key, cmp) in [
                ("eq", Cmp::Eq),
                ("ne", Cmp::Ne),
                ("gt", Cmp::Gt),
                ("gte", Cmp::Gte),
                ("lt", Cmp::Lt),
                ("lte", Cmp::Lte),
            ] {
                if let Some(n) = obj.get(key).and_then(Value::as_i64) {
                    checks.push((cmp, n));
                }
            }
            return Ok(Requirement::Quality {
                name: name.to_string(),
                checks,
            });
        }
        Ok(Requirement::Always)
    }

    pub fn holds(&self, q: &Qualities, seen: &BTreeMap<String, u32>) -> bool {
        match self {
            Requirement::Any(list) => list.iter().any(|r| r.holds(q, seen)),
            Requirement::All(list) => list.iter().all(|r| r.holds(q, seen)),
            Requirement::Seen(id) => seen.get(id).copied().unwrap_or(0) > 0,
            Requirement::NotSeen(id) => seen.get(id).copied().unwrap_or(0) == 0,
            Requirement::Quality { name, checks } => {
                let v = q.get(name);
                checks.iter().all(|(cmp, n)| match cmp {
                    Cmp::Eq => v == *n,
                    Cmp::Ne => v != *n,
                    Cmp::Gt => v > *n,
                    Cmp::Gte => v >= *n,
                    Cmp::Lt => v < *n,
                    Cmp::Lte => v <= *n,
                })
            }
            Requirement::Always => true,
        }
    }
}

impl<'de> Deserialize<'de> for Requirement {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = Value::deserialize(d)?;
        Requirement::from_value(&v).map_err(de::Error::custom)
    }
}

pub fn all_hold(reqs: &[Requirement], q: &Qualities, seen: &BTreeMap<String, u32>) -> bool {
    reqs.iter().all(|r| r.holds(q, seen))
}

/// The integer qualities a requirement reads: the profile's own, counts
/// the game keeps, and the run's while one is under way.
#[derive(Clone, Debug, Default)]
pub struct Qualities(pub BTreeMap<String, i64>);

impl Qualities {
    pub fn get(&self, name: &str) -> i64 {
        self.0.get(name).copied().unwrap_or(0)
    }

    pub fn set(&mut self, name: impl Into<String>, value: i64) {
        self.0.insert(name.into(), value);
    }
}

/// What a storylet or a choice changes.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Effects {
    pub set: BTreeMap<String, i64>,
    pub add: BTreeMap<String, i64>,
    pub pearls: Option<i64>,
    pub renown: Option<i64>,
    pub almanac: Option<String>,
    pub almanac_loose: Option<i64>,
    pub keepsake: Option<String>,
    pub deliver_keepsake: Option<String>,
    pub unlock_vessel: Option<String>,
    pub unlock_region: Option<String>,
    pub salvage: Option<i64>,
    pub hull: Option<i64>,
    pub grit: Option<i64>,
    pub supplies: Option<i64>,
}

impl Effects {
    pub fn is_empty(&self) -> bool {
        self.set.is_empty()
            && self.add.is_empty()
            && self.pearls.is_none()
            && self.renown.is_none()
            && self.almanac.is_none()
            && self.almanac_loose.is_none()
            && self.keepsake.is_none()
            && self.deliver_keepsake.is_none()
            && self.unlock_vessel.is_none()
            && self.unlock_region.is_none()
            && self.salvage.is_none()
            && self.hull.is_none()
            && self.grit.is_none()
            && self.supplies.is_none()
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    pub label: String,
    #[serde(default)]
    pub help: String,
    #[serde(default)]
    pub requires: Vec<Requirement>,
    #[serde(default)]
    pub effects: Effects,
    #[serde(default)]
    pub response: Vec<String>,
    pub goto: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Storylet {
    pub id: String,
    #[serde(default = "misc")]
    pub arc: String,
    #[serde(default = "tavern", rename = "where")]
    pub hook: String,
    #[serde(default)]
    pub priority: i32,
    #[serde(default = "one")]
    pub weight: u32,
    #[serde(default = "yes")]
    pub once: bool,
    #[serde(default)]
    pub requires: Vec<Requirement>,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub speaker: String,
    #[serde(default)]
    pub pages: Vec<String>,
    #[serde(default)]
    pub effects: Effects,
    #[serde(default)]
    pub choices: Vec<Choice>,
    /// The file it came from, for Memories.
    #[serde(skip)]
    pub source: &'static str,
}

fn misc() -> String {
    "misc".into()
}
fn tavern() -> String {
    "tavern".into()
}
fn one() -> u32 {
    1
}
fn yes() -> bool {
    true
}

/// Every story file, compiled in. The Almanac's pages live beside them but
/// are read by `data`.
const FILES: &[(&str, &str)] = &[
    ("arrival", include_str!("../data/story/arrival.json")),
    ("main_act1", include_str!("../data/story/main_act1.json")),
    ("main_act2", include_str!("../data/story/main_act2.json")),
    ("embark", include_str!("../data/story/embark.json")),
    ("sea_events", include_str!("../data/story/sea_events.json")),
    ("beacons", include_str!("../data/story/beacons.json")),
    ("bosses", include_str!("../data/story/bosses.json")),
    ("elites", include_str!("../data/story/elites.json")),
    ("wrecks", include_str!("../data/story/wrecks.json")),
    (
        "homecomings",
        include_str!("../data/story/homecomings.json"),
    ),
    ("victory", include_str!("../data/story/victory.json")),
    ("keepsakes", include_str!("../data/story/keepsakes.json")),
    ("jane", include_str!("../data/story/jane.json")),
    ("npc_odessa", include_str!("../data/story/npc_odessa.json")),
    (
        "npc_mirabel",
        include_str!("../data/story/npc_mirabel.json"),
    ),
    ("npc_brick", include_str!("../data/story/npc_brick.json")),
    ("npc_nereus", include_str!("../data/story/npc_nereus.json")),
    ("npc_cass", include_str!("../data/story/npc_cass.json")),
    ("npc_sefton", include_str!("../data/story/npc_sefton.json")),
    ("npc_keeper", include_str!("../data/story/npc_keeper.json")),
    ("npc_liss", include_str!("../data/story/npc_liss.json")),
];

pub struct Story {
    pub storylets: Vec<Storylet>,
}

pub fn story() -> &'static Story {
    static STORY: OnceLock<Story> = OnceLock::new();
    STORY.get_or_init(|| {
        let mut storylets: Vec<Storylet> = Vec::new();
        for (name, json) in FILES {
            let v: Value = serde_json::from_str(json)
                .unwrap_or_else(|e| panic!("story file {name} is not JSON: {e}"));
            let list = v.get("storylets").cloned().unwrap_or(v);
            let mut parsed: Vec<Storylet> = serde_json::from_value(list)
                .unwrap_or_else(|e| panic!("story file {name} is malformed: {e}"));
            for s in &mut parsed {
                s.source = name;
            }
            for s in parsed {
                assert!(
                    storylets.iter().all(|o| o.id != s.id),
                    "storylet {} appears twice",
                    s.id
                );
                storylets.push(s);
            }
        }
        Story { storylets }
    })
}

impl Story {
    pub fn get(&self, id: &str) -> Option<&Storylet> {
        self.storylets.iter().find(|s| s.id == id)
    }

    pub fn eligible<'a>(
        &'a self,
        hook: &str,
        q: &Qualities,
        seen: &BTreeMap<String, u32>,
    ) -> Vec<&'a Storylet> {
        self.storylets
            .iter()
            .filter(|s| s.hook == hook)
            .filter(|s| !(s.once && seen.get(&s.id).copied().unwrap_or(0) > 0))
            .filter(|s| all_hold(&s.requires, q, seen))
            .collect()
    }

    /// The highest-priority eligible storylet at `hook`; ties by weight.
    pub fn pick(
        &self,
        hook: &str,
        q: &Qualities,
        seen: &BTreeMap<String, u32>,
        rng: &mut Rng,
    ) -> Option<&Storylet> {
        let pool = self.eligible(hook, q, seen);
        let top = pool.iter().map(|s| s.priority).max()?;
        let finalists: Vec<&Storylet> = pool.into_iter().filter(|s| s.priority == top).collect();
        let weights: Vec<f32> = finalists.iter().map(|s| s.weight.max(1) as f32).collect();
        Some(finalists[rng.weighted(&weights)])
    }

    pub fn choices<'a>(
        &self,
        s: &'a Storylet,
        q: &Qualities,
        seen: &BTreeMap<String, u32>,
    ) -> Vec<&'a Choice> {
        s.choices
            .iter()
            .filter(|c| all_hold(&c.requires, q, seen))
            .collect()
    }
}
