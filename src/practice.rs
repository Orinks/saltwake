//! Practice at the quay: a walkthrough of every contest. Each lesson is a
//! few short pages read one at a time, then the contest itself on calm
//! water with a throwaway tide, so nothing is won or lost.

use hearken::menu::{Menu, MenuCore, MenuItem};
use hearken::{Ctx, InputEvent, Key, State};

use crate::activity::ActivityScreen;
use crate::rng::Rng;
use crate::run::{Contest, Kind, Run, Sea};
use crate::{music, Control, Saltwake};

/// The lessons, in the order the menu lists them: the contest, its name,
/// the menu help line and the pages.
const LESSONS: [(Kind, &str, &str, &[&str]); 7] = [
    (
        Kind::Race,
        "Boat race",
        "Steering, throttle and the clock face. Start here.",
        &[
            "Follow the bells around the course. The louder bell marks your next turn. The softer one marks the turn after that. Steer toward the louder bell and pass close to it.",
            "Hold {Up} to open the throttle and {Down} to close it. Hold {Left} or {Right} to turn. When you let go, the rudder straightens by itself. The engine's pitch tells you your speed.",
            "{Compass} says your heading and where the next mark is, as a clock face. 12 o'clock is dead ahead, 3 o'clock is to your right, and 9 o'clock is to your left. Turn until the mark is at 12, then open up.",
            "The other engines belong to your rivals. A collision damages your hull. The harder you hit, the more damage you take. {Act} burns one grit for a burst of speed, so save it for straight runs. {Status} says your lap and your place.",
            "Press Enter to go to the start line. Once the race starts, {Advice} tells you which way to turn. It gives advice in every contest. You practise on calm water and lose nothing if you finish last.",
        ],
    ),
    (
        Kind::Slalom,
        "Jet ski slalom",
        "Gates against the clock, and jumping wakes.",
        &[
            "A slalom is a timed run through gates. Each gate is a pair of buoys, and the next one rings a bell from its middle. Pass between the buoys. A miss adds 3 seconds.",
            "Steering works as in a race: {Left} and {Right} turn, {Up} and {Down} set the throttle. Light boats turn fast, so short presses are often enough.",
            "Wakes cross the course and rush louder as you reach them. Press {Act} as you crest one to jump for trick points. On flat water, {Act} burns a grit for speed instead.",
            "{Status} says the gate number and the time to beat. {Advice} says where the next gate is, and tells you to jump while you are on a crest. Enter goes to the course.",
        ],
    ),
    (
        Kind::Dive,
        "Wreck dive",
        "A maze under water, against your breath. The full walkthrough.",
        &[
            "A wreck dive is a maze under water. The wreck has 2 or 3 decks, one below another, and each deck is a grid of compartments, 6 by 6. You start at the anchor line on the top deck. Bring the strongbox up from the deepest deck to win. On an everyday dive, surfacing with 2 caches of salvage also counts.",
            "You swim one compartment at a time, by the compass. {Up} swims north, toward the bow. {Down} swims south, {Left} west and {Right} east. A wall stops you with a bump. After every stroke you hear the open ways, such as: Open north and east.",
            "Breath runs down every second, and you start with about a minute and a half. Carrying the strongbox uses it faster. Air pockets bubble: swim into one and your breath fills again. When breath runs low, a heartbeat starts. Run out, and your crew hauls you up with half of what you carried, and the hull takes damage.",
            "Sounds sit where things are. The anchor line hums on the top deck. Salvage glints. Air pockets bubble. The hatch down knocks. Eels hiss from dead ends and bite if you stay next to one, so swim on past.",
            "Three keys find things. {Act} feels around and says the deck and the open ways. {Compass} says how far the anchor line and the hatches are, counted in compartments, such as 2 north and 1 east. {Sonar} names the strongbox, salvage and air on this deck, counted the same way.",
            "To go deeper, find the hatch down and press {Descend}. You arrive at the hatch up on the deck below. To come back, return to that compartment and press {Ascend}. On the top deck, {Ascend} at the anchor line surfaces and ends the dive.",
            "A plan that works: ping with {Sonar}, swim to the hatch down, go down, find the strongbox, and swim back the way you came. If you lose your way, press {Advice}. It weighs your breath against the way home and says which way to swim first. Enter goes down the line.",
        ],
    ),
    (
        Kind::Storm,
        "Storm crossing",
        "Meeting swells bow-first and bracing. Reef channels work the same way.",
        &[
            "A storm crossing is a run to a light through heavy seas. The light sounds a foghorn: steer for it. {Status} says how long you have.",
            "Swells are called from where they come, as a clock face. A swell at 2 o'clock comes from ahead and to your right. Turn your bow toward it, so it lands at 12 o'clock. Taken on the side, it breaks over you and costs hull.",
            "Press {Act} to brace just before a swell lands, and the hit does less harm. Rocks grind as you near them: steer away from the grinding. A reef channel is the same, with rocks on both sides.",
            "{Advice} says where the next swell comes from and which way to turn to meet it, or where the light is when the sea is quiet. Enter goes to the water.",
        ],
    ),
    (
        Kind::Fishing,
        "Fishing",
        "Casting, striking and fighting a fish in.",
        &[
            "Fishing has three steps: cast, wait for a bite, and fight the fish in. Schools bubble where they feed. Land 2 fish before the light goes.",
            "{Left} and {Right} turn the rod, with a tick every 15 degrees. {Compass} says how far each school sits left or right of the rod. Turn until a school is straight down the rod.",
            "Hold {Act} to load a cast. It ticks 5 times as it loads, and you let go to throw. Each tick throws further. A cast right onto a school brings a bite fastest.",
            "Then wait. Nibbles are light taps: let them go. A bite is a hard knock and the call: Bite. Press {Act} straight away to strike.",
            "In the fight, hold {Up} to reel. The line's note rises with tension. If the line creaks, hold {Down} to give line, or it breaks. When the fish runs left, hold {Right}; when it runs right, hold {Left}. If the line goes slack, reel, or the fish shakes the hook.",
            "{Advice} says which way to turn the rod, how many ticks to load, and what the fight needs at that moment. Enter goes to the water.",
        ],
    ),
    (
        Kind::Rescue,
        "Rescue",
        "Finding swimmers by voice and hauling them aboard.",
        &[
            "In a rescue, people in the water call for help. Each voice fades as the cold takes them. Find them by their calls, bring them aboard, and take them to the lifeboat.",
            "Steer for a swimmer and slow down as you close. Above a crawl you cannot haul, and running someone down at speed hurts them. Alongside and slow, hold {Act} until they are aboard.",
            "Your boat has only a few seats. When they are full, steer for the lifeboat's horn. Come close, and its crew takes everyone off you. {Status} says who is safe, who is aboard and who is still in the water.",
            "{Advice} names the nearest swimmer, which way to turn, and when to slow down. Enter goes to the water.",
        ],
    ),
    (
        Kind::Salvage,
        "Drifting salvage",
        "Chasing down crates before they sink.",
        &[
            "Crates float from a lost cargo, each knocking where it drifts. They fill and sink, knocking duller as they go. Bring in at least half.",
            "Steer over a crate at a crawl to take it aboard. Too fast, and you pass it by. Close the throttle with {Down} as you come up on one. {Compass} names the nearest crate.",
            "{Advice} names the nearest crate and tells you when to slow. Enter goes to the water.",
        ],
    ),
];

/// The practice menu at the quay.
pub struct Practice {
    menu: MenuCore<Self, Saltwake>,
}

impl Practice {
    pub fn new() -> Self {
        Practice {
            menu: MenuCore::new("Practice").with_intro_help(
                "Each lesson explains a contest, then you try it on calm water. Nothing is won or lost. Up and Down choose, Enter starts, Escape goes back to the quay.",
            ),
        }
    }
}

impl Default for Practice {
    fn default() -> Self {
        Self::new()
    }
}

impl Menu for Practice {
    type Game = Saltwake;

    fn name(&self) -> &'static str {
        "practice"
    }
    fn menu(&self) -> &MenuCore<Self, Saltwake> {
        &self.menu
    }
    fn menu_mut(&mut self) -> &mut MenuCore<Self, Saltwake> {
        &mut self.menu
    }
    fn presence(&self, _ctx: &Ctx<Saltwake>) -> Option<hearken::Presence> {
        Some(hearken::Presence::new("Practising at the quay"))
    }

    fn build_items(&mut self, _ctx: &mut Ctx<Saltwake>) -> Vec<MenuItem<Self, Saltwake>> {
        let mut items: Vec<MenuItem<Self, Saltwake>> = LESSONS
            .iter()
            .enumerate()
            .map(|(i, &(_, name, help, _))| {
                MenuItem::new(name, move |_s: &mut Self, ctx: &mut Ctx<Saltwake>| {
                    ctx.push(Lesson::new(i))
                })
                .help(help)
            })
            .collect();
        items.push(
            MenuItem::new(
                "Back to the quay",
                |_s: &mut Self, ctx: &mut Ctx<Saltwake>| ctx.pop(),
            )
            .help("Return to Greywater Quay."),
        );
        items
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    Reading,
    /// The practice contest is running above this screen.
    Out,
    Debrief,
}

/// One lesson: its pages, then the contest, then what next.
pub struct Lesson {
    lesson: usize,
    page: usize,
    mode: Mode,
    /// A tide that was aboard before practice began, kept safe.
    stash: Option<Run>,
}

impl Lesson {
    pub fn new(lesson: usize) -> Self {
        Lesson {
            lesson,
            page: 0,
            mode: Mode::Reading,
            stash: None,
        }
    }

    fn pages(&self) -> &'static [&'static str] {
        LESSONS[self.lesson].3
    }

    fn read(&self, ctx: &mut Ctx<Saltwake>) {
        let pages = self.pages();
        let text = crate::keys(ctx, pages[self.page]);
        ctx.say(format!("Page {} of {}. {text}", self.page + 1, pages.len()));
    }

    fn launch(&mut self, ctx: &mut Ctx<Saltwake>) {
        let (kind, ..) = LESSONS[self.lesson];
        self.stash = ctx.game.run.take();
        let regions = vec![
            "shallows".into(),
            "chop".into(),
            "wreckwater".into(),
            "glass_squall".into(),
        ];
        let mut run = Run::new(&ctx.game.profile, regions, Rng::from_clock());
        run.region_index = 0;
        run.sea = Sea::Calm;
        ctx.game.run = Some(run);
        match ActivityScreen::new(ctx, Contest::Plain(kind)) {
            Some(screen) => {
                self.mode = Mode::Out;
                ctx.push(screen.practice());
            }
            None => {
                ctx.game.run = self.stash.take();
            }
        }
    }

    fn come_back(&mut self, ctx: &mut Ctx<Saltwake>) {
        // Whatever happened out there stays out there.
        ctx.game.run = self.stash.take();
        let report = ctx.game.report.take();
        ctx.game.pending_choice = None;
        music::play(ctx, "music/greywater_quay");
        music::bed(ctx, "amb/quay");
        self.mode = Mode::Debrief;
        let how = match report {
            Some(r) if r.success => "Practice won.",
            Some(r) if r.abandoned => "Practice broken off.",
            _ => "Practice over.",
        };
        ctx.say(format!(
            "{how} Enter tries again. {} restarts the lesson. Escape returns to the practice menu.",
            crate::keys(ctx, "{Up}")
        ));
    }
}

impl State<Saltwake> for Lesson {
    fn name(&self) -> &'static str {
        "lesson"
    }

    fn enter(&mut self, ctx: &mut Ctx<Saltwake>) {
        let name = LESSONS[self.lesson].1;
        ctx.say(format!("{name} lesson."));
        self.read_queued(ctx);
    }

    fn resume(&mut self, ctx: &mut Ctx<Saltwake>) {
        self.resume_quiet(ctx);
    }

    fn resume_quiet(&mut self, ctx: &mut Ctx<Saltwake>) {
        if self.mode == Mode::Out {
            self.come_back(ctx);
        }
    }

    fn handle_input(&mut self, ctx: &mut Ctx<Saltwake>, event: &InputEvent) {
        // Enter, Home and Escape are reader commands. Resolve the player's
        // contest controls too, including controller and keyboard remaps.
        let key = match ctx.action_for(event) {
            Some(Control::Repeat) => {
                match self.mode {
                    Mode::Reading => self.read(ctx),
                    _ => crate::repeat_last(ctx),
                }
                return;
            }
            Some(Control::Advice) if self.mode == Mode::Reading => {
                let instruction = if self.page + 1 == self.pages().len() {
                    "Enter takes you to the start."
                } else {
                    "Enter reads the next page."
                };
                ctx.say(format!(
                    "{instruction} Once you start, {} gives advice.",
                    ctx.control_name(Control::Advice)
                ));
                return;
            }
            Some(Control::Up) => Key::Up,
            Some(Control::Down) => Key::Down,
            Some(Control::Left) => Key::Left,
            Some(Control::Right) => Key::Right,
            Some(Control::Act) => Key::Space,
            _ => match event.pressed() {
                Some(key @ (Key::Return | Key::Escape | Key::Home)) => key,
                _ => return,
            },
        };
        match (self.mode, key) {
            (_, Key::Escape) => ctx.pop(),
            (Mode::Reading, Key::Return | Key::Space | Key::Down | Key::Right) => {
                if self.page + 1 < self.pages().len() {
                    self.page += 1;
                    self.read(ctx);
                } else {
                    self.launch(ctx);
                }
            }
            (Mode::Reading, Key::Up | Key::Left) => {
                if self.page > 0 {
                    self.page -= 1;
                }
                self.read(ctx);
            }
            (Mode::Reading, Key::Home) => {
                self.page = 0;
                self.read(ctx);
            }
            (Mode::Debrief, Key::Return | Key::Space) => self.launch(ctx),
            (Mode::Debrief, Key::Up) => {
                self.page = 0;
                self.mode = Mode::Reading;
                self.read(ctx);
            }
            _ => {}
        }
    }

    fn lines(&self, ctx: &Ctx<Saltwake>) -> Vec<String> {
        let mut out = vec![format!("{} lesson", LESSONS[self.lesson].1)];
        if self.mode == Mode::Reading {
            out.push(format!("Page {} of {}", self.page + 1, self.pages().len()));
            out.push(crate::keys(ctx, self.pages()[self.page]));
        }
        out
    }

    fn presence(&self, _ctx: &Ctx<Saltwake>) -> Option<hearken::Presence> {
        Some(hearken::Presence::new("Practising at the quay").detail(LESSONS[self.lesson].1))
    }

    fn help(&self, ctx: &Ctx<Saltwake>) -> String {
        crate::keys(ctx, "Enter or {Down} reads the next page. Enter on the last page starts practice. {Up} goes back a page. {Repeat} repeats the page. Escape returns to the practice menu.")
    }
}

impl Lesson {
    fn read_queued(&self, ctx: &mut Ctx<Saltwake>) {
        let pages = self.pages();
        let text = crate::keys(ctx, pages[self.page]);
        ctx.say_queued(format!("Page {} of {}. {text}", self.page + 1, pages.len()));
        ctx.say_queued("Enter for the next page.");
    }
}
