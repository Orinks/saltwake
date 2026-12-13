"""Renders every sound file the game ships into sounds/.

Usage:  python tools/render_sounds.py [--music] [--only KEY]

Saltwake's sounds were never recordings: the Python version synthesized
every earcon from tones (tools/legacy_synth/tones.py) and composed its 18
music tracks from data/music.json (tools/legacy_synth/composer.py). This
script runs that same code and writes the results as files Hearken plays,
so the game sounds as it always did. Sounds the Hearken version added
(buoy bells, surf, the sea beds, bubbles and so on) are built here from the
same tone and noise parts, so they sit with the old ones.

Effects and interface sounds are written as 16-bit mono WAV. Ambience beds
loop seamlessly. Music needs ffmpeg on the path and is written as Ogg
Vorbis; pass --music to (re)render it, which takes a minute or two.

Needs numpy. Nothing else.
"""

import argparse
import json
import math
import os
import shutil
import subprocess
import sys
import tempfile
import wave

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
sys.path.insert(0, os.path.join(HERE, "legacy_synth"))

import composer  # noqa: E402
from tones import SAMPLE_RATE as SR, chord, mix, then, tone, wave as raw_wave  # noqa: E402

OUT = os.path.join(ROOT, "sounds")


# --- helpers -----------------------------------------------------------------

def silence(ms):
    return np.zeros(int(SR * ms / 1000), dtype=np.float32)


def seconds(n):
    return np.arange(n) / SR


def noise(n, seed, smooth_hz):
    """Uniform noise smoothed by a moving average, as the old 'noise' shape."""
    rng = np.random.default_rng(seed)
    w = rng.uniform(-1.0, 1.0, n + 4096)
    k = max(2, int(SR / max(smooth_hz, 20.0)))
    w = np.convolve(w, np.ones(k) / k, mode="same")[2048: 2048 + n]
    return (w / (np.max(np.abs(w)) or 1.0)).astype(np.float32)


def decay(n, half_life_s, attack_s=0.004):
    t = seconds(n)
    env = np.exp(-t * math.log(2) / half_life_s)
    a = max(1, int(SR * attack_s))
    env[:a] *= np.linspace(0, 1, a)
    return env.astype(np.float32)


def fade(x, in_ms=6, out_ms=6):
    x = x.copy()
    a = min(len(x) // 2, int(SR * in_ms / 1000))
    b = min(len(x) // 2, int(SR * out_ms / 1000))
    if a:
        x[:a] *= np.linspace(0, 1, a)
    if b:
        x[-b:] *= np.linspace(1, 0, b)
    return x


def bell(freq, ms, vol, partials=((1.0, 1.0), (2.76, 0.45), (5.4, 0.25), (8.93, 0.12)),
         half_life_s=0.35):
    n = int(SR * ms / 1000)
    t = seconds(n)
    out = np.zeros(n, dtype=np.float32)
    for ratio, amp in partials:
        out += amp * np.sin(2 * math.pi * freq * ratio * t) * decay(n, half_life_s / ratio ** 0.5)
    return fade(out / sum(a for _, a in partials) * vol, 2, 30)


def sweep(f0, f1, ms, vol, shape="sine"):
    n = int(SR * ms / 1000)
    f = np.geomspace(f0, f1, n)
    phase = 2 * math.pi * np.cumsum(f) / SR
    if shape == "triangle":
        w = 2 / math.pi * np.arcsin(np.sin(phase))
    else:
        w = np.sin(phase)
    return fade(w.astype(np.float32) * vol)


def seamless(x, overlap_s=0.5):
    """Folds the last overlap_s into the start with an equal-power crossfade."""
    k = int(SR * overlap_s)
    body = x[:-k].copy()
    w = np.linspace(0, math.pi / 2, k)
    body[:k] = x[:k] * np.sin(w) + x[-k:] * np.cos(w)
    return body


def swell(n, period_s, depth, phase=0.0):
    t = seconds(n)
    return (1.0 - depth + depth * (0.5 + 0.5 * np.sin(2 * math.pi * t / period_s + phase))).astype(np.float32)


def limit(x, peak=0.9):
    p = float(np.max(np.abs(x))) if len(x) else 0.0
    return x * (peak / p) if p > peak else x


def write_wav(key, mono):
    path = os.path.join(OUT, key + ".wav")
    os.makedirs(os.path.dirname(path), exist_ok=True)
    pcm = (np.clip(limit(np.asarray(mono, dtype=np.float32)), -1, 1) * 32767).astype(np.int16)
    with wave.open(path, "wb") as f:
        f.setnchannels(1)
        f.setsampwidth(2)
        f.setframerate(SR)
        f.writeframes(pcm.tobytes())
    return path


# --- the original earcons, exactly as the Python game played them ----------

def original():
    s = {}
    # Menus (core/audio.py): they take the place of Hearken's built-in earcons.
    s["ui/menu_move"] = tone(660, 40, 0.35)
    s["ui/menu_select"] = chord((523, 784), 90, 0.4)
    s["ui/menu_open"] = chord((523, 784), 90, 0.4)
    s["ui/menu_back"] = tone(330, 70, 0.35)
    s["ui/error"] = tone(220, 60, 0.35, "triangle")
    s["ui/notify"] = chord((523, 659, 784), 200, 0.45)
    s["ui/tick"] = tone(660, 25, 0.25)
    # Results and alarms.
    s["sfx/success"] = chord((523, 659, 784), 200, 0.45)
    s["sfx/big_success"] = chord((523, 659, 784, 1047), 350, 0.5)
    s["sfx/fail"] = chord((233, 175), 250, 0.5)
    s["sfx/warning"] = tone(880, 90, 0.5, "square")
    s["sfx/splash"] = tone(300, 220, 0.5, "noise")
    s["sfx/wash"] = tone(150, 500, 0.3, "noise")
    s["sfx/coin"] = then(tone(1175, 60, 0.4), tone(1568, 90, 0.4))
    s["sfx/damage"] = tone(110, 200, 0.7, "square")
    s["sfx/heartbeat"] = tone(70, 110, 0.8)
    # The activity countdown: three rising tones, then the start.
    s["sfx/count"] = tone(440, 140, 0.8)
    s["sfx/go"] = tone(880, 250, 0.8)
    # Activity cues from the old contests. The sonar ping and the swimmer's
    # call were pitched per use; the game now pitches one file instead.
    s["sfx/ping"] = tone(700, 130, 0.7)
    s["sfx/ping_true"] = chord((880, 1320), 180, 0.7)
    s["sfx/stroke"] = tone(220, 50, 0.3, "triangle")
    s["sfx/gate"] = tone(950, 120, 0.4)
    s["sfx/tick"] = tone(800, 60, 0.45)
    s["sfx/streak"] = tone(700, 70, 0.5)
    s["sfx/call"] = tone(1000, 250, 0.7)
    s["sfx/lock"] = tone(700, 90, 0.5)
    s["sfx/reel"] = tone(900, 50, 0.4)
    s["sfx/nibble"] = tone(330, 60, 0.35)
    s["sfx/bite"] = tone(600, 200, 0.5)
    s["sfx/hail"] = tone(600, 120, 0.6)
    s["sfx/slack"] = tone(500, 120, 0.5)
    return s


# --- sounds the Hearken version added, built from the same parts ---------------

def strained_wood():
    """A loaded joint slips in short bursts, exciting the same timber each time."""
    rng = np.random.default_rng(627)
    n = int(SR * 1.4)
    out = np.zeros(n)
    for begin, duration, rate, strength in ((0.025, .31, 13, .72), (.40, .49, 30, 1), (1.01, .23, 12, .49)):
        at = begin
        while at < begin + duration:
            phase = (at - begin) / duration
            level = strength * math.sin(math.pi * phase) ** .55 * rng.uniform(.55, 1)
            start = int(at * SR)
            t = seconds(int(.11 * SR))
            grain = np.zeros_like(t)
            for freq, gain, ring in ((157, .92, .013), (336, .59, .009), (765, .36, .006), (1430, .18, .004), (2280, .09, .004)):
                pitch = freq * rng.uniform(.91, 1.08) * (1 - .09 * phase)
                grain += gain * np.sin(2 * math.pi * pitch * t) * np.exp(-t / ring)
            grain += np.convolve(rng.normal(0, .64, len(t)), np.ones(9) / 9, "same") * np.exp(-t / .018)
            grain += rng.normal(0, .32, len(t)) * np.exp(-t / .004)
            out[start:start + len(t)] += grain * level
            at += rng.uniform(.50, 1.50) / (rate * (.6 + .75 * math.sin(phase * math.pi)))
    return (out * (.68 / np.max(np.abs(out)))).astype(np.float32)


def added():
    s = {}
    # A channel buoy's bell: rung on a loop where each mark is.
    s["sfx/buoy_bell"] = then(bell(1046, 900, 0.55), silence(150))
    # A gate buoy: higher and drier, so gates and marks never blur.
    s["sfx/gate_bell"] = then(bell(1568, 420, 0.45, half_life_s=0.12), silence(80))
    # A rival's horn and the finish horn.
    s["sfx/horn"] = fade(mix([tone(220, 700, 0.35, "square"), tone(277, 700, 0.25, "square")]), 20, 120)
    s["sfx/finish"] = then(chord((523, 784), 160, 0.5), chord((659, 988), 160, 0.5), chord((784, 1175, 1568), 420, 0.5))
    # Hull strikes.
    s["sfx/bump"] = mix([tone(90, 160, 0.7, "square"), tone(200, 120, 0.6, "noise") * decay(int(SR * 0.12), 0.03)])
    s["sfx/scrape"] = fade(noise(int(SR * 0.5), 11, 2500) * decay(int(SR * 0.5), 0.15) * 0.6, 4, 60)
    # A wave meeting the bow well, and one breaking over the side.
    s["sfx/crest"] = fade(noise(int(SR * 0.6), 21, 600) * swell(int(SR * 0.6), 1.2, 1.0, -math.pi / 2) * 0.55, 30, 200)
    s["sfx/breaker"] = fade(mix([noise(int(SR * 1.2), 22, 300) * decay(int(SR * 1.2), 0.35) * 0.8,
                                 tone(70, 300, 0.6, "square")]), 4, 300)
    # Surf on a reef, looped where each rock is.
    n = int(SR * 2.5)
    s["sfx/reef"] = seamless(noise(n, 31, 900) * swell(n, 2.0, 0.85) * 0.6)
    # Thunder: a crack, then a long low roll.
    n = int(SR * 2.6)
    roll = noise(n, 41, 120) * decay(n, 0.8) * 0.9
    crack = noise(int(SR * 0.08), 42, 4000) * 0.7
    s["sfx/thunder"] = fade(mix([roll, crack]), 2, 400)
    # A harbour light's foghorn, looped far away in a storm crossing.
    t = seconds(int(SR * 1.6))
    horn = (np.sign(np.sin(2 * math.pi * 98 * t)) * 0.3 + np.sin(2 * math.pi * 196 * t) * 0.3).astype(np.float32)
    s["sfx/foghorn"] = then(fade(horn * 0.7, 120, 300), silence(1400))
    # Underwater.
    bub = []
    rng = np.random.default_rng(5)
    for i in range(6):
        f = 500 + rng.uniform(0, 600) + i * 60
        bub.append(sweep(f, f * 1.9, 45, 0.35))
        bub.append(silence(int(rng.uniform(15, 50))))
    s["sfx/bubbles"] = np.concatenate(bub)
    s["sfx/swim"] = fade(noise(int(SR * 0.35), 51, 500) * swell(int(SR * 0.35), 0.7, 1.0, -math.pi / 2) * 0.35, 10, 80)
    s["sfx/glint"] = then(bell(2093, 300, 0.3, half_life_s=0.1), silence(60))
    s["sfx/air"] = then(sweep(300, 900, 250, 0.45), sweep(900, 1400, 200, 0.35))
    s["sfx/anchor_line"] = then(bell(784, 700, 0.4, ((1, 1), (2, 0.3), (3.01, 0.2)), 0.25), silence(400))
    s["sfx/hatch"] = mix([tone(140, 260, 0.6, "triangle"), noise(int(SR * 0.26), 52, 1500) * decay(int(SR * 0.26), 0.05) * 0.4])
    n = int(SR * 0.9)
    hiss = noise(n, 61, 5000) * swell(n, 0.9, 1.0, -math.pi / 2) * 0.35
    s["sfx/eel"] = fade(mix([hiss, sweep(180, 120, 900, 0.25, "triangle")]), 30, 150)
    s["sfx/bite_eel"] = mix([tone(120, 180, 0.7, "square"), noise(int(SR * 0.2), 62, 3000) * decay(int(SR * 0.2), 0.04) * 0.6])
    s["sfx/creak"] = strained_wood()
    s["sfx/collapse"] = fade(mix([noise(int(SR * 1.5), 63, 200) * decay(int(SR * 1.5), 0.4) * 0.8,
                                  tone(55, 700, 0.6, "square")]), 2, 300)
    # Fishing.
    s["sfx/cast"] = fade(noise(int(SR * 0.45), 71, 3000) * np.linspace(0.1, 0.6, int(SR * 0.45)).astype(np.float32), 5, 80)
    s["sfx/plop"] = sweep(600, 180, 120, 0.6)
    s["sfx/school"] = then(tone(420, 140, 0.35, "noise"), silence(60), tone(380, 110, 0.25, "noise"))
    s["sfx/snap"] = mix([tone(2400, 40, 0.6, "square"), noise(int(SR * 0.3), 72, 4000) * decay(int(SR * 0.3), 0.05) * 0.5])
    s["sfx/landed"] = then(tone(300, 220, 0.5, "noise"), chord((523, 659, 784), 200, 0.45))
    # Rescue.
    s["sfx/haul"] = then(tone(300, 220, 0.5, "noise"), chord((440, 660), 160, 0.45))
    t = seconds(int(SR * 0.8))
    whistle = np.sin(2 * math.pi * (1800 + 60 * np.sin(2 * math.pi * 9 * t)) * t).astype(np.float32)
    s["sfx/whistle"] = fade(whistle * 0.35, 20, 120)
    # Floating salvage, knocking against itself as it drifts.
    s["sfx/crate"] = then(tone(180, 70, 0.6, "triangle"), silence(90), tone(160, 60, 0.45, "triangle"), silence(500))
    s["sfx/pickup"] = then(tone(300, 120, 0.4, "noise"), tone(1175, 60, 0.4), tone(1568, 90, 0.4))
    # Jet ski wake ramp and landing.
    n = int(SR * 1.2)
    s["sfx/ramp"] = seamless(noise(n, 81, 250) * swell(n, 0.6, 0.7) * 0.6)
    s["sfx/jump"] = sweep(300, 900, 300, 0.4)
    s["sfx/land"] = tone(300, 220, 0.6, "noise")
    s["sfx/boost"] = fade(noise(int(SR * 0.7), 91, 1800) * np.linspace(0.2, 0.7, int(SR * 0.7)).astype(np.float32), 10, 150)
    # The whirlpool and the ghost ferry, for two of the reach wardens.
    n = int(SR * 4.0)
    t = seconds(n)
    whirl = noise(n, 95, 160) * swell(n, 2.0, 0.6) * 0.7 + np.sin(2 * math.pi * 45 * t) * 0.25
    s["sfx/whirlpool"] = seamless(whirl.astype(np.float32))
    n = int(SR * 3.0)
    t = seconds(n)
    ghost = (np.sin(2 * math.pi * 330 * t + 2 * np.sin(2 * math.pi * 0.7 * t)) * 0.25
             + np.sin(2 * math.pi * 495 * t) * 0.12) * swell(n, 3.0, 0.5)
    s["sfx/ghost_ferry"] = seamless(ghost.astype(np.float32))
    n = int(SR * 3.2)
    t = seconds(n)
    groan = np.sin(2 * math.pi * (38 + 8 * np.sin(2 * math.pi * 0.4 * t)) * t) * swell(n, 3.2, 1.0, -math.pi / 2)
    s["sfx/leviathan"] = fade(mix([groan.astype(np.float32) * 0.8, noise(n, 96, 90) * 0.3]), 200, 600)
    # Ambience beds.
    n = int(SR * 10.5)
    sea = noise(n, 101, 700) * swell(n, 5.0, 0.6) * 0.35 + noise(n, 102, 250) * 0.15
    s["amb/sea"] = seamless(sea.astype(np.float32))
    n = int(SR * 8.5)
    storm = noise(n, 103, 400) * swell(n, 4.0, 0.5) * 0.45 + noise(n, 104, 2500) * swell(n, 2.6, 0.7, 1.0) * 0.2
    s["amb/storm"] = seamless(storm.astype(np.float32))
    n = int(SR * 8.5)
    t = seconds(n)
    deep = noise(n, 105, 140) * swell(n, 4.0, 0.4) * 0.4 + np.sin(2 * math.pi * 52 * t) * 0.08
    s["amb/underwater"] = seamless(deep.astype(np.float32))
    n = int(SR * 12.5)
    quay = noise(n, 106, 500) * swell(n, 6.0, 0.5) * 0.25
    for start_s, f in ((1.2, 1900), (4.7, 2200), (8.3, 1700)):
        i = int(SR * start_s)
        g = sweep(f, f * 0.7, 260, 0.12)
        quay[i: i + len(g)] += g
    s["amb/quay"] = seamless(quay.astype(np.float32))
    return s


# --- music ------------------------------------------------------------------------

def render_music(only=None):
    ffmpeg = shutil.which("ffmpeg")
    if not ffmpeg:
        sys.exit("ffmpeg is needed to encode the music.")
    with open(os.path.join(ROOT, "data", "music.json"), encoding="utf-8") as f:
        specs = json.load(f)["tracks"]
    os.makedirs(os.path.join(OUT, "music"), exist_ok=True)
    with tempfile.TemporaryDirectory() as tmp:
        for spec in specs:
            if only and spec["id"] != only:
                continue
            wav_path = os.path.join(tmp, spec["id"] + ".wav")
            composer.write_wav(wav_path, composer.render_track(spec))
            out = os.path.join(OUT, "music", spec["id"] + ".ogg")
            subprocess.run([ffmpeg, "-loglevel", "error", "-y", "-i", wav_path,
                            "-c:a", "libvorbis", "-q:a", "5",
                            "-metadata", f"title={spec['title']}", out], check=True)
            print(f"  music/{spec['id']}.ogg  {spec['title']}")


def main():
    p = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    p.add_argument("--music", action="store_true", help="also render the music (needs ffmpeg)")
    p.add_argument("--only", help="render one key, such as sfx/ping or music/beneath")
    args = p.parse_args()
    sounds = {**original(), **added()}
    for key, mono in sounds.items():
        if args.only and key != args.only:
            continue
        write_wav(key, mono)
    print(f"{len(sounds) if not args.only else 1} effects in {OUT}")
    if args.music or (args.only and args.only.startswith("music/")):
        render_music(args.only.split("/", 1)[1] if args.only else None)


if __name__ == "__main__":
    main()
