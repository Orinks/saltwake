"""Saltwake's original tone synth, kept so the shipped sound files can be
rebuilt exactly. Lifted unchanged from the Python version's core/audio.py:
every earcon there was a sine, square, triangle or filtered-noise tone with
a 6 ms fade at each end, mixed into chords by playing tones together.
"""

import math

import numpy as np

SAMPLE_RATE = 44100


def envelope(samples: np.ndarray, fade_ms: int = 6) -> np.ndarray:
    n = len(samples)
    fade = min(int(SAMPLE_RATE * fade_ms / 1000), n // 2)
    if fade > 0:
        ramp = np.linspace(0.0, 1.0, fade)
        samples[:fade] *= ramp
        samples[-fade:] *= ramp[::-1]
    return samples


def wave(freq: float, ms: int, shape: str = "sine") -> np.ndarray:
    n = int(SAMPLE_RATE * ms / 1000)
    t = np.arange(n) / SAMPLE_RATE
    if shape == "sine":
        w = np.sin(2 * math.pi * freq * t)
    elif shape == "square":
        w = np.sign(np.sin(2 * math.pi * freq * t)) * 0.6
    elif shape == "triangle":
        w = 2.0 * np.abs(2.0 * ((t * freq) % 1.0) - 1.0) - 1.0
    elif shape == "noise":
        rng = np.random.default_rng(int(freq))
        w = rng.uniform(-1.0, 1.0, n)
        # crude lowpass: rolling mean smooths the hiss into a wash
        kernel = max(2, int(SAMPLE_RATE / max(freq, 50.0)))
        w = np.convolve(w, np.ones(kernel) / kernel, mode="same")
        peak = np.max(np.abs(w)) or 1.0
        w = w / peak
    else:
        raise ValueError(f"unknown wave shape: {shape}")
    return envelope(w.astype(np.float32))


def tone(freq: float, ms: int = 120, vol: float = 0.8, shape: str = "sine") -> np.ndarray:
    """One tone at the volume the old AudioManager.tone gave it."""
    return wave(freq, ms, shape) * vol


def chord(freqs, ms: int = 160, vol: float = 0.6) -> np.ndarray:
    """Tones started together, as AudioManager.chord played them."""
    return mix([tone(f, ms, vol) for f in freqs])


def mix(parts) -> np.ndarray:
    n = max(len(p) for p in parts)
    out = np.zeros(n, dtype=np.float32)
    for p in parts:
        out[: len(p)] += p
    return out


def then(*parts, gap_ms: int = 0) -> np.ndarray:
    """Parts one after another, with an optional silence between."""
    gap = np.zeros(int(SAMPLE_RATE * gap_ms / 1000), dtype=np.float32)
    seq = []
    for i, p in enumerate(parts):
        if i:
            seq.append(gap)
        seq.append(p)
    return np.concatenate(seq)
