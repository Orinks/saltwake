//! The chart: a tide crossed leg by leg. Each leg offers two or three
//! headings; what lies down each one is a contest, an event, a beacon,
//! drifting salvage, a reef, or a trader. Elites wait mid-reach and a
//! warden at the end of each.

use hearken::menu::{Menu, MenuCore, MenuItem};
use hearken::{Bus, Ctx, InputEvent};

use crate::activity::{ActivityScreen, Report};
use crate::profile::{clear_run, save_run};
use crate::run::{bag_line, Boss, Contest, Item, Kind, Node, Outcome, BAG_SIZE};
use crate::storylet::maybe_play;
use crate::{data, music, Control, Quay, Saltwake};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Row,
    /// A warden is beaten: press on or go home.
    RegionEnd,
}

pub struct Voyage {
    menu: MenuCore<Self, Saltwake>,
    mode: Mode,
    /// The headings' rows were spoken for this leg.
    presented: Option<(usize, usize)>,
}

impl Voyage {
    pub fn new() -> Self {
        Voyage {
            menu: MenuCore::new("Choose a heading"),
            mode: Mode::Row,
            presented: None,
        }
    }
}

impl Default for Voyage {
    fn default() -> Self {
        Self::new()
    }
}

/// Marks the leg finished, for the chart to move on when it comes back.
pub fn leg_done(ctx: &mut Ctx<Saltwake>) {
    ctx.game.leg_done = true;
}

fn storylet_then_leg(ctx: &mut Ctx<Saltwake>, hook: &str) -> bool {
    maybe_play(
        ctx,
        hook,
        Some(Box::new(|ctx: &mut Ctx<Saltwake>| {
            leg_done(ctx);
            ctx.pop_quiet();
        })),
    )
}

const GENERIC_EVENTS: [(&str, i64, i64, i64); 6] = [
    (
        "A raft of flotsam knocks along the hull. You fish out the best of it.",
        3,
        0,
        0,
    ),
    (
        "A cooler bobs past, lid taped shut, contents miraculously dry.",
        0,
        1,
        0,
    ),
    (
        "Gulls escort you for a while, screaming opinions, taking nothing.",
        0,
        0,
        0,
    ),
    (
        "Something big passes underneath, unhurried. The water stays polite.",
        0,
        0,
        0,
    ),
    (
        "A snagged crab line fouls the prop before you cut it free.",
        0,
        0,
        -1,
    ),
    (
        "An old marker buoy clangs its bell once as you pass, though there is no wind.",
        0,
        0,
        0,
    ),
];

impl Voyage {
    fn start_contest(&mut self, ctx: &mut Ctx<Saltwake>, contest: Contest) {
        if let Some(run) = &ctx.game.run {
            let vault = &mut ctx.vault;
            save_run(vault, run);
        }
        if let Some(screen) = ActivityScreen::new(ctx, contest) {
            ctx.push(screen);
        }
    }

    fn resolve(&mut self, ctx: &mut Ctx<Saltwake>, node: Node) {
        match node {
            Node::Contest(Contest::Boss(b)) => self.begin_boss(ctx, b),
            Node::Contest(c) => {
                if let Contest::Elite(e) = c {
                    let hook = format!("elite_{}", e.id());
                    let then = move |ctx: &mut Ctx<Saltwake>| {
                        ctx.game.start = Some(c);
                        ctx.pop_quiet();
                    };
                    if maybe_play(ctx, &hook, Some(Box::new(then))) {
                        return;
                    }
                }
                self.start_contest(ctx, c)
            }
            Node::Cache => self.start_contest(ctx, Contest::Plain(Kind::Salvage)),
            Node::Event => {
                if !storylet_then_leg(ctx, "sea_event") {
                    let run = ctx.game.run.as_mut().expect("at sea");
                    let i = run.rng.below(GENERIC_EVENTS.len());
                    let (text, salvage, supplies, hull) = GENERIC_EVENTS[i];
                    let e = crate::story::Effects {
                        salvage: (salvage != 0).then_some(salvage),
                        supplies: (supplies != 0).then_some(supplies),
                        hull: (hull != 0).then_some(hull),
                        ..Default::default()
                    };
                    let msgs = crate::storylet::apply(ctx, &e);
                    ctx.say(text);
                    for m in msgs {
                        ctx.say_queued(m);
                    }
                    self.after_leg(ctx);
                }
            }
            Node::Beacon => ctx.push(Beacon::new()),
            Node::Hazard => ctx.push(Hazard::new()),
            Node::Trader => ctx.push(Trader::new()),
        }
    }

    fn begin_boss(&mut self, ctx: &mut Ctx<Saltwake>, b: Boss) {
        let c = Contest::Boss(b);
        let then = move |ctx: &mut Ctx<Saltwake>| {
            ctx.game.start = Some(c);
            ctx.pop_quiet();
        };
        if !maybe_play(ctx, &format!("boss_{}", b.id()), Some(Box::new(then))) {
            ctx.say(format!(
                "The end of the reach. {} stands between you and deeper water.",
                b.title()
            ));
            self.start_contest(ctx, c);
        }
    }

    /// Takes in what a contest came to.
    fn take_report(&mut self, ctx: &mut Ctx<Saltwake>, r: Report) {
        let w = &mut ctx.game;
        let run = w.run.as_mut().expect("at sea");
        if r.renown > 0 {
            run.renown_earned += r.renown + run.modifier("renown_gain") as i32;
        }
        if r.abandoned {
            run.spend_grit(1);
        }
        if let Some(stat) = r.stat {
            if r.success || r.count > 0 {
                w.profile.add_stat(stat, r.count.max(0) as i64);
            }
        }
        let mut best = false;
        if let Some((name, value, lower)) = r.best {
            let old = w.profile.quality(name);
            if old == 0 || (lower && value < old) || (!lower && value > old) {
                w.profile.set_quality(name, value);
                best = old != 0;
            }
        }
        run.log.push(r.headline.clone());
        if best {
            ctx.say_queued("A personal best.");
        }
        let run = ctx.game.run.as_mut().expect("at sea");
        if run.wrecked {
            self.end_tide(ctx, Outcome::Wreck);
            return;
        }
        match r.contest {
            Contest::Boss(b) => {
                self.boss_done(ctx, b, &r);
                return;
            }
            Contest::Elite(e) if r.success => {
                let p = &mut ctx.game.profile;
                p.add_stat("elites_beaten", 1);
                if !p.elites.iter().any(|x| x == e.id()) {
                    p.elites.push(e.id().to_string());
                    ctx.say_queued(format!(
                        "First time past {}. The quay will hear of it.",
                        e.name()
                    ));
                }
                let run = ctx.game.run.as_mut().expect("at sea");
                run.renown_earned += 2;
                if run.bag.len() < BAG_SIZE {
                    let item = elite_prize(e);
                    run.bag.push(item);
                    ctx.say_queued(format!("Taken as a prize: a {}.", item.name()));
                }
                ctx.push(Tidings::new(true));
                return;
            }
            _ => {}
        }
        if r.success {
            self.finds(ctx, r.contest.kind());
        }
        crate::announce_achievements(ctx);
        self.after_leg(ctx);
    }

    /// The sea's small gifts after a good haul: a keepsake from a dive, a
    /// loose Almanac page from a dive, a catch or a cache.
    fn finds(&mut self, ctx: &mut Ctx<Saltwake>, kind: Kind) {
        let w = &mut ctx.game;
        let run = w.run.as_mut().expect("at sea");
        if kind == Kind::Dive && run.rng.chance(0.12) {
            if let Some(k) = w.profile.draw_keepsake(&mut run.rng) {
                ctx.audio.play("sfx/big_success", Bus::UI);
                ctx.say_queued(format!(
                    "And behind the wreck, where the sea files things: {}. {} It rides home in your sea chest.",
                    k.name, k.hint
                ));
                return;
            }
        }
        if w.profile.quality("met_nereus") == 0 {
            return;
        }
        let chance = match kind {
            Kind::Dive => 0.35,
            Kind::Fishing => 0.2,
            Kind::Salvage => 0.15,
            _ => 0.0,
        };
        if run.rng.chance(chance) {
            if let Some(p) = w.profile.draw_loose_page(&mut run.rng) {
                ctx.audio.play("sfx/coin", Bus::UI);
                ctx.say_queued(format!(
                    "And something else, wax-sealed and bone dry: a page for the Drowned Almanac. {}.",
                    p.title
                ));
            }
        }
    }

    fn boss_done(&mut self, ctx: &mut Ctx<Saltwake>, b: Boss, r: &Report) {
        if !r.success {
            ctx.say_queued(
                "The reach holds. There is no shame in turning for home with what you carry.",
            );
            self.end_tide(ctx, Outcome::Homecoming);
            return;
        }
        let w = &mut ctx.game;
        let run = w.run.as_mut().expect("at sea");
        w.profile.set_quality(b.quality(), 1);
        w.profile.add_stat("bosses_beaten", 1);
        w.profile.deepest_region = w.profile.deepest_region.max(run.region_index as i64 + 1);
        run.renown_earned += b.renown();
        let got = run.add_salvage(b.salvage());
        ctx.say_queued(format!("The warden's purse: {got} salvage."));
        crate::announce_achievements(ctx);
        if b == Boss::Undertow {
            self.end_tide(ctx, Outcome::Victory);
            return;
        }
        let run = ctx.game.run.as_ref().expect("at sea");
        if !run.has_next_region() {
            self.end_tide(ctx, Outcome::Homecoming);
            return;
        }
        ctx.game.boss_tiding = true;
        ctx.push(Tidings::new(false));
    }

    fn region_end(&mut self, ctx: &mut Ctx<Saltwake>) {
        self.mode = Mode::RegionEnd;
        ctx.game.run.as_mut().expect("at sea").region_complete = true;
        ctx.game.save(&mut ctx.vault);
        let run = ctx.game.run.as_ref().expect("at sea");
        self.menu.title = format!(
            "The reach is yours. Salvage aboard: {}. Hull {} of {}",
            run.salvage, run.hull, run.hull_max
        );
        self.refresh(ctx, false);
        self.announce(ctx);
    }

    /// Moves to the next leg, or ends the tide.
    fn after_leg(&mut self, ctx: &mut Ctx<Saltwake>) {
        let run = ctx.game.run.as_mut().expect("at sea");
        if run.wrecked {
            self.end_tide(ctx, Outcome::Wreck);
            return;
        }
        if run.grit <= 0 {
            ctx.say_queued("Your arms are gone and the horizon will not argue. Exhaustion makes the choice for you.");
            self.end_tide(ctx, Outcome::Exhausted);
            return;
        }
        run.advance_row();
        let weather = run.sea.describe();
        let vault = &mut ctx.vault;
        let run = ctx.game.run.as_ref().expect("at sea");
        save_run(vault, run);
        ctx.say_queued(weather);
        self.present(ctx);
    }

    fn end_tide(&mut self, ctx: &mut Ctx<Saltwake>, outcome: Outcome) {
        if let Some(run) = ctx.game.run.as_mut() {
            run.outcome = Some(outcome);
        }
        ctx.replace(TideEnd::new());
    }

    /// Speaks the leg and its headings, or starts the warden.
    fn present(&mut self, ctx: &mut Ctx<Saltwake>) {
        self.mode = Mode::Row;
        let run = ctx.game.run.as_mut().expect("at sea");
        let region = run.region();
        music::play(ctx, data::region_track(&region.id));
        music::bed(ctx, "amb/sea");
        let run = ctx.game.run.as_ref().expect("at sea");
        let row = run.row().to_vec();
        if let [Node::Contest(Contest::Boss(b))] = row[..] {
            self.presented = Some((run.region_index, run.row_index));
            self.begin_boss(ctx, b);
            return;
        }
        self.menu.title = format!(
            "Leg {} of {}. Choose a heading",
            run.row_index + 1,
            run.chart.len()
        );
        self.presented = Some((run.region_index, run.row_index));
        self.refresh(ctx, false);
        let title = format!("{}.", self.menu.title);
        ctx.say_queued(title);
        let current = self.current_text(ctx);
        ctx.say_queued(current);
    }
}

fn elite_prize(e: crate::run::Elite) -> Item {
    use crate::run::Elite::*;
    match e {
        CassMatch | FogRegatta => Item::Fuel,
        SandbarShark | CollapsingHulk => Item::AirBladder,
        Crosscurrent | Riptide => Item::Ration,
        OldGnasher => Item::Chum,
        Waterspout => Item::Flare,
    }
}

impl Menu for Voyage {
    type Game = Saltwake;

    fn name(&self) -> &'static str {
        "voyage"
    }
    fn menu(&self) -> &MenuCore<Self, Saltwake> {
        &self.menu
    }
    fn menu_mut(&mut self) -> &mut MenuCore<Self, Saltwake> {
        &mut self.menu
    }

    fn enter(&mut self, ctx: &mut Ctx<Saltwake>) {
        let Some(run) = ctx.game.run.as_mut() else {
            ctx.reset_to(Quay::new());
            return;
        };
        if run.region_complete && run.has_next_region() {
            let track = data::region_track(&run.region().id);
            music::play(ctx, track);
            music::bed(ctx, "amb/sea");
            self.region_end(ctx);
            return;
        }
        let mut parts = Vec::new();
        if run.announced_region != Some(run.region_index) {
            run.announced_region = Some(run.region_index);
            let r = run.region();
            parts.push(format!("{}. {}", r.name, r.description));
        }
        parts.push(run.sea.describe());
        ctx.say_queued(parts.join(" "));
        self.present(ctx);
    }

    fn resume(&mut self, ctx: &mut Ctx<Saltwake>) {
        self.resume_quiet(ctx);
    }

    fn resume_with(&mut self, ctx: &mut Ctx<Saltwake>, result: &str) {
        ctx.say(result.to_string());
        self.resume_quiet(ctx);
    }

    fn resume_quiet(&mut self, ctx: &mut Ctx<Saltwake>) {
        if ctx.game.run.is_none() {
            return;
        }
        if let Some(c) = ctx.game.start.take() {
            self.start_contest(ctx, c);
            return;
        }
        if let Some(r) = ctx.game.report.take() {
            self.take_report(ctx, r);
            return;
        }
        if std::mem::take(&mut ctx.game.boss_tiding) {
            self.region_end(ctx);
            return;
        }
        if std::mem::take(&mut ctx.game.leg_done) {
            crate::announce_achievements(ctx);
            self.after_leg(ctx);
            return;
        }
        let run = ctx.game.run.as_ref().expect("at sea");
        if self.presented != Some((run.region_index, run.row_index)) {
            self.present(ctx);
        } else {
            self.refresh(ctx, true);
            self.announce(ctx);
        }
    }

    fn handle_input(&mut self, ctx: &mut Ctx<Saltwake>, event: &InputEvent) {
        match ctx.action_for(event) {
            Some(Control::Status) => {
                if let Some(run) = &ctx.game.run {
                    let s = run.status();
                    ctx.say(s);
                }
            }
            Some(Control::Repeat) => crate::repeat_last(ctx),
            Some(Control::Stores) => ctx.push(ChartStores::new()),
            _ => hearken::menu::menu_input(self, ctx, event),
        }
    }

    fn build_items(&mut self, ctx: &mut Ctx<Saltwake>) -> Vec<MenuItem<Self, Saltwake>> {
        let Some(run) = ctx.game.run.as_ref() else {
            return Vec::new();
        };
        match self.mode {
            Mode::Row => {
                let scout = run.modifier("scout") > 0.0;
                // The brass compass reads the leg after this one too.
                let beyond = match run.chart.get(run.row_index + 1) {
                    Some(next) if scout => {
                        let names: Vec<String> = next.iter().map(|n| n.heading(true)).collect();
                        format!(" Beyond this leg: {}.", crate::words::join_and(&names))
                    }
                    _ => String::new(),
                };
                run.row()
                    .iter()
                    .map(|&node| {
                        let help = match node {
                            Node::Contest(Contest::Elite(e)) => format!(
                                "{}. An elite: harder than any everyday contest, and the prize is a Tiding of your choice and stores.",
                                e.name()
                            ),
                            Node::Contest(Contest::Plain(k)) => contest_help(k),
                            Node::Event => "Anything. The sea tells its own stories.".into(),
                            Node::Beacon => "Shelter: rest, patch the hull, and the water may offer a Tiding.".into(),
                            Node::Cache => "Salvage drifting loose. Chase it down before it scatters.".into(),
                            Node::Hazard => "A squall over a reef. Thread the channel, or pay to go around.".into(),
                            Node::Trader => "Stores for salvage: patch kits, rations, air bladders, flares, chum and race fuel.".into(),
                            Node::Contest(Contest::Boss(b)) => b.title().into(),
                        };
                        MenuItem::new(crate::words::sentence(&node.heading(scout)), move |s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                            s.resolve(ctx, node)
                        })
                        .help(crate::keys(ctx, &format!("{help}{beyond} {{Status}} for status, {{Stores}} for stores.")))
                    })
                    .collect()
            }
            Mode::RegionEnd => {
                let next = data::region(&run.region_ids[run.region_index + 1]);
                vec![
                    MenuItem::new(
                        format!("Press on into {}", next.name),
                        |s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                            let run = ctx.game.run.as_mut().expect("at sea");
                            run.advance_region();
                            let r = run.region();
                            run.announced_region = Some(run.region_index);
                            let line =
                                format!("{}. {} {}", r.name, r.description, run.sea.describe());
                            let vault = &mut ctx.vault;
                            save_run(vault, ctx.game.run.as_ref().expect("at sea"));
                            ctx.say(line);
                            s.present(ctx);
                        },
                    )
                    .help("Deeper water, richer salvage, and the story waits out there."),
                    MenuItem::new(
                        "Turn for home and bank it all",
                        |s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                            s.end_tide(ctx, Outcome::Homecoming)
                        },
                    )
                    .help("Every point of salvage becomes a pearl. A wreck would only bank half."),
                ]
            }
        }
    }

    fn on_escape(&mut self, ctx: &mut Ctx<Saltwake>) {
        ctx.push(crate::activity::VoyagePause::new());
    }

    fn help(&self, ctx: &Ctx<Saltwake>) -> String {
        if let Some(h) = self.current_help(ctx) {
            return h;
        }
        crate::keys(ctx, "Up and Down move between headings, Enter commits to one. F1 on a heading says what it is. {Status} for status, {Stores} for stores, Escape for the pause menu.")
    }
}

fn contest_help(k: Kind) -> String {
    match k {
        Kind::Race => "Race rival boats around a buoy circuit. Win for salvage and renown.",
        Kind::Slalom => "Thread gates of paired buoys against the clock, and jump the wakes.",
        Kind::Dive => "Swim a wreck by sonar for salvage, on one breath.",
        Kind::Storm => "Cross a storm to a harbour light, taking each swell bow first.",
        Kind::Fishing => "Cast to the schools you can hear and fight what bites.",
        Kind::Rescue => "Find swimmers by their calls and bring them back to the lifeboat.",
        Kind::Salvage => "Chase down drifting crates.",
        Kind::Reef => "Thread a reef channel in a squall.",
    }
    .into()
}

// ---- the beacon --------------------------------------------------------------

pub struct Beacon {
    menu: MenuCore<Self, Saltwake>,
    rested: bool,
    patched: bool,
    listened: bool,
}

impl Beacon {
    fn new() -> Self {
        Beacon {
            menu: MenuCore::new("A friendly beacon. Lamplit, sheltered, briefly safe"),
            rested: false,
            patched: false,
            listened: false,
        }
    }
}

impl Menu for Beacon {
    type Game = Saltwake;
    fn name(&self) -> &'static str {
        "beacon"
    }
    fn menu(&self) -> &MenuCore<Self, Saltwake> {
        &self.menu
    }
    fn menu_mut(&mut self) -> &mut MenuCore<Self, Saltwake> {
        &mut self.menu
    }
    fn resume(&mut self, ctx: &mut Ctx<Saltwake>) {
        self.refresh(ctx, true);
        let c = self.current_text(ctx);
        ctx.say_queued(c);
    }
    fn build_items(&mut self, _ctx: &mut Ctx<Saltwake>) -> Vec<MenuItem<Self, Saltwake>> {
        let mut items = Vec::new();
        if !self.rested {
            items.push(
                MenuItem::new("Rest a while", |s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                    let run = ctx.game.run.as_mut().expect("at sea");
                    run.rest();
                    let g = run.grit;
                    s.rested = true;
                    ctx.say(format!("You sleep without dreaming. Grit restored to {g}."));
                    s.refresh(ctx, false);
                })
                .help("Recover half your grit."),
            );
        }
        if !self.patched {
            items.push(
                MenuItem::new("Patch the hull", |s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                    let run = ctx.game.run.as_mut().expect("at sea");
                    if run.supplies < 1 {
                        ctx.play_ui(hearken::UiSound::Error);
                        ctx.say("No supplies left to patch with.");
                        return;
                    }
                    run.supplies -= 1;
                    run.repair(4);
                    let h = run.hull;
                    s.patched = true;
                    ctx.say(format!(
                        "Tar, canvas, and an hour of swearing. Hull at {h}."
                    ));
                    s.refresh(ctx, false);
                })
                .help("Spend one supply to repair four hull."),
            );
        }
        if !self.listened {
            items.push(
                MenuItem::new(
                    "Listen to the water",
                    |s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                        s.listened = true;
                        ctx.push(Tidings::new(false));
                    },
                )
                .help("The sea offers a Tiding: a gift for the rest of this tide."),
            );
        }
        items.push(
            MenuItem::new("Push off", |_s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                ctx.pop_quiet();
                if !storylet_then_leg(ctx, "beacon") {
                    leg_done(ctx);
                }
            })
            .help("Back to open water."),
        );
        items
    }
    fn on_escape(&mut self, ctx: &mut Ctx<Saltwake>) {
        ctx.say("Choose Push off to leave the beacon.");
    }
}

// ---- Tidings -----------------------------------------------------------------

pub struct Tidings {
    menu: MenuCore<Self, Saltwake>,
    offers: Vec<&'static data::Boon>,
    /// An elite's prize: the leg ends after choosing.
    ends_leg: bool,
}

impl Tidings {
    fn new(ends_leg: bool) -> Self {
        Tidings {
            menu: MenuCore::new("The water speaks. Choose a Tiding. F1 for what each does"),
            offers: Vec::new(),
            ends_leg,
        }
    }

    fn close(&mut self, ctx: &mut Ctx<Saltwake>) {
        if self.ends_leg {
            leg_done(ctx);
        }
        ctx.pop_quiet();
    }
}

impl Menu for Tidings {
    type Game = Saltwake;
    fn name(&self) -> &'static str {
        "tidings"
    }
    fn menu(&self) -> &MenuCore<Self, Saltwake> {
        &self.menu
    }
    fn menu_mut(&mut self) -> &mut MenuCore<Self, Saltwake> {
        &mut self.menu
    }
    fn enter(&mut self, ctx: &mut Ctx<Saltwake>) {
        let unlocked = ctx.game.profile.elites.clone();
        let run = ctx.game.run.as_mut().expect("at sea");
        self.offers = run.offer_boons(&unlocked);
        if self.offers.is_empty() {
            ctx.say("The water has nothing more to offer this tide.");
            self.close(ctx);
            return;
        }
        ctx.audio.play("sfx/wash", Bus::EFFECTS);
        hearken::menu::menu_enter(self, ctx);
    }
    fn build_items(&mut self, _ctx: &mut Ctx<Saltwake>) -> Vec<MenuItem<Self, Saltwake>> {
        let mut items: Vec<MenuItem<Self, Saltwake>> = self
            .offers
            .iter()
            .map(|b| {
                let id = b.id.clone();
                MenuItem::new(
                    format!("{}, {}", b.name, b.rarity),
                    move |s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                        let run = ctx.game.run.as_mut().expect("at sea");
                        run.take_boon(&id);
                        let b = data::boon(&id).expect("offered");
                        ctx.audio.play("sfx/big_success", Bus::UI);
                        ctx.say(format!("{}. {}", b.name, b.description));
                        s.close(ctx);
                    },
                )
                .help(b.description.clone())
                .select_sound(None)
            })
            .collect();
        items.push(
            MenuItem::new("Take nothing", |s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                ctx.say("You let the offer sink. Somewhere below, something shrugs.");
                s.close(ctx);
            })
            .help("Some gifts are loans. Decline politely."),
        );
        items
    }
    fn on_escape(&mut self, ctx: &mut Ctx<Saltwake>) {
        ctx.say("Choose a Tiding, or Take nothing.");
    }
}

// ---- the reef ----------------------------------------------------------------

pub struct Hazard {
    menu: MenuCore<Self, Saltwake>,
}

impl Hazard {
    fn new() -> Self {
        Hazard {
            menu: MenuCore::new(
                "Rough water dead ahead, a squall chewing the swell to rags over a reef",
            ),
        }
    }
}

impl Menu for Hazard {
    type Game = Saltwake;
    fn name(&self) -> &'static str {
        "hazard"
    }
    fn menu(&self) -> &MenuCore<Self, Saltwake> {
        &self.menu
    }
    fn menu_mut(&mut self) -> &mut MenuCore<Self, Saltwake> {
        &mut self.menu
    }
    fn build_items(&mut self, ctx: &mut Ctx<Saltwake>) -> Vec<MenuItem<Self, Saltwake>> {
        let run = ctx.game.run.as_ref().expect("at sea");
        let mut items = Vec::new();
        if run.has_tag("escape_squall") || run.count(Item::Flare) > 0 {
            let kit = run.has_tag("escape_squall");
            items.push(
                MenuItem::new(
                    if kit { "Fire the flare kit" } else { "Fire a flare" },
                    move |_s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                        let run = ctx.game.run.as_mut().expect("at sea");
                        if kit {
                            run.use_tag("escape_squall");
                        } else {
                            run.take_item(Item::Flare);
                        }
                        ctx.say("The flare climbs and dyes the rain red, and a patrol launch appears to walk you through the worst of it.");
                        leg_done(ctx);
                        ctx.pop_quiet();
                    },
                )
                .help("Burn it. A patrol launch guides you through untouched."),
            );
        }
        items.push(
            MenuItem::new("Thread the channel", |_s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                ctx.game.start = Some(Contest::Plain(Kind::Reef));
                ctx.pop_quiet();
            })
            .help("Steer through the reef by the sound of the surf on the rocks. Fast, and there may be salvage in the channel. Rocks cost hull."),
        );
        items.push(
            MenuItem::new("Go the long way around", |_s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                let run = ctx.game.run.as_mut().expect("at sea");
                if run.supplies >= 1 {
                    run.supplies -= 1;
                    ctx.say("The long way costs an afternoon and a supply crate, and not one drop of blood.");
                } else {
                    run.spend_grit(2);
                    ctx.say("The long way, on an empty stomach. Two grit spent.");
                }
                leg_done(ctx);
                ctx.pop_quiet();
            })
            .help("Costs one supply, or two grit if the lockers are empty."),
        );
        items
    }
    fn on_escape(&mut self, ctx: &mut Ctx<Saltwake>) {
        ctx.say("Choose a way past the reef.");
    }
}

// ---- the trader --------------------------------------------------------------

pub struct Trader {
    menu: MenuCore<Self, Saltwake>,
    stock: Vec<Item>,
}

impl Trader {
    fn new() -> Self {
        Trader {
            menu: MenuCore::new("A trader's barge, lamps lit, everything priced in salvage"),
            stock: Vec::new(),
        }
    }
}

impl Menu for Trader {
    type Game = Saltwake;
    fn name(&self) -> &'static str {
        "trader"
    }
    fn menu(&self) -> &MenuCore<Self, Saltwake> {
        &self.menu
    }
    fn menu_mut(&mut self) -> &mut MenuCore<Self, Saltwake> {
        &mut self.menu
    }
    fn enter(&mut self, ctx: &mut Ctx<Saltwake>) {
        let run = ctx.game.run.as_mut().expect("at sea");
        let mut all = Item::ALL.to_vec();
        while all.len() > 4 {
            let i = run.rng.below(all.len());
            all.remove(i);
        }
        if run.supplies < 6 {
            self.stock.push(Item::PatchKit);
        }
        self.stock.extend(all);
        self.stock.dedup();
        hearken::menu::menu_enter(self, ctx);
    }
    fn build_items(&mut self, ctx: &mut Ctx<Saltwake>) -> Vec<MenuItem<Self, Saltwake>> {
        let run = ctx.game.run.as_ref().expect("at sea");
        let mut items = vec![MenuItem::inert(format!(
            "Salvage aboard: {}. Stores: {} of {BAG_SIZE}.",
            run.salvage,
            run.bag.len()
        ))];
        for &item in &self.stock {
            items.push(
                MenuItem::new(
                    format!("{}, {} salvage", item.name(), item.price()),
                    move |s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                        let run = ctx.game.run.as_mut().expect("at sea");
                        if run.bag.len() >= BAG_SIZE {
                            ctx.play_ui(hearken::UiSound::Error);
                            ctx.say("The stores are full.");
                            return;
                        }
                        if run.salvage < item.price() {
                            ctx.play_ui(hearken::UiSound::Error);
                            ctx.say("Not enough salvage.");
                            return;
                        }
                        run.salvage -= item.price();
                        run.bag.push(item);
                        let left = run.salvage;
                        ctx.audio.play("sfx/coin", Bus::UI);
                        ctx.say(format!("A {} stowed. {left} salvage left.", item.name()));
                        s.refresh(ctx, true);
                    },
                )
                .help(item.describe())
                .select_sound(None),
            );
        }
        items.push(
            MenuItem::new(
                "Buy a supply crate, 5 salvage",
                |s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                    let run = ctx.game.run.as_mut().expect("at sea");
                    if run.salvage < 5 {
                        ctx.play_ui(hearken::UiSound::Error);
                        ctx.say("Not enough salvage.");
                        return;
                    }
                    run.salvage -= 5;
                    run.supplies += 1;
                    let n = run.supplies;
                    ctx.audio.play("sfx/coin", Bus::UI);
                    ctx.say(format!("Supplies at {n}."));
                    s.refresh(ctx, true);
                },
            )
            .select_sound(None)
            .help("Supplies patch the hull at beacons and pay for the long way round a reef."),
        );
        items.push(MenuItem::new(
            "Cast off",
            |_s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                leg_done(ctx);
                ctx.pop_quiet();
            },
        ));
        items
    }
    fn on_escape(&mut self, ctx: &mut Ctx<Saltwake>) {
        leg_done(ctx);
        ctx.pop_quiet();
    }
}

// ---- stores on the chart -------------------------------------------------------

pub struct ChartStores {
    menu: MenuCore<Self, Saltwake>,
}

impl ChartStores {
    fn new() -> Self {
        ChartStores {
            menu: MenuCore::new("Stores"),
        }
    }
}

impl Menu for ChartStores {
    type Game = Saltwake;
    fn name(&self) -> &'static str {
        "stores"
    }
    fn menu(&self) -> &MenuCore<Self, Saltwake> {
        &self.menu
    }
    fn menu_mut(&mut self) -> &mut MenuCore<Self, Saltwake> {
        &mut self.menu
    }
    fn build_items(&mut self, ctx: &mut Ctx<Saltwake>) -> Vec<MenuItem<Self, Saltwake>> {
        let run = ctx.game.run.as_ref().expect("at sea");
        let mut items = Vec::new();
        if run.bag.is_empty() {
            items.push(MenuItem::inert("Nothing in the stores."));
        } else {
            items.push(MenuItem::inert(format!("Aboard: {}.", bag_line(&run.bag))));
        }
        for item in [Item::PatchKit, Item::Ration] {
            if run.count(item) == 0 {
                continue;
            }
            items.push(
                MenuItem::new(
                    format!("Use a {}", item.name()),
                    move |s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                        let run = ctx.game.run.as_mut().expect("at sea");
                        run.take_item(item);
                        let line = match item {
                            Item::PatchKit => {
                                run.repair(3);
                                format!("Patched. Hull at {}.", run.hull)
                            }
                            _ => {
                                run.grit = (run.grit + 3).min(run.grit_max);
                                format!("Fed. Grit at {}.", run.grit)
                            }
                        };
                        ctx.say(line);
                        s.refresh(ctx, true);
                    },
                )
                .help(item.describe()),
            );
        }
        items.push(MenuItem::new(
            "Close",
            |_s: &mut Self, ctx: &mut Ctx<Saltwake>| ctx.pop(),
        ));
        items
    }
}

// ---- the end of a tide ---------------------------------------------------------

/// Wreck, homecoming or victory: settles the books, plays the moment's
/// storylet, and speaks the summary.
pub struct TideEnd {
    menu: MenuCore<Self, Saltwake>,
    summary: String,
    settled: bool,
}

impl TideEnd {
    fn new() -> Self {
        TideEnd {
            menu: MenuCore::new("The tide is over"),
            summary: String::new(),
            settled: false,
        }
    }

    fn settle(&mut self, ctx: &mut Ctx<Saltwake>) {
        let w = &mut ctx.game;
        let Some(run) = w.run.as_ref() else { return };
        let outcome = run.outcome.unwrap_or(Outcome::Homecoming);
        let p = &mut w.profile;
        let (banked, renown) = if outcome == Outcome::Wreck {
            p.wrecks += 1;
            p.add_quality("sea_debt", 1);
            (run.salvage / 2, run.renown_earned / 2)
        } else {
            p.homecomings += 1;
            if outcome == Outcome::Victory {
                p.set_quality("undertow_faced", 1);
            }
            (run.salvage, run.renown_earned)
        };
        let banked = (banked as f32 * (1.0 + 0.1 * p.tide_marks as f32)).round() as i64;
        p.pearls += banked;
        p.renown += renown as i64;
        p.add_stat("salvage_lifetime", run.salvage as i64);
        let opening = match outcome {
            Outcome::Wreck => "The sea takes the boat and, out of habit, spits you back. You wake on the shingle below Greywater Quay, again, with the Undertow's cold receipt in your chest.",
            Outcome::Victory => "You came back from the Glass Squall.",
            Outcome::Exhausted => "You limp home on fumes and stubbornness.",
            Outcome::Homecoming => "You ride the tide home with the catch lashed down and the light failing kindly.",
        };
        self.summary = format!(
            "{opening} Tide {} is over. Salvage banked: {banked} pearls. Renown gained: {renown}, renown level {}. Pearls in hand: {}.",
            p.tides,
            p.renown_level(),
            p.pearls
        );
        crate::announce_achievements(ctx);
        let vault = &mut ctx.vault;
        ctx.game.profile.save(vault);
        clear_run(vault);
        let track = match outcome {
            Outcome::Wreck => "music/driftwood",
            Outcome::Victory => "music/lanterns_lit",
            _ => "music/homecoming",
        };
        music::play(ctx, track);
        music::bed(ctx, "amb/quay");
    }
}

impl Menu for TideEnd {
    type Game = Saltwake;
    fn name(&self) -> &'static str {
        "tide end"
    }
    fn menu(&self) -> &MenuCore<Self, Saltwake> {
        &self.menu
    }
    fn menu_mut(&mut self) -> &mut MenuCore<Self, Saltwake> {
        &mut self.menu
    }
    fn enter(&mut self, ctx: &mut Ctx<Saltwake>) {
        if !self.settled {
            self.settled = true;
            self.settle(ctx);
            let outcome = ctx
                .game
                .run
                .as_ref()
                .and_then(|r| r.outcome)
                .unwrap_or(Outcome::Homecoming);
            let hook = match outcome {
                Outcome::Wreck => "wreck",
                Outcome::Victory => "victory",
                _ => "homecoming",
            };
            if maybe_play(ctx, hook, None) {
                return;
            }
        }
        self.speak(ctx);
    }
    fn resume_quiet(&mut self, ctx: &mut Ctx<Saltwake>) {
        self.speak(ctx);
    }
    fn build_items(&mut self, _ctx: &mut Ctx<Saltwake>) -> Vec<MenuItem<Self, Saltwake>> {
        vec![MenuItem::new(
            "Back to Greywater Quay",
            |_s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                ctx.game.run = None;
                ctx.reset_to(crate::Title::new());
                ctx.push(Quay::new());
            },
        )]
    }
    fn on_escape(&mut self, ctx: &mut Ctx<Saltwake>) {
        ctx.say("Press Enter to go back to the quay.");
    }
}

impl TideEnd {
    fn speak(&mut self, ctx: &mut Ctx<Saltwake>) {
        self.refresh(ctx, false);
        ctx.say_queued(self.summary.clone());
        let current = self.current_text(ctx);
        ctx.say_queued(current);
    }
}
