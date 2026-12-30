//! The quay's records: a paged reader, and lists built from the profile
//! (the Almanac, Ties, Memories, achievements, the sea chest, the
//! Chronicle).

use hearken::menu::{Menu, MenuCore, MenuItem};
use hearken::{Ctx, InputEvent, Key, State};

use crate::data;
use crate::story::story;
use crate::{Control, Saltwake};

/// Reads paragraphs one at a time: Down or Enter on, Up back.
pub struct Reader {
    title: String,
    paras: Vec<String>,
    at: usize,
}

impl Reader {
    pub fn new(title: impl Into<String>, paras: Vec<String>) -> Self {
        Reader {
            title: title.into(),
            paras,
            at: 0,
        }
    }

    fn speak(&self, ctx: &mut Ctx<Saltwake>) {
        if let Some(p) = self.paras.get(self.at) {
            if !crate::voice::play(ctx, p) {
                ctx.say(p.clone());
                if self.at + 1 == self.paras.len() {
                    ctx.say_queued("End. Escape to close.");
                }
            }
        }
    }
}

impl State<Saltwake> for Reader {
    fn name(&self) -> &'static str {
        "reader"
    }

    fn enter(&mut self, ctx: &mut Ctx<Saltwake>) {
        if let Some(p) = self.paras.first() {
            if crate::voice::play(ctx, p) {
                return;
            }
        }
        ctx.say(format!("{}.", self.title.trim_end_matches('.')));
        if let Some(p) = self.paras.first() {
            ctx.say_queued(p.clone());
            if self.paras.len() == 1 {
                ctx.say_queued("End. Escape to close.");
            }
        }
    }

    fn exit(&mut self, ctx: &mut Ctx<Saltwake>) {
        crate::voice::stop(ctx);
    }

    fn update(&mut self, ctx: &mut Ctx<Saltwake>, _dt: f64) {
        crate::voice::tick(ctx);
    }

    fn handle_input(&mut self, ctx: &mut Ctx<Saltwake>, event: &InputEvent) {
        if ctx.action_for(event) == Some(Control::Repeat) {
            if !crate::voice::repeat(ctx) {
                self.speak(ctx);
            }
            return;
        }
        match event.pressed() {
            Some(Key::Down | Key::Return | Key::Space) => {
                if self.at + 1 < self.paras.len() {
                    self.at += 1;
                    self.speak(ctx);
                } else {
                    crate::voice::stop(ctx);
                    ctx.pop();
                }
            }
            Some(Key::Up) => {
                self.at = self.at.saturating_sub(1);
                self.speak(ctx);
            }
            Some(Key::Home) => {
                self.at = 0;
                self.speak(ctx);
            }
            Some(Key::Escape) => {
                crate::voice::stop(ctx);
                ctx.play_ui(hearken::UiSound::Back);
                ctx.pop();
            }
            _ => {}
        }
    }

    fn lines(&self, _ctx: &Ctx<Saltwake>) -> Vec<String> {
        vec![
            self.title.clone(),
            self.paras.get(self.at).cloned().unwrap_or_default(),
        ]
    }

    fn help(&self, _ctx: &Ctx<Saltwake>) -> String {
        "Down or Enter reads on, Up reads back, Home goes to the start, Escape closes.".into()
    }
}

/// One row of a list: what it says, its F1 help, and what Enter opens.
pub struct Entry {
    pub label: String,
    pub help: String,
    pub open: Option<Open>,
}

type Build<T> = Box<dyn Fn(&Ctx<Saltwake>) -> T>;

pub enum Open {
    Read(String, Vec<String>),
    List(Build<Listing>),
    Say(String),
}

impl Entry {
    pub fn new(label: impl Into<String>) -> Self {
        Entry {
            label: label.into(),
            help: String::new(),
            open: None,
        }
    }
    pub fn help(mut self, h: impl Into<String>) -> Self {
        self.help = h.into();
        self
    }
    pub fn read(mut self, title: impl Into<String>, paras: Vec<String>) -> Self {
        self.open = Some(Open::Read(title.into(), paras));
        self
    }
    pub fn list(mut self, f: impl Fn(&Ctx<Saltwake>) -> Listing + 'static) -> Self {
        self.open = Some(Open::List(Box::new(f)));
        self
    }
    pub fn say(mut self, s: impl Into<String>) -> Self {
        self.open = Some(Open::Say(s.into()));
        self
    }
}

/// A list screen whose rows are rebuilt from the profile each time it
/// shows.
pub struct Listing {
    menu: MenuCore<Self, Saltwake>,
    build: Build<Vec<Entry>>,
    intro: String,
}

impl Listing {
    pub fn new(
        title: impl Into<String>,
        intro: impl Into<String>,
        build: impl Fn(&Ctx<Saltwake>) -> Vec<Entry> + 'static,
    ) -> Self {
        Listing {
            menu: MenuCore::new(title),
            build: Box::new(build),
            intro: intro.into(),
        }
    }
}

impl Menu for Listing {
    type Game = Saltwake;

    fn name(&self) -> &'static str {
        "listing"
    }
    fn menu(&self) -> &MenuCore<Self, Saltwake> {
        &self.menu
    }
    fn menu_mut(&mut self) -> &mut MenuCore<Self, Saltwake> {
        &mut self.menu
    }

    fn enter(&mut self, ctx: &mut Ctx<Saltwake>) {
        hearken::menu::menu_enter(self, ctx);
        if !self.intro.is_empty() {
            let intro = self.intro.clone();
            ctx.say_queued(intro);
        }
    }

    fn build_items(&mut self, ctx: &mut Ctx<Saltwake>) -> Vec<MenuItem<Self, Saltwake>> {
        let entries = (self.build)(ctx);
        let mut items = Vec::new();
        for e in entries {
            let help = e.help.clone();
            let item = match e.open {
                Some(Open::Read(title, paras)) => {
                    MenuItem::new(e.label, move |_s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                        ctx.push(Reader::new(title.clone(), paras.clone()))
                    })
                }
                Some(Open::List(f)) => {
                    MenuItem::new(e.label, move |_s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                        let l = f(ctx);
                        ctx.push(l)
                    })
                }
                Some(Open::Say(text)) => {
                    MenuItem::new(e.label, move |_s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                        ctx.say(text.clone())
                    })
                }
                None => {
                    let h = help.clone();
                    MenuItem::new(e.label, move |_s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                        if !h.is_empty() {
                            ctx.say(h.clone())
                        }
                    })
                }
            };
            items.push(if help.is_empty() {
                item
            } else {
                item.help(help)
            });
        }
        items.push(MenuItem::new(
            "Close",
            |_s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                ctx.play_ui(hearken::UiSound::Back);
                ctx.pop()
            },
        ));
        items
    }
}

// ---- the quay's books -------------------------------------------------------

pub fn almanac() -> Listing {
    Listing::new("The Drowned Almanac", "", |ctx: &Ctx<Saltwake>| {
        let held = &ctx.game.profile.almanac;
        let c = data::content();
        let mut out = Vec::new();
        for v in &c.volumes {
            let total = c.pages.iter().filter(|p| p.volume == v.id).count();
            let have = c
                .pages
                .iter()
                .filter(|p| p.volume == v.id && held.contains(&p.id))
                .count();
            let vid = v.id.clone();
            let vtitle = v.title.clone();
            out.push(
                Entry::new(format!("{}, {have} of {total} pages", v.title))
                    .help(v.description.clone())
                    .list(move |_ctx: &Ctx<Saltwake>| volume(&vid, &vtitle)),
            );
        }
        out
    })
    .with_intro(|ctx| {
        format!(
            "{} pages recovered of {}.",
            ctx.game.profile.almanac.len(),
            data::content().pages.len()
        )
    })
}

fn volume(id: &str, title: &str) -> Listing {
    let id = id.to_string();
    Listing::new(title.to_string(), "", move |ctx: &Ctx<Saltwake>| {
        let held = &ctx.game.profile.almanac;
        let mut out: Vec<Entry> = data::content()
            .pages
            .iter()
            .filter(|p| p.volume == id && held.contains(&p.id))
            .map(|p| Entry::new(p.title.clone()).read(p.title.clone(), p.text.clone()))
            .collect();
        if out.is_empty() {
            out.push(Entry::new("No pages from this volume yet.").help(
                "Pages come from the story, and loose ones wash up from dives, fishing and drifting salvage.",
            ));
        }
        out
    })
}

impl Listing {
    /// An intro worked out when the list opens.
    pub fn with_intro(self, f: impl Fn(&Ctx<Saltwake>) -> String + 'static) -> Self {
        let build = self.build;
        let title = self.menu.title.clone();
        let f = std::rc::Rc::new(f);
        Listing {
            menu: MenuCore::new(title),
            intro: String::new(),
            build: Box::new(move |ctx| {
                let mut v = build(ctx);
                v.insert(0, Entry::new(f(ctx)));
                v
            }),
        }
    }
}

const LEVELS: [(i64, &str); 6] = [
    (8, "family in all but paper"),
    (6, "fast friends"),
    (4, "trusted"),
    (2, "warming to you"),
    (1, "newly acquainted"),
    (0, "strangers, so far"),
];

type Bonds = &'static [(&'static str, &'static str)];

const PEOPLE: [(&str, &str, &str, Bonds); 8] = [
    (
        "odessa",
        "Odessa, the harbormaster",
        "met_odessa",
        &[
            ("recognized", "She knows who the sea gave back."),
            ("odessa_sworn", "Sworn crew: boards dry, lines free."),
        ],
    ),
    (
        "mirabel",
        "Mirabel, behind the bar",
        "met_mirabel",
        &[
            (
                "knows_rens_chowder",
                "She taught you Ren's chowder, off the page.",
            ),
            (
                "mirabel_truth",
                "She knows the captain, and paid an installment back.",
            ),
        ],
    ),
    (
        "brick",
        "Brick, the old champion",
        "met_brick",
        &[
            ("brick_truth", "He told you about year seven."),
            (
                "brick_coaching",
                "He coaches you at first light, from the wall.",
            ),
            ("brick_riding", "He is back on the water."),
            (
                "brick_entered",
                "Entered for the invitational, with you as his second.",
            ),
        ],
    ),
    (
        "nereus",
        "Nereus, keeper of the Almanac",
        "met_nereus",
        &[
            (
                "nereus_diving",
                "Diving again. The slate tally is climbing.",
            ),
            (
                "nereus_new_book",
                "Keeping the new book: Greywater, living.",
            ),
        ],
    ),
    (
        "cass",
        "Cass Veyle, your rival",
        "met_cass",
        &[
            ("cass_knows", "She knows whose record she has been chasing."),
            ("cass_listening", "Learning to hear the water."),
            ("cass_heard", "She beat you fair, racing the water itself."),
        ],
    ),
    (
        "sefton",
        "Sefton, the chandler",
        "met_sefton",
        &[
            ("sefton_tithe", "You carry his storm tithe."),
            (
                "brothers_reconciled",
                "Aldous came home when the season turned.",
            ),
        ],
    ),
    (
        "keeper",
        "Edras, the Keeper",
        "met_keeper",
        &[
            (
                "promised_keeper",
                "You promised him you would finish the rescue.",
            ),
            ("liss_saved", "His daughter is home. The lamp rests."),
        ],
    ),
    (
        "liss",
        "Liss, the lamp keeper's girl",
        "liss_saved",
        &[
            ("key_answered", "The brass key is home in its locker."),
            ("liss_apprentice", "Your apprentice. Her light rides home."),
        ],
    ),
];

pub fn ties() -> Listing {
    Listing::new(
        "Ties",
        "How the quay holds you, one person at a time. F1 on a name for the detail.",
        |ctx: &Ctx<Saltwake>| {
            let p = &ctx.game.profile;
            let mut out = Vec::new();
            for (id, name, gate, bonds) in PEOPLE {
                if p.quality(gate) == 0 {
                    continue;
                }
                let a = p.quality(&format!("affinity_{id}"));
                let level = LEVELS
                    .iter()
                    .find(|(f, _)| a >= *f)
                    .map(|l| l.1)
                    .unwrap_or("strangers");
                let mut detail = vec![format!("Regard {a}.")];
                detail.extend(
                    bonds
                        .iter()
                        .filter(|(q, _)| p.quality(q) > 0)
                        .map(|(_, t)| t.to_string()),
                );
                let detail = detail.join(" ");
                out.push(
                    Entry::new(format!("{name}: {level}"))
                        .help(detail.clone())
                        .say(detail),
                );
            }
            if out.is_empty() {
                out.push(Entry::new("Nobody at the quay knows you yet.").help(
                    "Talk to people at the Brinehouse and around the harbour. Ties grow from there.",
                ));
            }
            out
        },
    )
}

/// Who told each storylet, for Memories.
fn teller(s: &crate::story::Storylet) -> String {
    if !s.speaker.is_empty() {
        return s.speaker.clone();
    }
    match s.source {
        "sea_events" | "beacons" => "The water".into(),
        "wrecks" | "homecomings" | "embark" => "The tides".into(),
        "bosses" => "The wardens".into(),
        _ => "The story".into(),
    }
}

pub fn memories() -> Listing {
    Listing::new(
        "Memories",
        "Everything you have heard, by who told it.",
        |ctx: &Ctx<Saltwake>| {
            let p = &ctx.game.profile;
            let mut tellers: Vec<String> = Vec::new();
            for s in story().storylets.iter().filter(|s| p.has_seen(&s.id)) {
                let t = teller(s);
                if !tellers.contains(&t) {
                    tellers.push(t);
                }
            }
            let mut out = Vec::new();
            for t in tellers {
                let n = story()
                    .storylets
                    .iter()
                    .filter(|s| p.has_seen(&s.id) && teller(s) == t)
                    .count();
                let name = t.clone();
                out.push(
                    Entry::new(format!(
                        "{t}, {}",
                        crate::words::count(n as i64, "memory", "memories")
                    ))
                    .list(move |_ctx: &Ctx<Saltwake>| told_by(&name)),
                );
            }
            if out.is_empty() {
                out.push(Entry::new(
                    "Nothing yet. The quay is waiting to talk to you.",
                ));
            }
            out
        },
    )
}

fn told_by(name: &str) -> Listing {
    let name = name.to_string();
    Listing::new(name.clone(), "", move |ctx: &Ctx<Saltwake>| {
        let p = &ctx.game.profile;
        story()
            .storylets
            .iter()
            .filter(|s| p.has_seen(&s.id) && teller(s) == name)
            .map(|s| {
                let title = if s.title.is_empty() {
                    "A moment".to_string()
                } else {
                    s.title.clone()
                };
                let mut paras = s.pages.clone();
                if paras.is_empty() {
                    paras.push("A moment with no words to it.".into());
                }
                Entry::new(title.clone()).read(title, paras)
            })
            .collect()
    })
}

pub const HIDDEN_NAME: &str = "A secret the sea is keeping";

pub fn achievements() -> Listing {
    Listing::new("Achievements", "", |ctx: &Ctx<Saltwake>| {
        let p = &ctx.game.profile;
        let c = data::content();
        let mut out = vec![Entry::new(format!(
            "{} of {} made.",
            p.achievements.len(),
            c.achievements.len()
        ))];
        for cat in &c.categories {
            let all: Vec<_> = c
                .achievements
                .iter()
                .filter(|a| a.category == cat.id)
                .collect();
            let made = all
                .iter()
                .filter(|a| p.achievements.contains_key(&a.id))
                .count();
            let cid = cat.id.clone();
            let ctitle = cat.title.clone();
            out.push(
                Entry::new(format!("{}, {made} of {}", cat.title, all.len()))
                    .help(cat.description.clone())
                    .list(move |_ctx: &Ctx<Saltwake>| category(&cid, &ctitle)),
            );
        }
        out
    })
}

fn category(id: &str, title: &str) -> Listing {
    let id = id.to_string();
    Listing::new(title.to_string(), "", move |ctx: &Ctx<Saltwake>| {
        let p = &ctx.game.profile;
        data::content()
            .achievements
            .iter()
            .filter(|a| a.category == id)
            .map(|a| {
                if p.achievements.contains_key(&a.id) {
                    Entry::new(format!("{}, made", a.name)).help(a.description.clone()).say(a.description.clone())
                } else if a.hidden {
                    Entry::new(HIDDEN_NAME).help(
                        "Some marks name themselves only when made. Follow the story; the sea will tell you.",
                    )
                } else {
                    Entry::new(format!("{}, waiting", a.name)).help(a.description.clone()).say(a.description.clone())
                }
            })
            .collect()
    })
}

pub fn sea_chest() -> Listing {
    Listing::new(
        "The sea chest",
        "Keepsakes the water gave back, and who they belong to.",
        |ctx: &Ctx<Saltwake>| {
            let p = &ctx.game.profile;
            let mut out = Vec::new();
            for id in &p.keepsakes {
                if let Some(k) = data::keepsake(id) {
                    out.push(
                        Entry::new(format!("{}, waiting for its owner", k.name))
                            .help(k.hint.clone())
                            .read(k.name.clone(), vec![k.found.clone(), k.hint.clone()]),
                    );
                }
            }
            for id in &p.keepsakes_delivered {
                if let Some(k) = data::keepsake(id) {
                    out.push(
                        Entry::new(format!("{}, home again", k.name))
                            .read(k.name.clone(), vec![k.found.clone()]),
                    );
                }
            }
            if out.is_empty() {
                out.push(Entry::new("Empty, so far.").help(
                    "Now and then a dive brings up something that was somebody's. It rides home in here.",
                ));
            }
            out
        },
    )
}

pub fn chronicle() -> Listing {
    Listing::new("Chronicle", "", |ctx: &Ctx<Saltwake>| {
        let p = &ctx.game.profile;
        let mut lines = vec![
            format!(
                "Tides: {}. Homecomings: {}. Wrecks: {}.",
                p.tides, p.homecomings, p.wrecks
            ),
            format!(
                "Renown {}, level {}.{}",
                p.renown,
                p.renown_level(),
                p.renown_to_next()
                    .map(|n| format!(" {n} to the next level."))
                    .unwrap_or_default()
            ),
            format!(
                "Pearls in hand: {}. Salvage hauled, all told: {}.",
                p.pearls,
                p.stat("salvage_lifetime")
            ),
            format!(
                "Races won: {}. Slaloms cleared: {}. Dives: {}. Storms crossed: {}.",
                p.stat("races_won"),
                p.stat("slaloms_cleared"),
                p.stat("dives_completed"),
                p.stat("storms_survived")
            ),
            format!(
                "Fish landed: {}. Swimmers rescued: {}. Caches hauled: {}.",
                p.stat("fish_caught"),
                p.stat("rescues"),
                p.stat("caches_hauled")
            ),
            format!(
                "Elites beaten: {}. Wardens beaten: {}. Deepest reach: {}.",
                p.stat("elites_beaten"),
                p.stat("bosses_beaten"),
                p.deepest_region
            ),
            format!(
                "Almanac pages: {}. Achievements: {} of {}. Tide Marks: {}.",
                p.almanac.len(),
                p.achievements.len(),
                data::content().achievements.len(),
                p.tide_marks
            ),
        ];
        let best: Vec<String> = ["best_race", "best_slalom", "best_fish", "deepest_dive"]
            .iter()
            .filter_map(|k| {
                let v = p.quality(k);
                (v > 0).then(|| match *k {
                    "best_race" => format!("Best race time: {:.1} seconds.", v as f64 / 10.0),
                    "best_slalom" => format!("Best slalom time: {:.1} seconds.", v as f64 / 10.0),
                    "best_fish" => format!("Heaviest fish: {} kilograms.", v),
                    _ => format!("Deepest dive: deck {}.", v),
                })
            })
            .collect();
        lines.extend(best);
        lines.into_iter().map(Entry::new).collect()
    })
}
