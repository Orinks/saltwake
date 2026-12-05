//! Greywater Quay: the hub between tides. The tavern crowd whose arcs
//! deepen with every run, the shipyard and chandlery that spend pearls,
//! the records that keep the story, and the dock where tides start.

use hearken::menu::{Label, Menu, MenuCore, MenuItem};
use hearken::screens::{HelpScreen, SettingsScreen};
use hearken::soundtrack::SoundtrackScreen;
use hearken::{Bus, Ctx};

use crate::books;
use crate::run::{open_regions, Run};
use crate::storylet::maybe_play;
use crate::{data, music, rng::Rng, Saltwake, Voyage, HELP};

pub const MAX_TIDE_MARKS: i64 = 5;

pub struct Quay {
    menu: MenuCore<Self, Saltwake>,
    arrived: bool,
}

impl Quay {
    pub fn new() -> Self {
        Quay {
            menu: MenuCore::new("Greywater Quay"),
            arrived: false,
        }
    }
}

impl Default for Quay {
    fn default() -> Self {
        Self::new()
    }
}

fn talk(ctx: &mut Ctx<Saltwake>, who: &str, fallback: &str) {
    if !maybe_play(ctx, &format!("talk_{who}"), None) {
        ctx.say(fallback.to_string());
    }
}

/// What the vessel is like to sail, beyond its numbers.
pub fn vessel_trait(id: &str) -> &'static str {
    match id {
        "skiff" => "Forgiving: the first hull hit in each contest does half damage. Steady and middling at everything.",
        "wavecutter" => "A jet ski: turns and leaps quickest and scores double for jumps, but carries one swimmer and feels every wave.",
        "pelican" => "Twin hulls: slow, but broadside waves do half damage, and it carries four swimmers.",
        "dredger" => "A winch: the strongbox never slows a dive or costs extra breath, every cache found below is worth one more, and drifting crates come aboard at any speed from further off.",
        "swift" => "The fastest hull on the coast, and it drafts: run close behind a rival and you gain speed.",
        "lantern_jane" => "Her lantern: in storms and fog it calls the nearest danger before you reach it. Sure in every water.",
        _ => "",
    }
}

fn vessel_open(ctx: &Ctx<Saltwake>, id: &str) -> Result<(), String> {
    let p = &ctx.game.profile;
    let need = |lvl: i64| -> Result<(), String> {
        if p.renown_level() >= lvl {
            Ok(())
        } else {
            Err(format!("Needs renown level {lvl}."))
        }
    };
    match id {
        "wavecutter" => need(1),
        "pelican" => need(2),
        "dredger" => need(3),
        "swift" if p.quality("cleared_shallows") > 0 => Ok(()),
        "swift" => Err("Beat the Shallows Regatta first.".into()),
        _ => Ok(()),
    }
}

impl Menu for Quay {
    type Game = Saltwake;

    fn name(&self) -> &'static str {
        "quay"
    }
    fn menu(&self) -> &MenuCore<Self, Saltwake> {
        &self.menu
    }
    fn menu_mut(&mut self) -> &mut MenuCore<Self, Saltwake> {
        &mut self.menu
    }

    fn enter(&mut self, ctx: &mut Ctx<Saltwake>) {
        music::play(ctx, "music/greywater_quay");
        music::bed(ctx, "amb/quay");
        if !self.arrived {
            self.arrived = true;
            let p = &ctx.game.profile;
            if p.tides == 0 && !p.has_seen("arrival_01") && maybe_play(ctx, "quay_arrival", None) {
                return;
            }
        }
        hearken::menu::menu_enter(self, ctx);
        let p = &ctx.game.profile;
        let vessel = data::vessel(p.vessel_id()).name.clone();
        ctx.say_queued(format!(
            "Pearls: {}. Renown level {}. Vessel: {vessel}.",
            p.pearls,
            p.renown_level()
        ));
        if ctx.game.profile.tides == 0 {
            ctx.say_queued("New to the water? Practice walks you through every contest.");
        }
        crate::announce_achievements(ctx);
    }

    fn presence(&self, ctx: &Ctx<Saltwake>) -> Option<hearken::Presence> {
        let vessel = data::vessel(ctx.game.profile.vessel_id()).name.clone();
        Some(hearken::Presence::new("At Greywater Quay").detail(format!(
            "Renown level {}, the {vessel}",
            ctx.game.profile.renown_level()
        )))
    }

    fn resume(&mut self, ctx: &mut Ctx<Saltwake>) {
        music::play(ctx, "music/greywater_quay");
        music::bed(ctx, "amb/quay");
        self.refresh(ctx, true);
        self.announce(ctx);
    }

    fn resume_quiet(&mut self, ctx: &mut Ctx<Saltwake>) {
        music::play(ctx, "music/greywater_quay");
        music::bed(ctx, "amb/quay");
        self.refresh(ctx, true);
        let current = self.current_text(ctx);
        ctx.say_queued(current);
    }

    fn build_items(&mut self, ctx: &mut Ctx<Saltwake>) -> Vec<MenuItem<Self, Saltwake>> {
        let p = &ctx.game.profile;
        let mut items = vec![
            MenuItem::new("Set out on the tide", |_s: &mut Self, ctx: &mut Ctx<Saltwake>| embark(ctx))
                .help("Begin a tide. What you bring home is banked as pearls; a wreck banks half."),
            MenuItem::new("Practice", |_s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                ctx.push(crate::practice::Practice::new())
            })
            .help("A walkthrough of every contest, then a try on calm water. Nothing is won or lost."),
            MenuItem::new("The Brinehouse tavern", |_s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                ctx.push(Tavern::new())
            })
            .help("Talk to the regulars. Their stories grow with your renown and your deeds."),
            MenuItem::new("Harbourmaster's office", |_s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                talk(ctx, "odessa", "Odessa glances up from the ledger. \"Nothing new on my desk. Go make something happen, Tideborn.\"")
            })
            .help("Odessa keeps the ledgers, the grudges and the loaner skiff."),
        ];
        if p.quality("lighthouse_open") > 0 {
            items.push(
                MenuItem::new("The lighthouse stair", |_s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                    if !maybe_play(ctx, "lighthouse", None) {
                        ctx.say("The lamp turns. The Keeper does not. \"Come back when the sea has said something worth repeating.\"");
                    }
                })
                .help("The Keeper sees further than the lamp does."),
            );
        }
        items.extend([
            MenuItem::new("Shipyard", |_s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                ctx.push(Shipyard::new())
            })
            .help("Buy and choose vessels. Each sails differently."),
            MenuItem::new("Chandlery", |_s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                ctx.push(Chandlery::new())
            })
            .help("Permanent gear, bought with pearls."),
            MenuItem::new(
                "The Drowned Almanac",
                |_s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                    music::play(ctx, "music/quiet_lines");
                    ctx.push(books::almanac())
                },
            )
            .help("Read the recovered pages of the book the sea is writing about you."),
            MenuItem::new("Ties", |_s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                ctx.push(books::ties())
            })
            .help("Where you stand with the people of the quay."),
            MenuItem::new("Memories", |_s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                ctx.push(books::memories())
            })
            .help("Go back through the story you have heard, teller by teller."),
            MenuItem::new("Sea chest", |_s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                ctx.push(books::sea_chest())
            })
            .help("Keepsakes the water gave back, and who they belong to."),
            MenuItem::new("Achievements", |_s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                ctx.push(books::achievements())
            })
            .help("The coast's marks: made, waiting and secret."),
            MenuItem::new("Chronicle", |_s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                ctx.push(books::chronicle())
            })
            .help("Your record across every tide."),
            MenuItem::new("Soundtrack", |_s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                ctx.push(SoundtrackScreen::<Saltwake>::new())
            })
            .help("Listen to the music you have heard so far."),
        ]);
        if p.quality("cleared_glass_squall") > 0 {
            items.push(
                MenuItem::new(
                    Label::dynamic(|_s: &Self, ctx: &Ctx<Saltwake>| {
                        format!("Tide Marks: {}", ctx.game.profile.tide_marks)
                    }),
                    |_s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                        ctx.say("Left and Right set the Tide Marks for your next tide.")
                    },
                )
                .help("Each mark makes every reach harder by 8 percent and banks 10 percent more pearls. Left and Right change it.")
                .adjustable(|_s: &mut Self, ctx: &mut Ctx<Saltwake>, d| {
                    let p = &mut ctx.game.profile;
                    p.tide_marks = (p.tide_marks + d as i64).clamp(0, MAX_TIDE_MARKS);
                    let vault = &mut ctx.vault;
                    ctx.game.profile.save(vault);
                }),
            );
        }
        items.extend([
            MenuItem::new("Settings", |_s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                ctx.push(SettingsScreen::<Saltwake>::new())
            })
            .help("Speech, volume, controls, reaction time and steering."),
            MenuItem::new("How to play", |_s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                ctx.push(HelpScreen::<Saltwake>::new(HELP))
            }),
            MenuItem::new(
                "Back to the title",
                |_s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                    let vault = &mut ctx.vault;
                    ctx.game.profile.save(vault);
                    ctx.play_ui(hearken::UiSound::Back);
                    ctx.pop()
                },
            )
            .help("Everything is saved."),
        ]);
        items
    }

    fn on_escape(&mut self, ctx: &mut Ctx<Saltwake>) {
        let vault = &mut ctx.vault;
        ctx.game.profile.save(vault);
        ctx.play_ui(hearken::UiSound::Back);
        ctx.pop();
    }
}

/// Starts a tide: the cast-off line, the embark storylet if one is due,
/// then the chart.
pub fn embark(ctx: &mut Ctx<Saltwake>) {
    let regions = open_regions(&ctx.game.profile);
    ctx.game.profile.tides += 1;
    let run = Run::new(&ctx.game.profile, regions.clone(), Rng::from_clock());
    let vessel = data::vessel(&run.vessel_id).name.clone();
    ctx.game.run = Some(run);
    let vault = &mut ctx.vault;
    ctx.game.save(vault);
    ctx.say(format!(
        "Tide {}. You cast off in the {vessel}. {} open before you.",
        ctx.game.profile.tides,
        crate::words::count(regions.len() as i64, "reach lies", "reaches lie")
    ));
    let start = |ctx: &mut Ctx<Saltwake>| ctx.reset_to(Voyage::new());
    if !maybe_play(ctx, "embark", Some(Box::new(start))) {
        start(ctx);
    }
}

// ---- the tavern ---------------------------------------------------------------

pub struct Tavern {
    menu: MenuCore<Self, Saltwake>,
}

impl Tavern {
    fn new() -> Self {
        Tavern {
            menu: MenuCore::new(
                "The Brinehouse. Low beams, lamp smoke, the day's arguments in progress",
            ),
        }
    }
}

const CROWD: [(&str, &str, &str); 7] = [
    ("odessa", "Odessa, the harbourmaster", "Odessa raises one finger: wait. Then, eventually: \"Still floating? Good. Keep doing that.\""),
    ("mirabel", "Mirabel, behind the bar", "Mirabel slides you something warm without being asked. \"On the house. You look like a chapter that hasn't been written yet.\""),
    ("brick", "Brick, by the window with his trophies", "Brick polishes a trophy with his sleeve. \"Tide's wrong for talking. Go ride something.\""),
    ("nereus", "Nereus, ink-stained, surrounded by charts", "Nereus doesn't look up from his charts. \"Unless you've brought me a page, I am professionally asleep.\""),
    ("cass", "Cass Veyle, your rival, pretending not to wait for you", "Cass looks you over like a race she's already won. \"Rest day? Didn't think you believed in those.\""),
    ("sefton", "Sefton, the chandler, muttering over knots", "Sefton ties a knot, unties it, ties it better. \"Sea's holding its breath. Bad sign or no sign at all.\""),
    ("liss", "Liss, the lamp keeper's girl, holding court", "Liss is doing tide arithmetic in chalk and defending it from the rag. \"Homework,\" she says darkly, the way other sailors say weather. \"A keeper's girl logs her water. I'm logging.\""),
];

impl Menu for Tavern {
    type Game = Saltwake;
    fn name(&self) -> &'static str {
        "tavern"
    }
    fn menu(&self) -> &MenuCore<Self, Saltwake> {
        &self.menu
    }
    fn menu_mut(&mut self) -> &mut MenuCore<Self, Saltwake> {
        &mut self.menu
    }
    fn build_items(&mut self, ctx: &mut Ctx<Saltwake>) -> Vec<MenuItem<Self, Saltwake>> {
        let liss = ctx.game.profile.quality("liss_saved") > 0;
        let mut items: Vec<MenuItem<Self, Saltwake>> = CROWD
            .iter()
            .filter(|(id, _, _)| *id != "liss" || liss)
            .map(|&(id, label, fallback)| {
                MenuItem::new(label, move |_s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                    talk(ctx, id, fallback)
                })
            })
            .collect();
        items.push(MenuItem::new(
            "Back to the quay",
            |_s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                ctx.play_ui(hearken::UiSound::Back);
                ctx.pop()
            },
        ));
        items
    }
    fn resume_quiet(&mut self, ctx: &mut Ctx<Saltwake>) {
        self.refresh(ctx, true);
        let current = self.current_text(ctx);
        ctx.say_queued(current);
    }
}

// ---- the shipyard ------------------------------------------------------------------

pub struct Shipyard {
    menu: MenuCore<Self, Saltwake>,
}

impl Shipyard {
    fn new() -> Self {
        Shipyard {
            menu: MenuCore::new("The shipyard. F1 on any hull for how she sails"),
        }
    }
}

fn handling(v: &data::Vessel) -> String {
    let h = crate::activity::helm::Handling::of(&v.id);
    format!(
        "Hull {}, grit {}. Top speed {} knots, {} turning.",
        v.hull,
        v.grit,
        (h.top_speed * 1.94).round(),
        if h.turn_rate >= 70.0 {
            "quick"
        } else if h.turn_rate >= 55.0 {
            "steady"
        } else {
            "slow"
        }
    )
}

impl Menu for Shipyard {
    type Game = Saltwake;
    fn name(&self) -> &'static str {
        "shipyard"
    }
    fn menu(&self) -> &MenuCore<Self, Saltwake> {
        &self.menu
    }
    fn menu_mut(&mut self) -> &mut MenuCore<Self, Saltwake> {
        &mut self.menu
    }
    fn build_items(&mut self, ctx: &mut Ctx<Saltwake>) -> Vec<MenuItem<Self, Saltwake>> {
        let p = &ctx.game.profile;
        let active = p.vessel_id().to_string();
        let mut items = vec![MenuItem::inert(format!("Pearls: {}.", p.pearls))];
        for v in &data::content().vessels {
            let id = v.id.clone();
            let about = format!("{} {} {}", v.description, handling(v), vessel_trait(&v.id));
            if p.unlocked_vessels.contains(&v.id) {
                let label = if v.id == active {
                    format!("{}, your vessel", v.name)
                } else {
                    format!("{}, owned", v.name)
                };
                items.push(
                    MenuItem::new(label, move |_s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                        ctx.game.profile.active_vessel = id.clone();
                        let vault = &mut ctx.vault;
                        ctx.game.profile.save(vault);
                        let v = data::vessel(&id);
                        ctx.say(format!(
                            "{} is now your vessel. {}",
                            v.name,
                            vessel_trait(&id)
                        ));
                    })
                    .help(about),
                );
            } else if v.id != "lantern_jane" {
                let open = vessel_open(ctx, &v.id);
                let cost = v.cost as i64;
                let help = match &open {
                    Ok(()) => about,
                    Err(why) => format!("{about} {why}"),
                };
                items.push(
                    MenuItem::new(
                        format!("{}, {} pearls", v.name, v.cost),
                        move |_s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                            if let Err(why) = vessel_open(ctx, &id) {
                                ctx.play_ui(hearken::UiSound::Error);
                                ctx.say(why);
                                return;
                            }
                            let p = &mut ctx.game.profile;
                            if p.pearls < cost {
                                let short = cost - p.pearls;
                                ctx.play_ui(hearken::UiSound::Error);
                                ctx.say(format!("You need {short} more pearls."));
                                return;
                            }
                            p.pearls -= cost;
                            p.unlocked_vessels.push(id.clone());
                            p.active_vessel = id.clone();
                            let left = p.pearls;
                            let vault = &mut ctx.vault;
                            ctx.game.profile.save(vault);
                            ctx.audio.play("sfx/big_success", Bus::UI);
                            ctx.say(format!(
                                "Sold. The {} is yours and waiting at the dock. {left} pearls remain.",
                                data::vessel(&id).name
                            ));
                        },
                    )
                    .select_sound(None)
                    .help(help),
                );
            }
        }
        items.push(MenuItem::new(
            "Back to the quay",
            |_s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                ctx.play_ui(hearken::UiSound::Back);
                ctx.pop()
            },
        ));
        items
    }
}

// ---- the chandlery -----------------------------------------------------------------

pub struct Chandlery {
    menu: MenuCore<Self, Saltwake>,
}

impl Chandlery {
    fn new() -> Self {
        Chandlery {
            menu: MenuCore::new(
                "Sefton's chandlery. Rope, tar and opinions. F1 for what each piece does",
            ),
        }
    }
}

impl Menu for Chandlery {
    type Game = Saltwake;
    fn name(&self) -> &'static str {
        "chandlery"
    }
    fn menu(&self) -> &MenuCore<Self, Saltwake> {
        &self.menu
    }
    fn menu_mut(&mut self) -> &mut MenuCore<Self, Saltwake> {
        &mut self.menu
    }
    fn build_items(&mut self, ctx: &mut Ctx<Saltwake>) -> Vec<MenuItem<Self, Saltwake>> {
        let p = &ctx.game.profile;
        let mut items = vec![MenuItem::inert(format!("Pearls: {}.", p.pearls))];
        for g in &data::content().gear {
            if p.owned_gear.contains(&g.id) {
                items.push(
                    MenuItem::inert(format!("{}, owned", g.name)).help(g.description.clone()),
                );
                continue;
            }
            let id = g.id.clone();
            let cost = g.cost as i64;
            items.push(
                MenuItem::new(
                    format!("{}, {} pearls", g.name, g.cost),
                    move |_s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                        let p = &mut ctx.game.profile;
                        if p.pearls < cost {
                            let short = cost - p.pearls;
                            ctx.play_ui(hearken::UiSound::Error);
                            ctx.say(format!("You need {short} more pearls."));
                            return;
                        }
                        p.pearls -= cost;
                        p.owned_gear.push(id.clone());
                        let left = p.pearls;
                        let vault = &mut ctx.vault;
                        ctx.game.profile.save(vault);
                        ctx.audio.play("sfx/coin", Bus::UI);
                        let name = data::gear(&id).map(|g| g.name.clone()).unwrap_or_default();
                        ctx.say(format!("{name} bought and stowed. It sails with you on every tide. {left} pearls remain."));
                    },
                )
                .select_sound(None)
                .help(g.description.clone()),
            );
        }
        items.push(MenuItem::new(
            "Talk to Sefton",
            |_s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                talk(
                    ctx,
                    "sefton",
                    "Sefton shrugs. \"Stock's what you hear. Sea's what you get.\"",
                )
            },
        ));
        items.push(MenuItem::new(
            "Back to the quay",
            |_s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                ctx.play_ui(hearken::UiSound::Back);
                ctx.pop()
            },
        ));
        items
    }
}
