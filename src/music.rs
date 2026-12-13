//! One piece of music and one ambience bed at a time, shared by every
//! screen: a screen asks for its track, and the music changes only when
//! the track does, so moving between menus never cuts it off.

use hearken::{Bus, Ctx, Sound};

use crate::Saltwake;

pub struct Jukebox {
    key: String,
    bed_key: String,
    bed: Sound,
}

impl Default for Jukebox {
    fn default() -> Self {
        Jukebox {
            key: String::new(),
            bed_key: String::new(),
            bed: Sound::NONE,
        }
    }
}

impl std::fmt::Debug for Jukebox {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} / {}", self.key, self.bed_key)
    }
}

/// Plays `key` (such as `music/beneath`), fading out what played before.
/// Asking for the track already playing does nothing; an empty key fades
/// the music out.
pub fn play(ctx: &mut Ctx<Saltwake>, key: &str) {
    ctx.game.jukebox.key = key.to_string();
    ctx.audio.play_music((!key.is_empty()).then_some(key), true);
}

/// The ambience bed under everything, such as `amb/sea`; empty for none.
pub fn bed(ctx: &mut Ctx<Saltwake>, key: &str) {
    let j = &mut ctx.game.jukebox;
    if j.bed_key == key {
        return;
    }
    let old = std::mem::replace(&mut j.bed, Sound::NONE);
    j.bed_key = key.to_string();
    ctx.audio.stop(old, 1500);
    let sound = if key.is_empty() {
        Sound::NONE
    } else {
        ctx.audio.start_loop(key, None, Bus::AMBIENCE)
    };
    ctx.game.jukebox.bed = sound;
}

#[cfg(test)]
mod tests {
    use crate::{Saltwake, Title, World};
    use hearken::audio::{Audio, MemoryClips, RecordingBackend};
    use hearken::soundtrack::SoundtrackScreen;
    use hearken::{Headless, Key};

    #[test]
    fn soundtrack_holds_and_resumes_background_music() {
        let mut h = Headless::<Saltwake>::new(World::default(), Title::new());
        let (backend, _) = RecordingBackend::new();
        let clips = MemoryClips::default().with("music/saltwake_theme", b"music".as_slice());
        h.app
            .ctx
            .install_audio(Audio::new(Box::new(backend), Box::new(clips)));
        super::play(&mut h.app.ctx, "music/saltwake_theme");
        h.frame(1.0 / 30.0);
        let music = h.app.ctx.audio.music_sound().expect("theme in music slot");
        h.app.ctx.push(SoundtrackScreen::<Saltwake>::new());
        h.frame(1.0 / 30.0);
        assert!(h.app.ctx.audio.is_paused(music));
        h.press(Key::Escape);
        h.frame(1.0 / 30.0);
        assert!(!h.app.ctx.audio.is_paused(music));
        assert_eq!(h.app.ctx.audio.music_sound(), Some(music));
    }
}
