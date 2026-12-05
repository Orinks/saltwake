//! Everything that lasts between tides. A wreck still moves this forward:
//! pearls, renown, qualities, Almanac pages, keepsakes and the sea debt
//! all survive it.

use std::collections::BTreeMap;

use hearken::seal::Vault;
use serde::{Deserialize, Serialize};

use crate::data;
use crate::rng::Rng;
use crate::run::Run;
use crate::story::{all_hold, Effects, Qualities};

const FILE: &str = "profile.json";
const RUN_FILE: &str = "tide.json";

pub const RENOWN_THRESHOLDS: [i64; 10] = [0, 10, 25, 45, 70, 100, 140, 190, 250, 320];

/// The counts the old Chronicle kept, by name. Achievements and storylets
/// read them as qualities.
pub const STATS: [&str; 10] = [
    "races_won",
    "slaloms_cleared",
    "dives_completed",
    "storms_survived",
    "fish_caught",
    "rescues",
    "salvage_lifetime",
    "bosses_beaten",
    "elites_beaten",
    "caches_hauled",
];

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub pearls: i64,
    pub renown: i64,
    /// Tides set out on.
    pub tides: i64,
    pub wrecks: i64,
    pub homecomings: i64,
    pub deepest_region: i64,
    pub qualities: BTreeMap<String, i64>,
    pub seen: BTreeMap<String, u32>,
    pub almanac: Vec<String>,
    /// Achievement id to the tide it was made on.
    pub achievements: BTreeMap<String, i64>,
    pub keepsakes: Vec<String>,
    pub keepsakes_delivered: Vec<String>,
    pub unlocked_vessels: Vec<String>,
    pub active_vessel: String,
    pub owned_gear: Vec<String>,
    pub tide_marks: i64,
    pub stats: BTreeMap<String, i64>,
    /// Elites beaten at least once, by id, for the Chronicle.
    pub elites: Vec<String>,
    /// Whether the save was read this session.
    #[serde(skip)]
    pub loaded: bool,
}

impl Default for Profile {
    fn default() -> Self {
        Profile {
            pearls: 0,
            renown: 0,
            tides: 0,
            wrecks: 0,
            homecomings: 0,
            deepest_region: 0,
            qualities: BTreeMap::new(),
            seen: BTreeMap::new(),
            almanac: Vec::new(),
            achievements: BTreeMap::new(),
            keepsakes: Vec::new(),
            keepsakes_delivered: Vec::new(),
            unlocked_vessels: vec!["skiff".into()],
            active_vessel: "skiff".into(),
            owned_gear: Vec::new(),
            tide_marks: 0,
            stats: BTreeMap::new(),
            elites: Vec::new(),
            loaded: false,
        }
    }
}

impl Profile {
    pub fn load(vault: &mut Vault) -> Profile {
        let mut p = vault
            .read(FILE)
            .trusted()
            .and_then(|bytes| {
                serde_json::from_slice::<Profile>(&bytes)
                    .map_err(|e| log::warn!("could not read the profile: {e}"))
                    .ok()
            })
            .unwrap_or_default();
        if !p.unlocked_vessels.iter().any(|v| v == "skiff") {
            p.unlocked_vessels.insert(0, "skiff".into());
        }
        p.loaded = true;
        p
    }

    pub fn save(&self, vault: &mut Vault) {
        match serde_json::to_vec_pretty(self) {
            Ok(bytes) => {
                if let Err(e) = vault.write(FILE, &bytes) {
                    log::warn!("could not save the profile: {e}");
                }
            }
            Err(e) => log::warn!("could not encode the profile: {e}"),
        }
    }

    pub fn quality(&self, name: &str) -> i64 {
        self.qualities.get(name).copied().unwrap_or(0)
    }

    pub fn set_quality(&mut self, name: &str, value: i64) {
        self.qualities.insert(name.to_string(), value);
    }

    pub fn add_quality(&mut self, name: &str, delta: i64) -> i64 {
        let v = self.quality(name) + delta;
        self.qualities.insert(name.to_string(), v);
        v
    }

    pub fn stat(&self, name: &str) -> i64 {
        self.stats.get(name).copied().unwrap_or(0)
    }

    pub fn add_stat(&mut self, name: &str, delta: i64) {
        *self.stats.entry(name.to_string()).or_insert(0) += delta;
    }

    pub fn mark_seen(&mut self, id: &str) {
        *self.seen.entry(id.to_string()).or_insert(0) += 1;
    }

    pub fn has_seen(&self, id: &str) -> bool {
        self.seen.get(id).copied().unwrap_or(0) > 0
    }

    pub fn renown_level(&self) -> i64 {
        RENOWN_THRESHOLDS
            .iter()
            .rposition(|&t| self.renown >= t)
            .unwrap_or(0) as i64
    }

    pub fn renown_to_next(&self) -> Option<i64> {
        let level = self.renown_level() as usize;
        RENOWN_THRESHOLDS.get(level + 1).map(|t| t - self.renown)
    }

    pub fn vessel_id(&self) -> &str {
        if self
            .unlocked_vessels
            .iter()
            .any(|v| *v == self.active_vessel)
        {
            &self.active_vessel
        } else {
            "skiff"
        }
    }

    /// The qualities a requirement can read: the story's own, the game's
    /// counts, and the run's while one is under way.
    pub fn context(&self, run: Option<&Run>) -> Qualities {
        let mut q = Qualities(self.qualities.clone());
        q.set("runs", self.tides);
        q.set("wrecks", self.wrecks);
        q.set("homecomings", self.homecomings);
        q.set("renown_level", self.renown_level());
        q.set("pearls", self.pearls);
        q.set("tide_marks", self.tide_marks);
        q.set("almanac_pages", self.almanac.len() as i64);
        q.set("deepest_region", self.deepest_region);
        for s in STATS {
            q.set(s, self.stat(s));
        }
        q.set("keepsakes_carried", self.keepsakes.len() as i64);
        q.set("keepsakes_delivered", self.keepsakes_delivered.len() as i64);
        q.set(
            "keepsakes_found",
            (self.keepsakes.len() + self.keepsakes_delivered.len()) as i64,
        );
        q.set("vessels_owned", self.unlocked_vessels.len() as i64);
        q.set("gear_owned", self.owned_gear.len() as i64);
        for k in &self.keepsakes {
            q.set(format!("keepsake_{k}"), 1);
        }
        for k in &self.keepsakes_delivered {
            q.set(format!("delivered_{k}"), 1);
        }
        if let Some(run) = run {
            q.set("hull", run.hull as i64);
            q.set("salvage", run.salvage as i64);
            q.set("region_index", run.region_index as i64);
            q.set("at_sea", 1);
            q.set(format!("vessel_{}", run.vessel_id), 1);
        }
        q
    }

    /// Loose Almanac pages still to be found: not held, story gate open.
    pub fn loose_pool(&self) -> Vec<&'static data::Page> {
        data::content()
            .pages
            .iter()
            .filter(|p| p.loose && !self.almanac.contains(&p.id))
            .filter(|p| p.after.as_ref().is_none_or(|q| self.quality(q) > 0))
            .collect()
    }

    pub fn draw_loose_page(&mut self, rng: &mut Rng) -> Option<&'static data::Page> {
        let pool = self.loose_pool();
        let page = *rng.pick(&pool)?;
        self.almanac.push(page.id.clone());
        Some(page)
    }

    /// Keepsakes that can still surface.
    pub fn keepsake_pool(&self) -> Vec<&'static data::Keepsake> {
        data::content()
            .keepsakes
            .iter()
            .filter(|k| {
                !self.keepsakes.contains(&k.id) && !self.keepsakes_delivered.contains(&k.id)
            })
            .filter(|k| k.after.as_ref().is_none_or(|q| self.quality(q) > 0))
            .collect()
    }

    pub fn draw_keepsake(&mut self, rng: &mut Rng) -> Option<&'static data::Keepsake> {
        let pool = self.keepsake_pool();
        let k = *rng.pick(&pool)?;
        self.keepsakes.push(k.id.clone());
        Some(k)
    }

    /// Marks every achievement whose requirements now hold, and returns them.
    pub fn check_achievements(&mut self) -> Vec<&'static data::Achievement> {
        let q = self.context(None);
        let mut new = Vec::new();
        for a in &data::content().achievements {
            if self.achievements.contains_key(&a.id) {
                continue;
            }
            if all_hold(&a.requires, &q, &self.seen) {
                self.achievements.insert(a.id.clone(), self.tides);
                new.push(a);
            }
        }
        new
    }

    /// Applies storylet effects, and returns what the player should hear.
    pub fn apply(&mut self, e: &Effects, mut run: Option<&mut Run>, rng: &mut Rng) -> Vec<String> {
        let mut out = Vec::new();
        for (k, v) in &e.set {
            self.set_quality(k, *v);
        }
        for (k, v) in &e.add {
            self.add_quality(k, *v);
            if let Some(who) = k.strip_prefix("affinity_") {
                if *v > 0 {
                    out.push(format!(
                        "{} thinks a little better of you.",
                        title_case(who)
                    ));
                }
            }
        }
        if let Some(n) = e.pearls {
            self.pearls = (self.pearls + n).max(0);
            out.push(format!(
                "You {} {} pearls.",
                if n >= 0 { "gain" } else { "lose" },
                n.abs()
            ));
        }
        if let Some(n) = e.renown {
            self.renown += n;
            out.push(format!("Renown increases by {n}."));
        }
        if let Some(page) = &e.almanac {
            if !self.almanac.contains(page) {
                self.almanac.push(page.clone());
                out.push("A page for the Drowned Almanac. It is added to your collection.".into());
            }
        }
        if let Some(n) = e.almanac_loose {
            for _ in 0..n.max(0) {
                match self.draw_loose_page(rng) {
                    Some(p) => out.push(format!(
                        "A wax-sealed page for the Drowned Almanac: {}.",
                        p.title
                    )),
                    None => {
                        out.push(
                            "The wax is empty this time: every loose page the sea is posting, you already hold."
                                .into(),
                        );
                        break;
                    }
                }
            }
        }
        if let Some(id) = &e.keepsake {
            if !self.keepsakes.contains(id) && !self.keepsakes_delivered.contains(id) {
                if let Some(k) = data::keepsake(id) {
                    self.keepsakes.push(id.clone());
                    out.push(format!("Found, and kept dry: {}. {}", k.name, k.hint));
                }
            }
        }
        if let Some(id) = &e.deliver_keepsake {
            if let Some(i) = self.keepsakes.iter().position(|k| k == id) {
                self.keepsakes.remove(i);
                self.keepsakes_delivered.push(id.clone());
            }
        }
        if let Some(id) = &e.unlock_vessel {
            if !self.unlocked_vessels.contains(id) {
                self.unlocked_vessels.push(id.clone());
                out.push("A new vessel is available at the shipyard.".into());
            }
        }
        if let Some(id) = &e.unlock_region {
            self.set_quality(&format!("region_{id}"), 1);
            out.push("New waters are open to you.".into());
        }
        if let Some(run) = run.as_deref_mut() {
            if let Some(n) = e.salvage {
                run.salvage = (run.salvage + n as i32).max(0);
                out.push(format!(
                    "You {} {} salvage.",
                    if n >= 0 { "gain" } else { "lose" },
                    n.abs()
                ));
            }
            if let Some(n) = e.hull {
                run.hull = (run.hull + n as i32).clamp(0, run.hull_max);
                if n < 0 {
                    out.push(format!("Your hull takes {} damage.", n.abs()));
                } else {
                    out.push(format!("Your hull is patched by {n}."));
                }
                if run.hull == 0 {
                    run.wrecked = true;
                }
            }
            if let Some(n) = e.grit {
                run.grit = (run.grit + n as i32).clamp(0, run.grit_max);
            }
            if let Some(n) = e.supplies {
                run.supplies = (run.supplies + n as i32).max(0);
                out.push(format!(
                    "You {} {} supplies.",
                    if n >= 0 { "gain" } else { "spend" },
                    n.abs()
                ));
            }
        }
        out
    }
}

fn title_case(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

pub fn save_run(vault: &mut Vault, run: &Run) {
    match serde_json::to_vec(run) {
        Ok(bytes) => {
            if let Err(e) = vault.write(RUN_FILE, &bytes) {
                log::warn!("could not save the tide: {e}");
            }
        }
        Err(e) => log::warn!("could not encode the tide: {e}"),
    }
}

pub fn load_run(vault: &mut Vault) -> Option<Run> {
    let bytes = vault.read(RUN_FILE).trusted()?;
    serde_json::from_slice(&bytes)
        .map_err(|e| log::warn!("could not read the saved tide: {e}"))
        .ok()
}

pub fn clear_run(vault: &mut Vault) {
    if vault.read(RUN_FILE).trusted().is_some() {
        if let Err(e) = vault.remove(RUN_FILE) {
            log::warn!("could not remove the saved tide: {e}");
        }
    }
}
