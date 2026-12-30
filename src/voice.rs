//! Recorded narration and character dialogue playback.
//!
//! Storylet pages, character responses, and Almanac paragraphs play through
//! Hearken's [`Bus::VOICE`] when a clip is bundled and voicing is turned on.
//! Menus, choices, status lines, and contest calls stay on the screen reader,
//! and any unvoiced line (or any line while voicing is turned off) falls back
//! to the screen reader automatically.

use std::collections::HashMap;
use std::sync::OnceLock;

use hearken::audio::{Bus, Sound};
use hearken::Ctx;

use crate::Saltwake;

const FADE_MS: u32 = 50;

static VOICE_MAP: OnceLock<HashMap<String, String>> = OnceLock::new();

/// Computes the 64-bit FNV-1a hex key matching `data/voice_map.json`.
pub fn hash_text(text: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in text.as_bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

fn map() -> &'static HashMap<String, String> {
    VOICE_MAP.get_or_init(|| {
        serde_json::from_str(include_str!("../data/voice_map.json"))
            .expect("data/voice_map.json must be valid JSON")
    })
}

/// Returns the sound key (e.g. `"voice/v0000"`) for `text`, if recorded.
pub fn key_for(text: &str) -> Option<&'static str> {
    let h = hash_text(text);
    map().get(&h).map(String::as_str)
}

/// Tracks the currently playing voice clip so advancing, skipping, repeating,
/// or leaving a story/book screen never leaves two recordings overlapping.
pub struct Speaker {
    current: Sound,
    last_key: Option<&'static str>,
}

impl Default for Speaker {
    fn default() -> Self {
        Speaker {
            current: Sound::NONE,
            last_key: None,
        }
    }
}

/// Whether recorded narration and character voices should play right now.
pub fn enabled(ctx: &Ctx<Saltwake>) -> bool {
    ctx.settings.game.voiced_story
        && ctx.volume_percent(Bus::MASTER) > 0
        && ctx.volume_percent(Bus::VOICE) > 0
}

/// Whether a recorded voice clip is currently playing.
pub fn is_playing(ctx: &Ctx<Saltwake>) -> bool {
    let cur = ctx.game.voice.current;
    cur != Sound::NONE && ctx.audio.is_playing(cur)
}

/// Stops any voice clip currently playing.
pub fn stop(ctx: &mut Ctx<Saltwake>) {
    let old = std::mem::replace(&mut ctx.game.voice.current, Sound::NONE);
    if old != Sound::NONE {
        ctx.audio.stop(old, FADE_MS);
    }
}

/// Keeps Hearken's mixer ducking active while a recorded voice clip is playing.
pub fn tick(ctx: &mut Ctx<Saltwake>) {
    if is_playing(ctx) {
        ctx.hold_duck(0.25);
    }
}

/// Attempts to play the recorded voice clip for `text` on [`Bus::VOICE`].
///
/// Always stops any previous voice clip first. Returns `true` if a recording
/// started playing, or `false` when voicing is off, muted, or no clip exists
/// for `text` (so the caller should fall back to screen-reader speech).
pub fn play(ctx: &mut Ctx<Saltwake>, text: &str) -> bool {
    stop(ctx);
    if !enabled(ctx) {
        ctx.game.voice.last_key = None;
        return false;
    }
    let Some(key) = key_for(text) else {
        ctx.game.voice.last_key = None;
        return false;
    };
    if !ctx.audio.has_clip(key) {
        ctx.game.voice.last_key = None;
        return false;
    }
    let sound = ctx.audio.play(key, Bus::VOICE);
    ctx.game.voice.current = sound;
    ctx.game.voice.last_key = Some(key);
    ctx.hold_duck(0.35);
    true
}

/// Replays the last voiced clip if one is active for the current line.
/// Returns `true` if a recording was replayed.
pub fn repeat(ctx: &mut Ctx<Saltwake>) -> bool {
    if !enabled(ctx) {
        return false;
    }
    let Some(key) = ctx.game.voice.last_key else {
        return false;
    };
    if !ctx.audio.has_clip(key) {
        return false;
    }
    stop(ctx);
    let sound = ctx.audio.play(key, Bus::VOICE);
    ctx.game.voice.current = sound;
    ctx.hold_duck(0.35);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::books::Reader;
    use crate::data::content;
    use crate::story::story;
    use crate::storylet::StoryletScreen;
    use crate::{Title, World};
    use hearken::audio::{Audio, Call, MemoryClips, RecordingBackend};
    use hearken::{Headless, Key};

    #[test]
    fn voice_map_covers_every_storylet_page_response_and_almanac_paragraph() {
        let s = story();
        let mut pages = 0;
        let mut responses = 0;
        for st in &s.storylets {
            for p in &st.pages {
                pages += 1;
                assert!(
                    key_for(p).is_some(),
                    "missing voice clip for storylet {} page: {}",
                    st.id,
                    &p[..p.len().min(60)]
                );
            }
            for ch in &st.choices {
                for r in &ch.response {
                    responses += 1;
                    assert!(
                        key_for(r).is_some(),
                        "missing voice clip for storylet {} response: {}",
                        st.id,
                        &r[..r.len().min(60)]
                    );
                }
            }
        }
        let mut almanac = 0;
        for p in &content().pages {
            for para in &p.text {
                almanac += 1;
                assert!(
                    key_for(para).is_some(),
                    "missing voice clip for almanac {} paragraph: {}",
                    p.id,
                    &para[..para.len().min(60)]
                );
            }
        }
        assert!(pages >= 300);
        assert!(responses >= 50);
        assert!(almanac >= 180);
    }

    #[test]
    fn play_uses_voice_bus_and_falls_back_when_disabled() {
        let sample = &story().storylets[0].pages[0];
        let key = key_for(sample).expect("first storylet page must have a voice key");
        let mut h = Headless::<Saltwake>::new(World::default(), Title::new());
        let (backend, rec) = RecordingBackend::new();
        let clips = MemoryClips::default().with(key, b"voice".as_slice());
        h.app
            .ctx
            .install_audio(Audio::new(Box::new(backend), Box::new(clips)));

        assert!(play(&mut h.app.ctx, sample));
        assert!(rec
            .calls()
            .iter()
            .any(|c| matches!(c, Call::Play { key: k, .. } if k == key)));
        assert!(h
            .app
            .ctx
            .audio
            .live()
            .iter()
            .any(|s| s.key == key && s.bus == Bus::VOICE));

        // Repeat replays on Bus::VOICE and stops the prior clip.
        let before = rec.calls().len();
        assert!(repeat(&mut h.app.ctx));
        assert!(rec.calls()[before..]
            .iter()
            .any(|c| matches!(c, Call::Stop { .. })));
        assert!(rec.calls()[before..]
            .iter()
            .any(|c| matches!(c, Call::Play { key: k, .. } if k == key)));

        // Zero master volume causes play() to return false (screen-reader fallback).
        h.app.ctx.settings.audio.set_volume(Bus::MASTER, 0);
        assert!(!play(&mut h.app.ctx, sample));
        h.app.ctx.settings.audio.set_volume(Bus::MASTER, 100);

        // Turning voiced_story off causes play() to return false (screen-reader fallback).
        h.app.ctx.settings.game.voiced_story = false;
        assert!(!play(&mut h.app.ctx, sample));
    }

    #[test]
    fn voice_playback_ducks_music_ambience_and_sfx() {
        let sample = &story().storylets[0].pages[0];
        let key = key_for(sample).expect("first storylet page must have a voice key");
        let mut h = Headless::<Saltwake>::new(World::default(), Title::new());
        let (backend, _) = RecordingBackend::new();
        let clips = MemoryClips::default().with(key, b"voice".as_slice());
        h.app
            .ctx
            .install_audio(Audio::new(Box::new(backend), Box::new(clips)));
        h.app.ctx.settings.audio.duck_for_speech = true;

        assert!(play(&mut h.app.ctx, sample));
        assert!((h.app.ctx.audio.duck() - 0.34).abs() < 0.01);
        tick(&mut h.app.ctx);
        assert!((h.app.ctx.audio.duck() - 0.34).abs() < 0.01);
    }

    #[test]
    fn storylet_hybrid_voicing_plays_pages_and_keeps_choices_on_screen_reader() {
        let st = story().get("arrival_01").expect("arrival_01 exists");
        let mut clips = MemoryClips::default();
        for p in &st.pages {
            clips = clips.with(key_for(p).unwrap(), b"voice".as_slice());
        }
        for ch in &st.choices {
            for r in &ch.response {
                clips = clips.with(key_for(r).unwrap(), b"voice".as_slice());
            }
        }
        let mut h = Headless::<Saltwake>::new(World::default(), Title::new());
        let (backend, rec) = RecordingBackend::new();
        h.app
            .ctx
            .install_audio(Audio::new(Box::new(backend), Box::new(clips)));

        h.app.ctx.push(StoryletScreen::new(st));
        h.frame(1.0 / 30.0);
        let first_key = key_for(&st.pages[0]).unwrap();
        assert!(rec
            .calls()
            .iter()
            .any(|c| matches!(c, Call::Play { key: k, .. } if k == first_key)));

        // Skip straight to choices: voice stops and choices go to screen reader.
        let before_choices = rec.calls().len();
        h.press(Key::Escape);
        h.frame(1.0 / 30.0);
        assert_eq!(h.phase(), Some("choices"));
        assert!(rec.calls()[before_choices..]
            .iter()
            .any(|c| matches!(c, Call::Stop { .. })));
        assert!(h.spoken().iter().any(|s| s.contains("What do you do?")));
    }

    #[test]
    fn almanac_reader_voices_paragraphs_and_stops_on_close() {
        let page = &content().pages[0];
        let k0 = key_for(&page.text[0]).unwrap();
        let mut h = Headless::<Saltwake>::new(World::default(), Title::new());
        let (backend, rec) = RecordingBackend::new();
        let clips = MemoryClips::default().with(k0, b"voice".as_slice());
        h.app
            .ctx
            .install_audio(Audio::new(Box::new(backend), Box::new(clips)));

        h.app
            .ctx
            .push(Reader::new(page.title.clone(), page.text.clone()));
        h.frame(1.0 / 30.0);
        assert!(rec
            .calls()
            .iter()
            .any(|c| matches!(c, Call::Play { key: k, .. } if k == k0)));

        let before_close = rec.calls().len();
        h.press(Key::Escape);
        h.frame(1.0 / 30.0);
        assert!(rec.calls()[before_close..]
            .iter()
            .any(|c| matches!(c, Call::Stop { .. })));
    }
}
