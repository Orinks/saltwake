use hearken::menu::{Menu, MenuCore, MenuItem};
use hearken::screens::{HelpScreen, SettingsScreen};
use hearken::soundtrack::SoundtrackScreen;
use hearken::Ctx;

use crate::profile::load_run;
use crate::{music, Profile, Quay, Saltwake, Voyage, HELP};

pub struct Title {
    menu: MenuCore<Self, Saltwake>,
}

impl Title {
    pub fn new() -> Self {
        Title {
            menu: MenuCore::new("Saltwake"),
        }
    }
}

impl Default for Title {
    fn default() -> Self {
        Self::new()
    }
}

impl Menu for Title {
    type Game = Saltwake;

    fn name(&self) -> &'static str {
        "title"
    }
    fn menu(&self) -> &MenuCore<Self, Saltwake> {
        &self.menu
    }
    fn menu_mut(&mut self) -> &mut MenuCore<Self, Saltwake> {
        &mut self.menu
    }
    fn allows_update_prompt(&self) -> bool {
        true
    }

    fn enter(&mut self, ctx: &mut Ctx<Saltwake>) {
        if !ctx.game.profile.loaded {
            ctx.game.profile = Profile::load(&mut ctx.vault);
        }
        crate::words::set_feet(ctx.settings.game.feet);
        music::play(ctx, "music/saltwake_theme");
        music::bed(ctx, "");
        hearken::menu::menu_enter(self, ctx);
    }

    fn resume(&mut self, ctx: &mut Ctx<Saltwake>) {
        music::play(ctx, "music/saltwake_theme");
        music::bed(ctx, "");
        self.refresh(ctx, true);
        self.announce(ctx);
    }

    fn build_items(&mut self, ctx: &mut Ctx<Saltwake>) -> Vec<MenuItem<Self, Saltwake>> {
        let mut items = Vec::new();
        if let Some(run) = load_run(&mut ctx.vault) {
            let help = format!(
                "Back out on tide {}, in {}, leg {} of {}.",
                ctx.game.profile.tides,
                run.region().name,
                run.row_index + 1,
                run.chart.len()
            );
            items.push(
                MenuItem::new(
                    "Continue the tide",
                    |_s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                        if let Some(run) = load_run(&mut ctx.vault) {
                            ctx.game.run = Some(run);
                            ctx.reset_to(Voyage::new());
                        }
                    },
                )
                .help(help),
            );
        }
        let new = ctx.game.profile.tides == 0;
        items.extend([
            MenuItem::new(
                if new { "Wash ashore" } else { "Greywater Quay" },
                |_s: &mut Self, ctx: &mut Ctx<Saltwake>| ctx.push(Quay::new()),
            )
            .help("The quay, where every tide starts and the story waits."),
            MenuItem::new("Soundtrack", |_s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                ctx.push(SoundtrackScreen::<Saltwake>::new())
            })
            .help("Listen to the music you have heard in the game."),
            MenuItem::new("Settings", |_s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                ctx.push(SettingsScreen::<Saltwake>::new())
            })
            .help("Speech, volume, the controls, reaction time and steering."),
            MenuItem::new("How to play", |_s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                ctx.push(HelpScreen::<Saltwake>::new(HELP))
            })
            .help("The manual, a section at a time."),
            MenuItem::new("Quit", |_s: &mut Self, ctx: &mut Ctx<Saltwake>| ctx.quit())
                .help("Close the game. Everything is already saved."),
        ]);
        items
    }

    fn on_escape(&mut self, ctx: &mut Ctx<Saltwake>) {
        ctx.say("Press Enter on Quit to leave.");
    }
}
