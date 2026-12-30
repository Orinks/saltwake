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

/// Resolves a logical track key (`music/<id>`) to the active arrangement.
pub fn resolve_key(key: &str, piano: bool) -> String {
    if piano {
        if let Some(id) = key.strip_prefix("music/") {
            return format!("music_piano/{id}");
        }
    }
    key.to_string()
}

/// Plays `key` (such as `music/beneath`), fading out what played before.
/// Asking for the track already playing does nothing; an empty key fades
/// the music out.
pub fn play(ctx: &mut Ctx<Saltwake>, key: &str) {
    ctx.game.jukebox.key = key.to_string();
    if key.is_empty() {
        ctx.audio.play_music(None, true);
        return;
    }
    let resolved = resolve_key(key, ctx.settings.game.piano_music);
    let target = if resolved != key && !ctx.audio.has_clip(&resolved) {
        key
    } else {
        resolved.as_str()
    };
    ctx.audio.play_music(Some(target), true);
    if target != key && ctx.audio.has_clip(target) {
        if let Some(id) = key.strip_prefix("music/") {
            ctx.unlock_track(id);
        }
    }
}

/// Re-applies the current music track when the arrangement setting changes.
///
/// While music is paused (such as from a contest pause menu), this leaves the
/// paused track and any active UI cues untouched; [`crate::activity`] calls
/// `refresh` again when unpausing to switch to the newly chosen arrangement.
pub fn refresh(ctx: &mut Ctx<Saltwake>) {
    let key = ctx.game.jukebox.key.clone();
    if key.is_empty() {
        return;
    }
    if ctx
        .audio
        .music_sound()
        .is_some_and(|s| ctx.audio.is_paused(s))
    {
        return;
    }
    play(ctx, &key);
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

    #[test]
    fn arrangement_toggle_switches_between_folk_and_piano() {
        let mut h = Headless::<Saltwake>::new(World::default(), Title::new());
        let (backend, _) = RecordingBackend::new();
        let clips = MemoryClips::default()
            .with("music/saltwake_theme", b"folk".as_slice())
            .with("music_piano/saltwake_theme", b"piano".as_slice());
        h.app
            .ctx
            .install_audio(Audio::new(Box::new(backend), Box::new(clips)));
        super::play(&mut h.app.ctx, "music/saltwake_theme");
        assert_eq!(h.app.ctx.audio.music(), Some("music/saltwake_theme"));

        h.app.ctx.settings.game.piano_music = true;
        super::refresh(&mut h.app.ctx);
        assert_eq!(h.app.ctx.audio.music(), Some("music_piano/saltwake_theme"));

        h.app.ctx.settings.game.piano_music = false;
        super::refresh(&mut h.app.ctx);
        assert_eq!(h.app.ctx.audio.music(), Some("music/saltwake_theme"));
    }

    #[test]
    fn piano_playback_unlocks_soundtrack_catalog_track() {
        let mut h = Headless::<Saltwake>::new(World::default(), Title::new());
        let (backend, _) = RecordingBackend::new();
        let clips = MemoryClips::default().with("music_piano/lanterns_lit", b"piano".as_slice());
        h.app
            .ctx
            .install_audio(Audio::new(Box::new(backend), Box::new(clips)));
        h.app.ctx.settings.game.piano_music = true;
        assert!(!h.app.ctx.track_unlocked("lanterns_lit"));
        super::play(&mut h.app.ctx, "music/lanterns_lit");
        assert!(h.app.ctx.track_unlocked("lanterns_lit"));
    }

    #[test]
    fn refresh_defers_arrangement_swap_while_paused_without_touching_ui_cues() {
        let mut h = Headless::<Saltwake>::new(World::default(), Title::new());
        let (backend, _) = RecordingBackend::new();
        let clips = MemoryClips::default()
            .with("music/open_throttle", b"folk".as_slice())
            .with("music_piano/open_throttle", b"piano".as_slice())
            .with("ui/menu_select", b"click".as_slice());
        h.app
            .ctx
            .install_audio(Audio::new(Box::new(backend), Box::new(clips)));
        super::play(&mut h.app.ctx, "music/open_throttle");
        let folk = h.app.ctx.audio.music_sound().expect("folk track loaded");
        h.app.ctx.audio.pause_all();

        let ui_cue = h.app.ctx.audio.play("ui/menu_select", hearken::Bus::UI);
        h.app.ctx.settings.game.piano_music = true;
        super::refresh(&mut h.app.ctx);
        assert!(h.app.ctx.audio.is_paused(folk));
        assert!(!h.app.ctx.audio.is_paused(ui_cue));

        h.app.ctx.audio.resume_all();
        super::refresh(&mut h.app.ctx);
        let piano = h.app.ctx.audio.music_sound().expect("piano track loaded");
        assert_eq!(h.app.ctx.audio.music(), Some("music_piano/open_throttle"));
        assert!(!h.app.ctx.audio.is_paused(piano));
    }
}
