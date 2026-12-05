//! One piece of music and one ambience bed at a time, shared by every
//! screen: a screen asks for its track, and the music changes only when
//! the track does, so moving between menus never cuts it off.

use hearken::{Bus, Ctx, Sound};

use crate::Saltwake;

pub struct Jukebox {
    key: String,
    sound: Sound,
    bed_key: String,
    bed: Sound,
}

impl Default for Jukebox {
    fn default() -> Self {
        Jukebox {
            key: String::new(),
            sound: Sound::NONE,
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
    let j = &mut ctx.game.jukebox;
    if j.key == key {
        return;
    }
    let old = std::mem::replace(&mut j.sound, Sound::NONE);
    j.key = key.to_string();
    ctx.audio.stop(old, 1200);
    let sound = if key.is_empty() {
        Sound::NONE
    } else {
        ctx.audio.start_loop(key, None, Bus::MUSIC)
    };
    ctx.game.jukebox.sound = sound;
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
