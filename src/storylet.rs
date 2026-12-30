//! Plays a storylet: its pages one at a time, then its choices, then the
//! response to the choice made. Chained storylets (`goto`) play on in the
//! same screen.

use hearken::{Ctx, InputEvent, Key, State, UiSound};

use crate::story::{story, Storylet};
use crate::{Control, Saltwake};

type Then = Box<dyn FnMut(&mut Ctx<Saltwake>)>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Pages,
    Choices,
    Response,
}

pub struct StoryletScreen {
    storylet: &'static Storylet,
    mode: Mode,
    page: usize,
    /// The choices on offer, by index into the storylet's own list.
    choices: Vec<usize>,
    cursor: usize,
    lines: Vec<String>,
    line: usize,
    pending_goto: Option<&'static Storylet>,
    pending_msgs: Vec<String>,
    pending_hint: Option<&'static str>,
    then: Option<Then>,
}

impl StoryletScreen {
    pub fn new(storylet: &'static Storylet) -> Self {
        StoryletScreen {
            storylet,
            mode: Mode::Pages,
            page: 0,
            choices: Vec::new(),
            cursor: 0,
            lines: Vec::new(),
            line: 0,
            pending_goto: None,
            pending_msgs: Vec::new(),
            pending_hint: None,
            then: None,
        }
    }

    fn flush_pending_msgs(&mut self, ctx: &mut Ctx<Saltwake>) -> bool {
        self.pending_hint = None;
        let had = !self.pending_msgs.is_empty();
        for m in self.pending_msgs.drain(..) {
            ctx.say_queued(m);
        }
        had
    }

    /// Marks the storylet seen, applies its effects and speaks its opening.
    fn begin(&mut self, ctx: &mut Ctx<Saltwake>, queued: bool) {
        let s = self.storylet;
        ctx.game.profile.mark_seen(&s.id);
        let msgs = apply(ctx, &s.effects);
        self.page = 0;
        self.mode = Mode::Pages;
        self.pending_msgs.clear();
        self.pending_hint = None;
        if let Some(first) = s.pages.first() {
            let hint = if s.pages.len() > 1 || !s.choices.is_empty() {
                "Enter for more."
            } else {
                "Enter to continue."
            };
            if crate::voice::play(ctx, first) {
                self.pending_msgs = msgs;
                self.pending_hint = Some(hint);
            } else {
                let mut header = if s.title.is_empty() {
                    "A moment on the water.".to_string()
                } else {
                    s.title.clone()
                };
                if !s.speaker.is_empty() {
                    header = format!("{}. {header}", s.speaker);
                }
                if queued {
                    ctx.say_queued(header);
                } else {
                    ctx.say(header);
                }
                for m in msgs {
                    ctx.say_queued(m);
                }
                ctx.say_queued(first.clone());
                ctx.say_queued(hint);
            }
        } else {
            let mut header = if s.title.is_empty() {
                "A moment on the water.".to_string()
            } else {
                s.title.clone()
            };
            if !s.speaker.is_empty() {
                header = format!("{}. {header}", s.speaker);
            }
            if queued {
                ctx.say_queued(header);
            } else {
                ctx.say(header);
            }
            for m in msgs {
                ctx.say_queued(m);
            }
            self.show_choices(ctx, true);
        }
    }

    fn speak_page(&mut self, ctx: &mut Ctx<Saltwake>) {
        let flushed = self.flush_pending_msgs(ctx);
        if let Some(p) = self.storylet.pages.get(self.page) {
            if !crate::voice::play(ctx, p) {
                if flushed {
                    ctx.say_queued(p.clone());
                } else {
                    ctx.say(p.clone());
                }
            }
        }
    }

    fn show_choices(&mut self, ctx: &mut Ctx<Saltwake>, queued: bool) {
        crate::voice::stop(ctx);
        let flushed = self.flush_pending_msgs(ctx);
        let q = ctx.game.profile.context(ctx.game.run.as_ref());
        let seen = &ctx.game.profile.seen;
        self.choices = self
            .storylet
            .choices
            .iter()
            .enumerate()
            .filter(|(_, c)| crate::story::all_hold(&c.requires, &q, seen))
            .map(|(i, _)| i)
            .collect();
        if self.choices.is_empty() {
            self.close(ctx);
            return;
        }
        self.mode = Mode::Choices;
        self.cursor = 0;
        let first = self.choice_line(0);
        if queued || flushed {
            ctx.say_queued("What do you do?");
        } else {
            ctx.say("What do you do?");
        }
        ctx.say_queued(first);
    }

    fn choice_line(&self, i: usize) -> String {
        let c = &self.storylet.choices[self.choices[i]];
        format!(
            "{}. {} of {}.",
            c.label.trim_end_matches('.'),
            i + 1,
            self.choices.len()
        )
    }

    fn choose(&mut self, ctx: &mut Ctx<Saltwake>) {
        let choice = &self.storylet.choices[self.choices[self.cursor]];
        ctx.play_ui(UiSound::Select);
        let msgs = apply(ctx, &choice.effects);
        let next = choice.goto.as_deref().and_then(|id| story().get(id));
        let mut lines: Vec<String> = choice.response.clone();
        lines.extend(msgs);
        if lines.is_empty() {
            if let Some(next) = next {
                self.storylet = next;
                self.begin(ctx, false);
            } else {
                self.close(ctx);
            }
            return;
        }
        self.pending_goto = next;
        self.mode = Mode::Response;
        self.lines = lines;
        self.line = 0;
        self.speak_line(ctx);
    }

    fn finish_response(&mut self, ctx: &mut Ctx<Saltwake>) {
        if let Some(next) = self.pending_goto.take() {
            self.storylet = next;
            self.begin(ctx, false);
        } else {
            self.close(ctx);
        }
    }

    fn speak_line(&mut self, ctx: &mut Ctx<Saltwake>) {
        self.pending_hint = None;
        let line = &self.lines[self.line];
        let hint = if self.line + 1 < self.lines.len() || self.pending_goto.is_some() {
            "Enter for more."
        } else {
            "Enter to continue."
        };
        if crate::voice::play(ctx, line) {
            self.pending_hint = Some(hint);
        } else {
            ctx.say(line.clone());
            ctx.say_queued(hint);
        }
    }

    fn close(&mut self, ctx: &mut Ctx<Saltwake>) {
        crate::voice::stop(ctx);
        self.flush_pending_msgs(ctx);
        crate::announce_achievements(ctx);
        let vault = &mut ctx.vault;
        ctx.game.profile.save(vault);
        match self.then.take() {
            Some(mut f) => f(ctx),
            None => ctx.pop_quiet(),
        }
    }
}

/// Applies effects to the profile and the tide under way.
pub fn apply(ctx: &mut Ctx<Saltwake>, e: &crate::story::Effects) -> Vec<String> {
    let w = &mut ctx.game;
    match w.run.as_mut() {
        Some(run) => {
            let mut rng = run.rng.clone();
            let out = w.profile.apply(e, Some(run), &mut rng);
            run.rng = rng;
            out
        }
        None => w.profile.apply(e, None, &mut w.rng),
    }
}

/// Plays the best storylet for `hook`, if one is eligible. `then` runs when
/// it closes; without it the screen beneath comes back quietly.
pub fn maybe_play(ctx: &mut Ctx<Saltwake>, hook: &str, then: Option<Then>) -> bool {
    let q = ctx.game.profile.context(ctx.game.run.as_ref());
    let w = &mut ctx.game;
    let rng = match w.run.as_mut() {
        Some(run) => &mut run.rng,
        None => &mut w.rng,
    };
    let Some(s) = story().pick(hook, &q, &w.profile.seen, rng) else {
        return false;
    };
    let mut screen = StoryletScreen::new(s);
    screen.then = then;
    ctx.push(screen);
    true
}

impl State<Saltwake> for StoryletScreen {
    fn name(&self) -> &'static str {
        "storylet"
    }

    fn enter(&mut self, ctx: &mut Ctx<Saltwake>) {
        self.begin(ctx, true);
    }

    fn exit(&mut self, ctx: &mut Ctx<Saltwake>) {
        crate::voice::stop(ctx);
        self.pending_hint = None;
    }

    fn update(&mut self, ctx: &mut Ctx<Saltwake>, _dt: f64) {
        crate::voice::tick(ctx);
        if (self.pending_msgs.is_empty() && self.pending_hint.is_none())
            || crate::voice::is_playing(ctx)
        {
            return;
        }
        for m in self.pending_msgs.drain(..) {
            ctx.say_queued(m);
        }
        if let Some(hint) = self.pending_hint.take() {
            ctx.say_queued(hint);
        }
    }

    fn phase(&self) -> Option<&'static str> {
        Some(match self.mode {
            Mode::Pages => "pages",
            Mode::Choices => "choices",
            Mode::Response => "response",
        })
    }

    fn handle_input(&mut self, ctx: &mut Ctx<Saltwake>, event: &InputEvent) {
        if ctx.action_for(event) == Some(Control::Repeat) {
            match self.mode {
                Mode::Pages => self.speak_page(ctx),
                Mode::Response => self.speak_line(ctx),
                Mode::Choices => crate::repeat_last(ctx),
            }
            return;
        }
        let Some(key) = event.pressed() else {
            return;
        };
        match self.mode {
            Mode::Pages => {
                let pages = &self.storylet.pages;
                match key {
                    Key::Return | Key::Space | Key::Down => {
                        self.page += 1;
                        if self.page < pages.len() {
                            self.speak_page(ctx);
                        } else {
                            self.show_choices(ctx, false);
                        }
                    }
                    Key::Up => {
                        self.page = self
                            .page
                            .saturating_sub(1)
                            .min(pages.len().saturating_sub(1));
                        self.speak_page(ctx);
                    }
                    Key::Escape => self.show_choices(ctx, false),
                    _ => {}
                }
            }
            Mode::Choices => {
                let n = self.choices.len();
                match key {
                    Key::Down => {
                        self.cursor = (self.cursor + 1) % n;
                        ctx.play_ui(UiSound::Move);
                        let l = self.choice_line(self.cursor);
                        ctx.say(l);
                    }
                    Key::Up => {
                        self.cursor = (self.cursor + n - 1) % n;
                        ctx.play_ui(UiSound::Move);
                        let l = self.choice_line(self.cursor);
                        ctx.say(l);
                    }
                    Key::Home => {
                        self.cursor = 0;
                        let l = self.choice_line(0);
                        ctx.say(l);
                    }
                    Key::End => {
                        self.cursor = n - 1;
                        let l = self.choice_line(n - 1);
                        ctx.say(l);
                    }
                    Key::Return | Key::Space => self.choose(ctx),
                    _ => {}
                }
            }
            Mode::Response => match key {
                Key::Return | Key::Space | Key::Down => {
                    self.line += 1;
                    if self.line < self.lines.len() {
                        self.speak_line(ctx);
                    } else {
                        self.finish_response(ctx);
                    }
                }
                Key::Up => {
                    self.line = self.line.saturating_sub(1);
                    self.speak_line(ctx);
                }
                Key::Escape => self.finish_response(ctx),
                _ => {}
            },
        }
    }

    fn lines(&self, _ctx: &Ctx<Saltwake>) -> Vec<String> {
        let s = self.storylet;
        let mut out = vec![if s.speaker.is_empty() {
            s.title.clone()
        } else {
            format!("{}: {}", s.speaker, s.title)
        }];
        match self.mode {
            Mode::Pages => out.extend(s.pages.get(self.page).cloned()),
            Mode::Choices => {
                for (i, &c) in self.choices.iter().enumerate() {
                    let m = if i == self.cursor { "> " } else { "  " };
                    out.push(format!("{m}{}", s.choices[c].label));
                }
            }
            Mode::Response => out.extend(self.lines.get(self.line).cloned()),
        }
        out
    }

    fn help(&self, _ctx: &Ctx<Saltwake>) -> String {
        match self.mode {
            Mode::Choices => "Up and Down move between choices, Enter chooses.".into(),
            _ => "Enter or Down reads on, Up reads the previous page, R repeats, Escape skips to the choices.".into(),
        }
    }
}

#[cfg(test)]
mod finale_tests {

    #[test]
    fn finale_choices_complete_the_rescue_in_quiet_play() {
        use super::StoryletScreen;
        use crate::story::story;
        use crate::{Saltwake, World};
        use hearken::{Headless, Key};

        for choice in 0..2 {
            let mut h = Headless::<Saltwake>::new(
                World::default(),
                StoryletScreen::new(story().get("victory_finale").unwrap()),
            );
            h.frame(1.0 / 30.0);
            for _ in 0..3 {
                h.press(Key::Return);
                h.frame(1.0 / 30.0);
            }
            assert_eq!(h.phase(), Some("choices"));
            if choice == 1 {
                h.press(Key::Down);
            }
            h.press(Key::Return);
            h.frame(1.0 / 30.0);
            assert_eq!(h.app.ctx.game.profile.quality("liss_saved"), 1);
            assert_eq!(h.app.ctx.game.profile.quality("debt_balanced"), 1);
            assert_eq!(h.app.ctx.game.profile.quality("offered_yourself"), choice);
        }
    }

    #[test]
    fn repeat_rereads_unvoiced_response_instead_of_enter_prompt() {
        use super::StoryletScreen;
        use crate::story::story;
        use crate::{Saltwake, World};
        use hearken::{Headless, Key};

        let st = story().get("arrival_01").unwrap();
        let mut h = Headless::<Saltwake>::new(World::default(), StoryletScreen::new(st));
        h.app.ctx.settings.game.voiced_story = false;
        h.frame(1.0 / 30.0);
        h.press(Key::Escape);
        h.frame(1.0 / 30.0);
        assert_eq!(h.phase(), Some("choices"));
        h.press(Key::Down);
        h.press(Key::Return);
        h.frame(1.0 / 30.0);
        assert_eq!(h.phase(), Some("response"));

        let before = h.spoken().len();
        h.press(Key::R);
        h.frame(1.0 / 30.0);
        let repeated = &h.spoken()[before..];
        let expected = &st.choices[1].response[0];
        assert!(
            repeated.iter().any(|s| s == expected),
            "expected repeat to speak response line, got {repeated:?}"
        );
    }
}
