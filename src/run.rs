//! One tide: the chart, the boat's state, what is aboard and the Tidings
//! held. Saved after every leg, so a tide can be picked up again.

use serde::{Deserialize, Serialize};

use crate::data::{self, Region};
use crate::profile::Profile;
use crate::rng::Rng;

/// What a heading on the chart leads to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Race,
    Slalom,
    Dive,
    Storm,
    Fishing,
    Rescue,
    /// Drifting salvage, chased down at the helm.
    Salvage,
    /// A reef channel, threaded at the helm.
    Reef,
}

impl Kind {
    pub fn from_id(id: &str) -> Option<Kind> {
        Some(match id {
            "boat_race" => Kind::Race,
            "jetski_slalom" => Kind::Slalom,
            "dive_salvage" => Kind::Dive,
            "storm_run" => Kind::Storm,
            "fishing" => Kind::Fishing,
            "rescue_tow" => Kind::Rescue,
            _ => return None,
        })
    }

    /// The chart's name for it.
    pub fn heading(self) -> &'static str {
        match self {
            Kind::Race => "a boat race",
            Kind::Slalom => "a jet ski slalom",
            Kind::Dive => "a dive site",
            Kind::Storm => "a storm crossing",
            Kind::Fishing => "good fishing water",
            Kind::Rescue => "a distress call",
            Kind::Salvage => "drifting salvage",
            Kind::Reef => "a reef channel",
        }
    }
}

/// The named rivals and creatures in the middle of each reach.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Elite {
    /// Shallows: a match race against Cass Veyle.
    CassMatch,
    /// Shallows: a dive with a reef shark circling.
    SandbarShark,
    /// The Chop: a slalom across a crosscurrent.
    Crosscurrent,
    /// The Chop: a rescue in a rip current.
    Riptide,
    /// Wreckwater: a fight with a giant grouper.
    OldGnasher,
    /// Wreckwater: a wreck that falls apart around you.
    CollapsingHulk,
    /// The Glass Squall: a storm with a waterspout walking the water.
    Waterspout,
    /// The Glass Squall: a race in fog against boats you only hear close.
    FogRegatta,
}

impl Elite {
    pub fn for_region(id: &str) -> [Elite; 2] {
        match id {
            "chop" => [Elite::Crosscurrent, Elite::Riptide],
            "wreckwater" => [Elite::OldGnasher, Elite::CollapsingHulk],
            "glass_squall" => [Elite::Waterspout, Elite::FogRegatta],
            _ => [Elite::CassMatch, Elite::SandbarShark],
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Elite::CassMatch => "cass_match",
            Elite::SandbarShark => "sandbar_shark",
            Elite::Crosscurrent => "crosscurrent",
            Elite::Riptide => "riptide",
            Elite::OldGnasher => "old_gnasher",
            Elite::CollapsingHulk => "collapsing_hulk",
            Elite::Waterspout => "waterspout",
            Elite::FogRegatta => "fog_regatta",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Elite::CassMatch => "Cass Veyle's match race",
            Elite::SandbarShark => "The Sandbar Shark",
            Elite::Crosscurrent => "The Crosscurrent Slalom",
            Elite::Riptide => "The Riptide",
            Elite::OldGnasher => "Old Gnasher",
            Elite::CollapsingHulk => "The Collapsing Hulk",
            Elite::Waterspout => "The Waterspout",
            Elite::FogRegatta => "The Fog Regatta",
        }
    }

    pub fn kind(self) -> Kind {
        match self {
            Elite::CassMatch | Elite::FogRegatta => Kind::Race,
            Elite::SandbarShark | Elite::CollapsingHulk => Kind::Dive,
            Elite::Crosscurrent => Kind::Slalom,
            Elite::Riptide => Kind::Rescue,
            Elite::OldGnasher => Kind::Fishing,
            Elite::Waterspout => Kind::Storm,
        }
    }

    /// The chart's line for it.
    pub fn heading(self) -> &'static str {
        match self {
            Elite::CassMatch => "Cass Veyle, idling on the start line and waiting for you",
            Elite::SandbarShark => "a dive site with a fin circling it",
            Elite::Crosscurrent => "a slalom course laid across a crosscurrent",
            Elite::Riptide => "swimmers caught in a rip",
            Elite::OldGnasher => "deep water where something huge is feeding",
            Elite::CollapsingHulk => "a wreck groaning as it settles",
            Elite::Waterspout => "a waterspout walking the water",
            Elite::FogRegatta => "engines in a fog bank, racing",
        }
    }
}

/// The reach wardens at the end of each region.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Boss {
    Regatta,
    PaleFerry,
    Leviathan,
    Undertow,
}

impl Boss {
    pub fn from_id(id: &str) -> Boss {
        match id {
            "ferry_ghost" => Boss::PaleFerry,
            "leviathan_wake" => Boss::Leviathan,
            "the_undertow" => Boss::Undertow,
            _ => Boss::Regatta,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Boss::Regatta => "regatta_champion",
            Boss::PaleFerry => "ferry_ghost",
            Boss::Leviathan => "leviathan_wake",
            Boss::Undertow => "the_undertow",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Boss::Regatta => "The Shallows Regatta",
            Boss::PaleFerry => "The Pale Ferry's Wake",
            Boss::Leviathan => "The Leviathan's Wake",
            Boss::Undertow => "The Undertow",
        }
    }

    pub fn kind(self) -> Kind {
        match self {
            Boss::Regatta => Kind::Race,
            Boss::PaleFerry | Boss::Undertow => Kind::Storm,
            Boss::Leviathan => Kind::Dive,
        }
    }

    pub fn renown(self) -> i32 {
        match self {
            Boss::Regatta => 6,
            Boss::PaleFerry => 8,
            Boss::Leviathan => 10,
            Boss::Undertow => 15,
        }
    }

    pub fn salvage(self) -> i32 {
        match self {
            Boss::Regatta => 10,
            Boss::PaleFerry => 14,
            Boss::Leviathan => 18,
            Boss::Undertow => 25,
        }
    }

    /// The quality beating it sets.
    pub fn quality(self) -> &'static str {
        match self {
            Boss::Regatta => "cleared_shallows",
            Boss::PaleFerry => "cleared_chop",
            Boss::Leviathan => "cleared_wreckwater",
            Boss::Undertow => "cleared_glass_squall",
        }
    }

    pub fn music(self) -> &'static str {
        match self {
            Boss::Undertow => "music/undertow",
            _ => "music/warden",
        }
    }
}

/// What a contest is: an everyday one, an elite, or a warden.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Contest {
    Plain(Kind),
    Elite(Elite),
    Boss(Boss),
}

impl Contest {
    pub fn kind(self) -> Kind {
        match self {
            Contest::Plain(k) => k,
            Contest::Elite(e) => e.kind(),
            Contest::Boss(b) => b.kind(),
        }
    }
}

/// One heading on the chart.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Node {
    Contest(Contest),
    /// Something on the water: a sea storylet.
    Event,
    /// A lamplit beacon: rest, patch, a Tiding.
    Beacon,
    /// Drifting salvage to chase down.
    Cache,
    /// A reef channel to thread.
    Hazard,
    /// A trader's barge selling stores for salvage.
    Trader,
}

impl Node {
    pub fn heading(self, scout: bool) -> String {
        match self {
            Node::Contest(Contest::Plain(k)) => k.heading().into(),
            Node::Contest(Contest::Elite(e)) => format!("{}. Elite", e.heading()),
            Node::Contest(Contest::Boss(b)) => format!("the reach warden, {}", b.title()),
            Node::Event => "something on the water".into(),
            Node::Beacon => "a friendly beacon".into(),
            Node::Cache => "drifting salvage".into(),
            Node::Hazard if scout => "a reef channel, and it sounds ugly".into(),
            Node::Hazard => "rough water over a reef".into(),
            Node::Trader => "a trader's barge, lamps lit".into(),
        }
    }
}

/// Stores carried aboard: one use each.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Item {
    PatchKit,
    Ration,
    AirBladder,
    Flare,
    Chum,
    Fuel,
}

impl Item {
    pub const ALL: [Item; 6] = [
        Item::PatchKit,
        Item::Ration,
        Item::AirBladder,
        Item::Flare,
        Item::Chum,
        Item::Fuel,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Item::PatchKit => "patch kit",
            Item::Ration => "hot ration",
            Item::AirBladder => "air bladder",
            Item::Flare => "flare",
            Item::Chum => "chum bucket",
            Item::Fuel => "can of race fuel",
        }
    }

    pub fn describe(self) -> &'static str {
        match self {
            Item::PatchKit => "Repairs 3 hull, at sea or mid contest.",
            Item::Ration => "Restores 3 grit.",
            Item::AirBladder => "In a dive, 12 more seconds of breath.",
            Item::Flare => "In a storm or a reef, says where every danger is for a while. On the chart, it gets you past rough water untouched.",
            Item::Chum => "In fishing, brings the schools in close and the bites quicker.",
            Item::Fuel => "In a race or slalom, 3 boosts that cost no grit.",
        }
    }

    pub fn price(self) -> i32 {
        match self {
            Item::PatchKit => 6,
            Item::Ration => 4,
            Item::AirBladder => 5,
            Item::Flare => 5,
            Item::Chum => 4,
            Item::Fuel => 5,
        }
    }
}

pub const BAG_SIZE: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sea {
    Calm,
    Chop,
    Swell,
    Squall,
    Glass,
}

impl Sea {
    pub fn name(self) -> &'static str {
        match self {
            Sea::Calm => "calm water",
            Sea::Chop => "light chop",
            Sea::Swell => "rolling swell",
            Sea::Squall => "squall",
            Sea::Glass => "glass calm",
        }
    }

    pub fn describe(self) -> String {
        let line = match self {
            Sea::Calm => "The water lies flat as hammered tin.",
            Sea::Chop => "Short waves slap the hull in an easy rhythm.",
            Sea::Swell => "Long hills of water lift and drop the boat.",
            Sea::Squall => "Rain comes in sideways and the wind has teeth.",
            Sea::Glass => "The sea has gone unnaturally still, like held breath.",
        };
        format!("{}. {line}", hearken::text::sentence_start(self.name()))
    }

    pub fn difficulty(self) -> f32 {
        match self {
            Sea::Calm => 0.85,
            Sea::Chop => 1.0,
            Sea::Swell => 1.15,
            Sea::Squall => 1.35,
            Sea::Glass => 0.75,
        }
    }

    pub fn damage(self) -> f32 {
        match self {
            Sea::Calm => 0.8,
            Sea::Chop => 1.0,
            Sea::Swell => 1.2,
            Sea::Squall => 1.5,
            Sea::Glass => 1.0,
        }
    }

    /// How hard waves and wind push a boat around, 0 to 1.
    pub fn roughness(self) -> f32 {
        match self {
            Sea::Calm => 0.15,
            Sea::Chop => 0.35,
            Sea::Swell => 0.55,
            Sea::Squall => 0.85,
            Sea::Glass => 0.0,
        }
    }

    fn roll(tier: i32, rng: &mut Rng) -> Sea {
        let w: [f32; 5] = match tier {
            0 => [40.0, 45.0, 12.0, 2.0, 1.0],
            1 => [22.0, 42.0, 25.0, 9.0, 2.0],
            2 => [10.0, 30.0, 35.0, 22.0, 3.0],
            _ => [5.0, 15.0, 30.0, 35.0, 15.0],
        };
        [Sea::Calm, Sea::Chop, Sea::Swell, Sea::Squall, Sea::Glass][rng.weighted(&w)]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Outcome {
    Wreck,
    Homecoming,
    Exhausted,
    Victory,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Run {
    pub rng: Rng,
    pub vessel_id: String,
    pub hull: i32,
    pub hull_max: i32,
    pub grit: i32,
    pub grit_max: i32,
    pub supplies: i32,
    pub salvage: i32,
    pub renown_earned: i32,
    pub boons: Vec<String>,
    /// One-shot Tiding and gear tags already used this tide.
    pub spent_tags: Vec<String>,
    pub gear: Vec<String>,
    pub bag: Vec<Item>,
    pub region_ids: Vec<String>,
    pub region_index: usize,
    pub row_index: usize,
    pub chart: Vec<Vec<Node>>,
    pub sea: Sea,
    pub tide_marks: i32,
    /// Lines for the end-of-tide summary.
    pub log: Vec<String>,
    pub wrecked: bool,
    pub outcome: Option<Outcome>,
    /// The region whose name has been spoken, so it is said once.
    pub announced_region: Option<usize>,
    /// The warden is beaten and the player is choosing whether to continue.
    #[serde(default)]
    pub region_complete: bool,
}

impl Run {
    pub fn new(profile: &Profile, region_ids: Vec<String>, rng: Rng) -> Run {
        let vessel = data::vessel(profile.vessel_id());
        let gear: Vec<String> = profile
            .owned_gear
            .iter()
            .filter(|g| data::gear(g).is_some())
            .cloned()
            .collect();
        let gear_mod = |k: &str| -> i32 {
            gear.iter()
                .filter_map(|g| data::gear(g))
                .map(|g| g.modifiers.get(k).copied().unwrap_or(0.0) as i32)
                .sum()
        };
        let hull_max = vessel.hull + gear_mod("hull_max");
        let grit_max = vessel.grit + gear_mod("grit_max");
        let mut run = Run {
            rng,
            vessel_id: vessel.id.clone(),
            hull: hull_max,
            hull_max,
            grit: grit_max,
            grit_max,
            supplies: 3,
            salvage: 0,
            renown_earned: 0,
            boons: Vec::new(),
            spent_tags: Vec::new(),
            gear,
            bag: vec![Item::PatchKit],
            region_ids,
            region_index: 0,
            row_index: 0,
            chart: Vec::new(),
            sea: Sea::Chop,
            tide_marks: profile.tide_marks as i32,
            log: Vec::new(),
            wrecked: false,
            outcome: None,
            announced_region: None,
            region_complete: false,
        };
        run.enter_region();
        run
    }

    pub fn region(&self) -> &'static Region {
        data::region(&self.region_ids[self.region_index])
    }

    fn enter_region(&mut self) {
        let region = self.region();
        self.chart = chart(region, &mut self.rng);
        self.row_index = 0;
        self.sea = Sea::roll(region.tier, &mut self.rng);
        self.log.push(format!("Entered {}.", region.name));
    }

    pub fn row(&self) -> &[Node] {
        &self.chart[self.row_index]
    }

    pub fn advance_row(&mut self) {
        self.row_index = (self.row_index + 1).min(self.chart.len() - 1);
        self.sea = Sea::roll(self.region().tier, &mut self.rng);
    }

    pub fn has_next_region(&self) -> bool {
        self.region_index + 1 < self.region_ids.len()
    }

    pub fn advance_region(&mut self) -> bool {
        if !self.has_next_region() {
            return false;
        }
        self.region_index += 1;
        self.region_complete = false;
        self.enter_region();
        true
    }

    pub fn difficulty(&self) -> f32 {
        self.region().difficulty * (1.0 + 0.08 * self.tide_marks as f32)
    }

    /// A modifier summed over the Tidings held, the gear aboard and the
    /// vessel itself.
    pub fn modifier(&self, key: &str) -> f32 {
        let boons: f32 = self
            .boons
            .iter()
            .filter_map(|b| data::boon(b))
            .map(|b| b.modifiers.get(key).copied().unwrap_or(0.0))
            .sum();
        let gear: f32 = self
            .gear
            .iter()
            .filter_map(|g| data::gear(g))
            .map(|g| g.modifiers.get(key).copied().unwrap_or(0.0))
            .sum();
        let vessel = data::vessel(&self.vessel_id)
            .modifiers
            .get(key)
            .copied()
            .unwrap_or(0.0);
        boons + gear + vessel
    }

    /// Whether a one-shot tag (a Tiding's or a piece of gear's) is held and
    /// not yet used.
    pub fn has_tag(&self, tag: &str) -> bool {
        if self.spent_tags.iter().any(|t| t == tag) {
            return false;
        }
        self.boons
            .iter()
            .filter_map(|b| data::boon(b))
            .any(|b| b.tags.iter().any(|t| t == tag))
            || self
                .gear
                .iter()
                .filter_map(|g| data::gear(g))
                .any(|g| g.tags.iter().any(|t| t == tag))
    }

    pub fn use_tag(&mut self, tag: &str) -> bool {
        if self.has_tag(tag) {
            self.spent_tags.push(tag.to_string());
            true
        } else {
            false
        }
    }

    pub fn take_damage(&mut self, amount: i32) -> i32 {
        let amount = amount.max(0);
        self.hull = (self.hull - amount).max(0);
        if self.hull == 0 {
            self.wrecked = true;
        }
        amount
    }

    pub fn repair(&mut self, amount: i32) {
        self.hull = (self.hull + amount).min(self.hull_max);
    }

    pub fn spend_grit(&mut self, amount: i32) {
        self.grit = (self.grit - amount).max(0);
    }

    pub fn rest(&mut self) {
        self.grit = (self.grit + (self.grit_max / 2).max(2)).min(self.grit_max);
    }

    /// Adds salvage, raised by every salvage bonus aboard. Returns what
    /// was actually added.
    pub fn add_salvage(&mut self, amount: i32) -> i32 {
        let bonus = 1.0 + self.modifier("salvage_gain");
        let n = (amount.max(0) as f32 * bonus).round() as i32;
        self.salvage += n;
        n
    }

    pub fn take_item(&mut self, item: Item) -> bool {
        if let Some(i) = self.bag.iter().position(|&x| x == item) {
            self.bag.remove(i);
            true
        } else {
            false
        }
    }

    pub fn count(&self, item: Item) -> usize {
        self.bag.iter().filter(|&&x| x == item).count()
    }

    /// Takes a new Tiding, applying anything it does at once.
    pub fn take_boon(&mut self, id: &str) {
        if let Some(b) = data::boon(id) {
            self.boons.push(b.id.clone());
            let bonus = b.modifiers.get("hull_bonus").copied().unwrap_or(0.0) as i32;
            self.hull_max += bonus;
            self.hull += bonus;
        }
    }

    /// Up to three Tidings to choose between, rarer ones likelier deeper.
    pub fn offer_boons(&mut self, elites_beaten: &[String]) -> Vec<&'static data::Boon> {
        let bias = self.region().tier as f32 / 3.0;
        let mut pool: Vec<&data::Boon> = data::content()
            .boons
            .iter()
            .filter(|b| !self.boons.contains(&b.id))
            .filter(|b| b.unlock.as_ref().is_none_or(|e| elites_beaten.contains(e)))
            .collect();
        let mut picks = Vec::new();
        while picks.len() < 3 && !pool.is_empty() {
            let weights: Vec<f32> = pool
                .iter()
                .map(|b| match b.rarity.as_str() {
                    "common" => 60.0,
                    "rare" => 30.0,
                    "deep" => 10.0 + bias * 30.0,
                    _ => 40.0,
                })
                .collect();
            let i = self.rng.weighted(&weights);
            picks.push(pool.remove(i));
        }
        picks
    }

    pub fn status(&self) -> String {
        let region = self.region();
        let mut line = format!(
            "Hull {} of {}. Grit {} of {}. Salvage {}. Supplies {}. {}, leg {} of {}.",
            self.hull,
            self.hull_max,
            self.grit,
            self.grit_max,
            self.salvage,
            self.supplies,
            region.name,
            self.row_index + 1,
            self.chart.len()
        );
        if self.bag.is_empty() {
            line.push_str(" Nothing in the stores.");
        } else {
            line.push_str(&format!(" Stores: {}.", bag_line(&self.bag)));
        }
        line
    }
}

/// "2 patch kits, a flare".
pub fn bag_line(bag: &[Item]) -> String {
    let mut parts = Vec::new();
    for item in Item::ALL {
        let n = bag.iter().filter(|&&x| x == item).count();
        match n {
            0 => {}
            1 => parts.push(format!("a {}", item.name())),
            _ => parts.push(format!("{n} {}s", item.name())),
        }
    }
    crate::words::join_and(&parts)
}

/// The region's chart: rows of two or three headings, with a beacon
/// halfway, one elite you cannot go around two thirds of the way in,
/// the other offered as a choice, and the warden last.
pub fn chart(region: &Region, rng: &mut Rng) -> Vec<Vec<Node>> {
    let n = region.rows.max(3);
    let pool: Vec<Kind> = region
        .activities
        .iter()
        .filter_map(|a| Kind::from_id(a))
        .collect();
    let mut weights = region.node_weights.clone();
    weights.entry("trader".into()).or_insert(7.0);
    let names: Vec<String> = weights.keys().cloned().collect();
    let values: Vec<f32> = weights.values().copied().collect();
    let [elite_a, elite_b] = Elite::for_region(&region.id);
    let fixed_elite = (n * 2) / 3;
    let offered_elite = 1 + rng.below((n / 2).max(1));
    let mut rows = Vec::new();
    for r in 0..n {
        if r == fixed_elite {
            rows.push(vec![Node::Contest(Contest::Elite(elite_a))]);
            continue;
        }
        let width = if rng.chance(0.33) { 2 } else { 3 };
        let mut row: Vec<Node> = Vec::new();
        let mut tries = 0;
        while row.len() < width && tries < 20 {
            tries += 1;
            let node = match names[rng.weighted(&values)].as_str() {
                "activity" => {
                    Node::Contest(Contest::Plain(*rng.pick(&pool).unwrap_or(&Kind::Race)))
                }
                "event" => Node::Event,
                "beacon" => Node::Beacon,
                "cache" => Node::Cache,
                "hazard" => Node::Hazard,
                _ => Node::Trader,
            };
            if !row.contains(&node) {
                row.push(node);
            }
        }
        if r == n / 2 && !row.contains(&Node::Beacon) {
            let i = rng.below(row.len());
            row[i] = Node::Beacon;
        }
        if r == offered_elite {
            let i = rng.below(row.len());
            row[i] = Node::Contest(Contest::Elite(elite_b));
        }
        rows.push(row);
    }
    rows.push(vec![Node::Contest(Contest::Boss(Boss::from_id(
        &region.boss,
    )))]);
    rows
}

/// The regions open to a profile, in order.
pub fn open_regions(p: &Profile) -> Vec<String> {
    data::content()
        .regions
        .iter()
        .filter(|r| {
            r.unlock
                .renown_level
                .is_none_or(|lvl| p.renown_level() >= lvl as i64)
                && r.unlock.quality.as_ref().is_none_or(|q| p.quality(q) > 0)
        })
        .map(|r| r.id.clone())
        .collect()
}
