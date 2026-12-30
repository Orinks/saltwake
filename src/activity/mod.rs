//! Contests: the real-time part of a tide.
//!
//! Every contest is a [`Play`]: its own world of positioned sound, stepped
//! each frame. [`ActivityScreen`] wraps one in the shared shape: an intro
//! that says the stakes and the controls, a countdown, play, and the
//! result. Status, compass, a listen around, stores and pause work the
//! same in all of them.

pub mod dive;
pub mod fishing;
pub mod helm;
pub mod race;
pub mod rescue;
pub mod salvage;
pub mod slalom;
pub mod storm;

use hearken::menu::{Menu, MenuCore, MenuItem};
use hearken::screens::{HelpScreen, SettingsScreen};
use hearken::speech::EventPriority;
use hearken::visuals::Scene;
use hearken::{Bus, Ctx, InputEvent, Key, Phase, Phases, SayEvent, State};

use crate::run::{Contest, Item, Kind, Run};
use crate::{Control, Saltwake, Say, HELP};

/// What a contest came to, for the chart to take.
#[derive(Clone, Debug)]
pub struct Report {
    pub contest: Contest,
    pub success: bool,
    pub abandoned: bool,
    /// Salvage already added to the run.
    pub salvage: i32,
    pub damage: i32,
    pub renown: i32,
    pub headline: String,
    pub detail: String,
    /// The Chronicle count it adds to.
    pub stat: Option<&'static str>,
    /// How many to add: fish landed, swimmers saved.
    pub count: i32,
    /// A personal best to record: quality name and value.
    pub best: Option<(&'static str, i64, bool)>,
}

impl Report {
    pub fn new(success: bool, headline: impl Into<String>) -> Report {
        Report {
            contest: Contest::Plain(Kind::Race),
            success,
            abandoned: false,
            salvage: 0,
            damage: 0,
            renown: 0,
            headline: headline.into(),
            detail: String::new(),
            stat: None,
            count: 1,
            best: None,
        }
    }
    pub fn detail(mut self, d: impl Into<String>) -> Self {
        self.detail = d.into();
        self
    }
    pub fn renown(mut self, r: i32) -> Self {
        self.renown = r;
        self
    }
    pub fn stat(mut self, s: &'static str, count: i32) -> Self {
        self.stat = Some(s);
        self.count = count;
        self
    }
    /// A best to keep: lower is better when `lower` is set (times).
    pub fn best(mut self, name: &'static str, value: i64, lower: bool) -> Self {
        self.best = Some((name, value, lower));
        self
    }
}

/// What a contest can read and change while it runs: the tide itself, and
/// everything worked out from it once at the start.
pub struct Env {
    pub run: Run,
    pub contest: Contest,
    /// The region's difficulty, the sea state and the warden or elite's own
    /// weight, together.
    pub difficulty: f32,
    /// Timed windows multiply by this: the player's reaction setting and
    /// the Wake Reader Tiding.
    pub time: f32,
    pub handling: helm::Handling,
    /// The first hull hit this contest has happened.
    pub hit_once: bool,
    pub damage_taken: i32,
    pub salvage_gained: i32,
    /// Seconds a flare keeps calling dangers.
    pub flare: f32,
    /// Boosts that cost no grit, from race fuel.
    pub free_boosts: i32,
    pub chum: bool,
    pub centre_rudder: bool,
    pub distance_calls: bool,
}

impl Env {
    pub fn skill(&self, key: &str) -> f32 {
        self.run.modifier(key)
    }

    pub fn vessel(&self) -> &str {
        &self.run.vessel_id
    }

    /// Takes hull damage through every softener aboard. Returns what landed.
    pub fn hit(&mut self, ctx: &mut Ctx<Saltwake>, base: f32) -> i32 {
        let mut d = base * self.run.sea.damage();
        if self.vessel() == "skiff" && !self.hit_once {
            d *= 0.5;
        }
        d *= 1.0 + self.skill("storm_risk") * 0.5;
        self.hit_once = true;
        let soak = self.skill("damage_soak").round() as i32;
        let dealt = ((d.round() as i32) - soak).max(if base > 0.0 { 1 } else { 0 });
        let dealt = self.run.take_damage(dealt);
        self.damage_taken += dealt;
        ctx.audio.play("sfx/damage", Bus::EFFECTS);
        ctx.rumble(hearken::rumble::Effect::thump(0.7));
        dealt
    }

    /// Adds salvage through every salvage bonus. Returns what landed.
    pub fn salvage(&mut self, amount: i32) -> i32 {
        let n = self.run.add_salvage(amount);
        self.salvage_gained += n;
        n
    }

    pub fn wrecked(&self) -> bool {
        self.run.hull <= 0
    }
}

/// One contest's own rules.
pub trait Play {
    fn title(&self) -> String;
    fn intro(&self) -> String;
    fn controls(&self) -> String;
    fn music(&self) -> &'static str;
    fn bed(&self) -> &'static str {
        "amb/sea"
    }
    /// Starts the contest's sounds; called as the countdown ends.
    fn begin(&mut self, ctx: &mut Ctx<Saltwake>, env: &mut Env);
    /// A key or button for this contest. Universal controls never reach it.
    fn input(&mut self, _ctx: &mut Ctx<Saltwake>, _env: &mut Env, _action: Control) {}
    /// One frame of play. `Some` ends the contest.
    fn tick(&mut self, ctx: &mut Ctx<Saltwake>, env: &mut Env, dt: f32) -> Option<Report>;
    fn status(&self, env: &Env) -> String;
    fn compass(&self, env: &Env) -> String;
    /// What to do next, from where things stand: the walkthrough key.
    fn advice(&self, _env: &Env) -> String {
        String::new()
    }
    /// A listen around: what is near, and where.
    fn sonar(&mut self, ctx: &mut Ctx<Saltwake>, env: &mut Env);
    /// Uses one of the stores. False when it is no use here.
    fn use_item(&mut self, _ctx: &mut Ctx<Saltwake>, _env: &mut Env, _item: Item) -> bool {
        false
    }
    /// Stops every sound the contest started.
    fn end(&mut self, ctx: &mut Ctx<Saltwake>);
    /// The top-down view.
    fn draw(&self, env: &Env, scene: &mut Scene);
    /// What the contest gives up for when the player abandons it.
    fn abandon(&mut self, _env: &mut Env) -> Report {
        Report::new(false, "You break off and let the water settle.")
            .detail("No reward, no shame. The sea keeps no score you can hear.")
    }
}

/// Speaks a gameplay line on the event voice.
pub fn call(ctx: &mut Ctx<Saltwake>, cat: Say, text: impl Into<String>) {
    let text = crate::keys(ctx, &text.into());
    ctx.say_event_with(text, SayEvent::new().category(cat));
}

/// A gameplay line that cuts in: danger.
pub fn warn(ctx: &mut Ctx<Saltwake>, text: impl Into<String>) {
    let text = crate::keys(ctx, &text.into());
    ctx.say_event_with(
        text,
        SayEvent::new()
            .category(Say::Warn)
            .interrupt(true)
            .priority(EventPriority::Critical),
    );
}

/// A line the player asked for (status, compass): never filtered.
pub fn answer(ctx: &mut Ctx<Saltwake>, text: impl Into<String>) {
    let text = crate::keys(ctx, &text.into());
    ctx.say(hearken::text::end_sentence(&text));
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Intro,
    Countdown,
    Playing,
    Done,
}

impl Phase for Step {
    fn name(self) -> &'static str {
        match self {
            Step::Intro => "intro",
            Step::Countdown => "countdown",
            Step::Playing => "playing",
            Step::Done => "done",
        }
    }
}

pub struct ActivityScreen {
    play: Box<dyn Play>,
    env: Option<Env>,
    phases: Phases<Step>,
    clock: f32,
    count: u32,
    report: Option<Report>,
    paused: bool,
    /// Mirror Calm turned a loss back into a fresh start.
    retried: bool,
    /// A practice run from the quay: said so on Discord.
    practice: bool,
}

/// Builds the contest's rules for a chart heading.
pub fn make(contest: Contest, env: &mut Env) -> Box<dyn Play> {
    match contest.kind() {
        Kind::Race => Box::new(race::Race::new(contest, env)),
        Kind::Slalom => Box::new(slalom::Slalom::new(contest, env)),
        Kind::Dive => Box::new(dive::Dive::new(contest, env)),
        Kind::Storm => Box::new(storm::Storm::new(contest, env)),
        Kind::Fishing => Box::new(fishing::Fishing::new(contest, env)),
        Kind::Rescue => Box::new(rescue::Rescue::new(contest, env)),
        Kind::Salvage => Box::new(salvage::Salvage::new(contest, env)),
        Kind::Reef => Box::new(storm::Storm::new(contest, env)),
    }
}

/// How much harder an elite or warden runs than an everyday contest.
pub fn weight(contest: Contest) -> f32 {
    match contest {
        Contest::Plain(_) => 1.0,
        Contest::Elite(_) => 1.2,
        Contest::Boss(crate::run::Boss::Regatta) => 1.25,
        Contest::Boss(crate::run::Boss::PaleFerry) => 1.3,
        Contest::Boss(crate::run::Boss::Leviathan) => 1.4,
        Contest::Boss(crate::run::Boss::Undertow) => 1.55,
    }
}

impl ActivityScreen {
    /// A contest from a chart heading, taking the tide out of the world
    /// until it ends.
    pub fn new(ctx: &mut Ctx<Saltwake>, contest: Contest) -> Option<ActivityScreen> {
        let run = ctx.game.run.take()?;
        let o = &ctx.settings.game;
        crate::words::set_feet(o.feet);
        let difficulty = run.difficulty() * run.sea.difficulty() * weight(contest);
        let time = o.time() * (1.0 + run.modifier("cue_time"));
        let handling = helm::Handling::of(&run.vessel_id);
        let mut env = Env {
            run,
            contest,
            difficulty,
            time,
            handling,
            hit_once: false,
            damage_taken: 0,
            salvage_gained: 0,
            flare: 0.0,
            free_boosts: 0,
            chum: false,
            centre_rudder: o.centre_rudder,
            distance_calls: o.distance_calls,
        };
        let play = make(contest, &mut env);
        Some(ActivityScreen {
            play,
            env: Some(env),
            phases: Phases::new(Step::Intro),
            clock: 0.0,
            count: 0,
            report: None,
            paused: false,
            retried: false,
            practice: false,
        })
    }

    /// Marks this contest as practice.
    pub fn practice(mut self) -> Self {
        self.practice = true;
        self
    }

    fn env(&mut self) -> &mut Env {
        self.env
            .as_mut()
            .expect("the tide is aboard while the contest runs")
    }

    fn start_countdown(&mut self, ctx: &mut Ctx<Saltwake>) {
        if self.phases.set(ctx, Step::Countdown) {
            self.clock = 0.0;
            self.count = 0;
            ctx.stop_speech();
        }
    }

    fn finish(&mut self, ctx: &mut Ctx<Saltwake>, mut report: Report) {
        let env = self.env.as_mut().expect("tide aboard");
        // Mirror Calm: one lost contest a tide simply does not count.
        if !report.success
            && !report.abandoned
            && !env.wrecked()
            && !self.retried
            && env.run.use_tag("reroll_fail")
        {
            self.retried = true;
            self.play.end(ctx);
            let contest = env.contest;
            self.play = make(contest, env);
            ctx.audio.play("sfx/big_success", Bus::UI);
            ctx.say("The water shivers, and the moment un-happens. Mirror Calm is spent. Press Enter to go again.");
            self.phases.set(ctx, Step::Intro);
            return;
        }
        self.play.end(ctx);
        report.contest = env.contest;
        if report.salvage > 0 && !env.wrecked() {
            env.salvage(report.salvage);
        }
        report.salvage = env.salvage_gained;
        report.damage = env.damage_taken;
        if env.wrecked() {
            report.success = false;
            report.headline = format!("{} The hull gives out under you.", report.headline);
        }
        if report.success {
            ctx.audio.play("sfx/success", Bus::UI);
        } else if !report.abandoned {
            ctx.audio.play("sfx/fail", Bus::UI);
        }
        let mut parts = vec![report.headline.clone()];
        if !report.detail.is_empty() {
            parts.push(report.detail.clone());
        }
        if report.salvage > 0 {
            parts.push(format!("Salvage gained: {}.", report.salvage));
        }
        if report.damage > 0 {
            parts.push(format!("Hull damage: {}.", report.damage));
        }
        parts.push("Press Enter to continue.".into());
        ctx.say(parts.join(" "));
        self.report = Some(report);
        self.phases.set(ctx, Step::Done);
    }

    fn leave(&mut self, ctx: &mut Ctx<Saltwake>) {
        if let Some(env) = self.env.take() {
            ctx.game.run = Some(env.run);
        }
        ctx.game.report = self.report.take();
        ctx.pop_quiet();
    }

    fn open_stores(&mut self, ctx: &mut Ctx<Saltwake>) {
        let bag = self.env().run.bag.clone();
        if bag.is_empty() {
            answer(ctx, "Nothing in the stores.");
            return;
        }
        ctx.push(Stores::new(bag));
    }

    fn use_item(&mut self, ctx: &mut Ctx<Saltwake>, item: Item) {
        let env = self.env.as_mut().expect("tide aboard");
        let general = match item {
            Item::PatchKit => {
                env.run.repair(3);
                ctx.say(format!(
                    "Tar and canvas, slapped on mid-race. Hull at {}.",
                    env.run.hull
                ));
                true
            }
            Item::Ration => {
                env.run.grit = (env.run.grit + 3).min(env.run.grit_max);
                ctx.say(format!(
                    "Hot, salty, and exactly enough. Grit at {}.",
                    env.run.grit
                ));
                true
            }
            _ => false,
        };
        let used = general || self.play.use_item(ctx, env, item);
        if used {
            env.run.take_item(item);
            ctx.audio.play("sfx/pickup", Bus::UI);
        } else {
            ctx.play_ui(hearken::UiSound::Error);
            ctx.say(format!("No use for a {} here.", item.name()));
        }
    }
}

impl State<Saltwake> for ActivityScreen {
    fn name(&self) -> &'static str {
        "activity"
    }

    fn phase(&self) -> Option<&'static str> {
        Some(self.phases.name())
    }

    fn enter(&mut self, ctx: &mut Ctx<Saltwake>) {
        let music = self.play.music();
        crate::music::play(ctx, music);
        crate::music::bed(ctx, self.play.bed());
        let intro = crate::keys(
            ctx,
            &format!("{}. {}", self.play.title(), self.play.intro()),
        );
        ctx.say(intro);
        let controls = crate::keys(ctx, &format!(
            "{} Press Enter when ready. During play, {{Advice}} says what to do next, {{Status}} for status, {{Compass}} for the compass, {{Sonar}} to listen around, {{Stores}} for stores, Escape to pause.",
            self.play.controls()
        ));
        ctx.say_queued(controls);
    }

    fn cover(&mut self, _ctx: &mut Ctx<Saltwake>) {
        self.paused = true;
    }

    fn resume(&mut self, ctx: &mut Ctx<Saltwake>) {
        self.resume_quiet(ctx);
    }

    fn resume_quiet(&mut self, ctx: &mut Ctx<Saltwake>) {
        self.paused = false;
        if let Some(choice) = ctx.game.pending_choice.take() {
            match choice {
                Choice::Abandon => {
                    let report = {
                        let env = self.env.as_mut().expect("tide aboard");
                        let mut r = self.play.abandon(env);
                        r.abandoned = true;
                        r
                    };
                    self.finish(ctx, report);
                }
                Choice::Use(item) => self.use_item(ctx, item),
            }
        }
    }

    fn resume_with(&mut self, ctx: &mut Ctx<Saltwake>, result: &str) {
        self.resume_quiet(ctx);
        ctx.say(result.to_string());
    }

    fn handle_input(&mut self, ctx: &mut Ctx<Saltwake>, event: &InputEvent) {
        let action = ctx.action_for(event);
        if action == Some(Control::Repeat) {
            crate::repeat_last(ctx);
            return;
        }
        let key = event.pressed();
        match self.phases.get() {
            Step::Intro => match key {
                Some(Key::Return | Key::Space) => self.start_countdown(ctx),
                Some(Key::Escape) => ctx.push(ActivityPause::new()),
                _ => {
                    if action == Some(Control::Status) {
                        let s = self.env().run.status();
                        answer(ctx, s);
                    } else if action == Some(Control::Advice) {
                        answer(ctx, "Press Enter to start. Once you are on the water, {Advice} says what to do next.");
                    }
                }
            },
            Step::Countdown => {
                if key == Some(Key::Escape) {
                    ctx.push(ActivityPause::new());
                }
            }
            Step::Playing => {
                if key == Some(Key::Escape) {
                    ctx.push(ActivityPause::new());
                    return;
                }
                let Some(action) = action else { return };
                if event.is_repeat() {
                    return;
                }
                let env = self.env.as_mut().expect("tide aboard");
                match action {
                    Control::Status => {
                        let s = self.play.status(env);
                        answer(ctx, s);
                    }
                    Control::Compass => {
                        let s = self.play.compass(env);
                        answer(ctx, s);
                    }
                    Control::Sonar => self.play.sonar(ctx, env),
                    Control::Advice => {
                        let s = self.play.advice(env);
                        answer(ctx, s);
                    }
                    Control::Stores => self.open_stores(ctx),
                    a => self.play.input(ctx, env, a),
                }
            }
            Step::Done => {
                if matches!(key, Some(Key::Return | Key::Space | Key::Escape)) {
                    self.leave(ctx);
                }
            }
        }
    }

    fn update(&mut self, ctx: &mut Ctx<Saltwake>, dt: f64) {
        if self.paused {
            return;
        }
        let dt = dt as f32;
        match self.phases.get() {
            Step::Countdown => {
                if self.count == 0 && ctx.speech_busy() {
                    return;
                }
                self.clock += dt;
                while self.count < 3 && self.clock >= self.count as f32 * 0.7 {
                    let pitch = 1.0 + self.count as f32 * 120.0 / 440.0;
                    ctx.audio.start_with(
                        "sfx/count",
                        Bus::UI,
                        hearken::audio::Start {
                            pitch,
                            ..hearken::audio::Start::ONCE
                        },
                    );
                    self.count += 1;
                }
                if self.clock >= 2.1 {
                    ctx.audio.play("sfx/go", Bus::UI);
                    self.phases.set(ctx, Step::Playing);
                    let env = self.env.as_mut().expect("tide aboard");
                    self.play.begin(ctx, env);
                }
            }
            Step::Playing => {
                let env = self.env.as_mut().expect("tide aboard");
                env.flare = (env.flare - dt).max(0.0);
                let done = self.play.tick(ctx, env, dt);
                let done = match done {
                    Some(r) => Some(r),
                    None if env.wrecked() => {
                        Some(Report::new(false, "Water where the deck should be."))
                    }
                    None => None,
                };
                if let Some(r) = done {
                    self.finish(ctx, r);
                }
            }
            _ => {}
        }
    }

    fn lines(&self, _ctx: &Ctx<Saltwake>) -> Vec<String> {
        let mut out = vec![self.play.title()];
        if let Some(env) = &self.env {
            match self.phases.get() {
                Step::Playing => out.push(self.play.status(env)),
                _ => out.push(env.run.status()),
            }
        }
        out
    }

    fn presence(&self, _ctx: &Ctx<Saltwake>) -> Option<hearken::Presence> {
        let detail = match &self.env {
            _ if self.practice => "Practice at the quay".to_string(),
            Some(env) => env.run.region().name.clone(),
            None => String::new(),
        };
        Some(hearken::Presence::new(self.play.title()).detail(detail))
    }

    fn visuals(&self, ctx: &Ctx<Saltwake>) -> Scene {
        let mut scene = Scene::from_lines(self.lines(ctx));
        if let Some(env) = &self.env {
            if self.phases.get() != Step::Intro {
                self.play.draw(env, &mut scene);
            }
        }
        scene
    }

    fn help(&self, ctx: &Ctx<Saltwake>) -> String {
        crate::keys(ctx, &format!(
            "{} {} {{Advice}} says what to do next, {{Status}} says your status, {{Compass}} the compass, {{Sonar}} listens around, {{Stores}} opens your stores, {{Repeat}} repeats, Escape pauses.",
            self.play.intro(),
            self.play.controls()
        ))
    }
}

/// What a menu over a contest decided, for the contest to act on when it
/// comes back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Abandon,
    Use(Item),
}

/// The pause menu over a contest.
pub struct ActivityPause {
    menu: MenuCore<Self, Saltwake>,
}

impl ActivityPause {
    pub fn new() -> Self {
        ActivityPause {
            menu: MenuCore::new("Paused")
                .with_intro_help("Up and Down move, Enter chooses, Escape goes back to the water."),
        }
    }
}

impl Default for ActivityPause {
    fn default() -> Self {
        Self::new()
    }
}

impl Menu for ActivityPause {
    type Game = Saltwake;
    fn name(&self) -> &'static str {
        "pause"
    }
    fn menu(&self) -> &MenuCore<Self, Saltwake> {
        &self.menu
    }
    fn menu_mut(&mut self) -> &mut MenuCore<Self, Saltwake> {
        &mut self.menu
    }
    fn enter(&mut self, ctx: &mut Ctx<Saltwake>) {
        ctx.audio.pause_all();
        ctx.pause_event_speech();
        hearken::menu::menu_enter(self, ctx);
    }
    fn exit(&mut self, ctx: &mut Ctx<Saltwake>) {
        ctx.audio.resume_all();
        crate::music::refresh(ctx);
        ctx.resume_event_speech();
    }
    fn build_items(&mut self, _ctx: &mut Ctx<Saltwake>) -> Vec<MenuItem<Self, Saltwake>> {
        vec![
            MenuItem::new("Resume", |_s: &mut Self, ctx: &mut Ctx<Saltwake>| ctx.pop())
                .help("Back to the water."),
            MenuItem::new("Break off", |_s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                ctx.game.pending_choice = Some(Choice::Abandon);
                ctx.pop_quiet()
            })
            .help("Give up this contest. It costs a little grit and earns nothing, but nothing breaks."),
            MenuItem::new("Settings", |_s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                ctx.push(SettingsScreen::<Saltwake>::new())
            }),
            MenuItem::new("Help", |_s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                ctx.push(HelpScreen::<Saltwake>::new(HELP))
            }),
        ]
    }
}

/// The stores, opened mid-contest: pick one to use.
pub struct Stores {
    menu: MenuCore<Self, Saltwake>,
    bag: Vec<Item>,
}

impl Stores {
    pub fn new(bag: Vec<Item>) -> Self {
        Stores {
            menu: MenuCore::new("Stores"),
            bag,
        }
    }
}

impl Menu for Stores {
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
    fn enter(&mut self, ctx: &mut Ctx<Saltwake>) {
        ctx.audio.pause_all();
        hearken::menu::menu_enter(self, ctx);
    }
    fn exit(&mut self, ctx: &mut Ctx<Saltwake>) {
        ctx.audio.resume_all();
    }
    fn build_items(&mut self, _ctx: &mut Ctx<Saltwake>) -> Vec<MenuItem<Self, Saltwake>> {
        let mut items = Vec::new();
        for item in Item::ALL {
            let n = self.bag.iter().filter(|&&x| x == item).count();
            if n == 0 {
                continue;
            }
            items.push(
                MenuItem::new(
                    format!("{}, {n}", item.name()),
                    move |_s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                        ctx.game.pending_choice = Some(Choice::Use(item));
                        ctx.pop_quiet()
                    },
                )
                .help(item.describe()),
            );
        }
        items.push(MenuItem::new(
            "Close",
            |_s: &mut Self, ctx: &mut Ctx<Saltwake>| ctx.pop_quiet(),
        ));
        items
    }
}

/// The pause menu on the chart.
pub struct VoyagePause {
    menu: MenuCore<Self, Saltwake>,
}

impl VoyagePause {
    pub fn new() -> Self {
        VoyagePause {
            menu: MenuCore::new("Paused"),
        }
    }
}

impl Default for VoyagePause {
    fn default() -> Self {
        Self::new()
    }
}

impl Menu for VoyagePause {
    type Game = Saltwake;
    fn name(&self) -> &'static str {
        "pause"
    }
    fn menu(&self) -> &MenuCore<Self, Saltwake> {
        &self.menu
    }
    fn menu_mut(&mut self) -> &mut MenuCore<Self, Saltwake> {
        &mut self.menu
    }
    fn build_items(&mut self, _ctx: &mut Ctx<Saltwake>) -> Vec<MenuItem<Self, Saltwake>> {
        vec![
            MenuItem::new("Resume", |_s: &mut Self, ctx: &mut Ctx<Saltwake>| ctx.pop()),
            MenuItem::new("Settings", |_s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                ctx.push(SettingsScreen::<Saltwake>::new())
            }),
            MenuItem::new("Help", |_s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                ctx.push(HelpScreen::<Saltwake>::new(HELP))
            }),
            MenuItem::new(
                "Save and go to the title",
                |_s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                    let vault = &mut ctx.vault;
                    ctx.game.save(vault);
                    ctx.game.run = None;
                    ctx.reset_to(crate::Title::new());
                },
            )
            .help("The tide waits where you left it: Continue the tide picks it up."),
            MenuItem::new("Quit", |_s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                let vault = &mut ctx.vault;
                ctx.game.save(vault);
                ctx.quit()
            })
            .help("Saves the tide and closes the game."),
        ]
    }
}
