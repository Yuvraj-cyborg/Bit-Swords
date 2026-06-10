#!/usr/bin/env python3
"""Procedural audio generator for Bit Swords.

Python 3 stdlib only (wave, math, struct). Writes 44.1 kHz mono 16-bit WAVs
into assets/audio/. Deterministic (xorshift noise) and rerunnable.

Usage: python3 tools/gen_audio.py
"""

import math
import struct
import wave
from pathlib import Path

SR = 44100
PEAK = 10 ** (-3.0 / 20.0)  # normalize to -3 dBFS peak
OUT_DIR = Path(__file__).resolve().parent.parent / "assets" / "audio"


# ---------------------------------------------------------------- utilities


class Rng:
    """Deterministic xorshift32 noise source."""

    def __init__(self, seed):
        self.s = (seed & 0xFFFFFFFF) or 1

    def white(self):
        s = self.s
        s ^= (s << 13) & 0xFFFFFFFF
        s ^= s >> 17
        s ^= (s << 5) & 0xFFFFFFFF
        self.s = s
        return s / 2147483648.0 - 1.0


def midi(m):
    return 440.0 * 2.0 ** ((m - 69) / 12.0)


def envelope(n, attack, k):
    """Linear attack (seconds) then exponential decay at rate k (1/s)."""
    out = []
    for i in range(n):
        t = i / SR
        if attack > 0 and t < attack:
            out.append(t / attack)
        else:
            out.append(math.exp(-(t - attack) * k))
    return out


def fade_tail(buf, ms=5.0):
    """Linear fade on the final few ms so segments never click."""
    m = min(len(buf), max(1, int(SR * ms / 1000.0)))
    n = len(buf)
    for i in range(m):
        buf[n - m + i] *= 1.0 - (i + 1) / m
    return buf


def tone(dur, f0, f1=None, wav="sine", amp=1.0, attack=0.003, k=12.0,
         duty=0.5, sweep="exp"):
    """Pitch-swept oscillator with attack/decay envelope."""
    n = int(dur * SR)
    if f1 is None:
        f1 = f0
    env = envelope(n, attack, k)
    out = []
    ph = 0.0
    for i in range(n):
        u = i / (n - 1) if n > 1 else 0.0
        if sweep == "exp":
            f = f0 * (f1 / f0) ** u
        else:
            f = f0 + (f1 - f0) * u
        ph += f / SR
        fr = ph % 1.0
        if wav == "sine":
            v = math.sin(2.0 * math.pi * ph)
        elif wav == "square":
            v = 1.0 if fr < duty else -1.0
        elif wav == "triangle":
            v = 4.0 * abs(fr - 0.5) - 1.0
        else:  # saw
            v = 2.0 * fr - 1.0
        out.append(v * env[i] * amp)
    return fade_tail(out)


def lowpass(xs, cutoff):
    a = 1.0 - math.exp(-2.0 * math.pi * cutoff / SR)
    y = 0.0
    out = []
    for x in xs:
        y += a * (x - y)
        out.append(y)
    return out


def noise_burst(dur, rng, hp=None, lp=None, amp=1.0, attack=0.002, k=30.0):
    """Filtered noise burst: lp = lowpass cutoff, hp = highpass cutoff."""
    n = int(dur * SR)
    xs = [rng.white() for _ in range(n)]
    if lp is not None:
        xs = lowpass(xs, lp)
    if hp is not None:
        low = lowpass(xs, hp)
        xs = [x - l for x, l in zip(xs, low)]
    env = envelope(n, attack, k)
    return fade_tail([x * e * amp for x, e in zip(xs, env)])


def swept_noise(dur, rng, c0, c1, amp=1.0, attack=0.02, k=10.0):
    """Noise through a swept bandpass-ish filter (whoosh material)."""
    n = int(dur * SR)
    env = envelope(n, attack, k)
    y = y2 = 0.0
    out = []
    for i in range(n):
        u = i / (n - 1) if n > 1 else 0.0
        c = c0 * (c1 / c0) ** u
        a = 1.0 - math.exp(-2.0 * math.pi * c / SR)
        a2 = 1.0 - math.exp(-2.0 * math.pi * (c * 0.45) / SR)
        x = rng.white()
        y += a * (x - y)
        y2 += a2 * (y - y2)
        out.append((y - y2) * env[i] * amp)
    return fade_tail(out)


def mixdown(layers):
    """Sum layers of differing length into one buffer."""
    n = max(len(l) for l in layers)
    buf = [0.0] * n
    for l in layers:
        for i, v in enumerate(l):
            buf[i] += v
    return buf


def mix_into(buf, start, src, wrap=False):
    """Add src into buf at sample offset; wrap=True wraps tails to the start
    of the buffer so music loops seamlessly with no fade-out tail."""
    n = len(buf)
    for i, v in enumerate(src):
        j = start + i
        if wrap:
            j %= n
        elif j >= n:
            break
        buf[j] += v


def normalize(buf, peak=PEAK):
    m = max(abs(v) for v in buf)
    if m == 0:
        return buf
    g = peak / m
    return [v * g for v in buf]


def write_wav(name, buf):
    buf = normalize(buf)
    ints = [max(-32767, min(32767, int(round(v * 32767.0)))) for v in buf]
    with wave.open(str(OUT_DIR / name), "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(SR)
        for i in range(0, len(ints), 65536):
            chunk = ints[i:i + 65536]
            w.writeframes(struct.pack("<%dh" % len(chunk), *chunk))


# ------------------------------------------------------------------- SFX


def sfx_whoosh1():
    rng = Rng(101)
    return mixdown([
        swept_noise(0.20, rng, 3500, 450, amp=1.0, attack=0.030, k=14),
        tone(0.18, 900, 240, "sine", amp=0.22, attack=0.020, k=16),
    ])


def sfx_whoosh2():
    rng = Rng(202)
    return mixdown([
        swept_noise(0.16, rng, 2200, 700, amp=1.0, attack=0.020, k=18),
        swept_noise(0.16, rng, 900, 2600, amp=0.5, attack=0.015, k=20),
        tone(0.14, 500, 1100, "sine", amp=0.15, attack=0.015, k=18),
    ])


def sfx_hit1():
    rng = Rng(303)
    return mixdown([
        noise_burst(0.07, rng, hp=1200, lp=7000, amp=1.0, attack=0.001, k=55),
        tone(0.12, 210, 90, "sine", amp=0.9, attack=0.001, k=22),
    ])


def sfx_hit2():
    rng = Rng(404)
    return mixdown([
        noise_burst(0.08, rng, hp=800, lp=5000, amp=1.0, attack=0.001, k=48),
        tone(0.13, 180, 80, "sine", amp=0.95, attack=0.001, k=20),
    ])


def sfx_hit_heavy():
    rng = Rng(505)
    return mixdown([
        tone(0.34, 120, 42, "sine", amp=1.0, attack=0.001, k=9),
        tone(0.20, 60, 48, "triangle", amp=0.5, attack=0.002, k=10),
        noise_burst(0.12, rng, hp=700, lp=8000, amp=0.9, attack=0.0005, k=28),
    ])


def sfx_block():
    rng = Rng(606)
    return mixdown([
        tone(0.12, 740, wav="sine", amp=0.8, attack=0.001, k=35),
        tone(0.12, 1170, wav="sine", amp=0.5, attack=0.001, k=38),
        tone(0.10, 1990, wav="sine", amp=0.35, attack=0.001, k=44),
        noise_burst(0.04, rng, hp=2000, amp=0.4, attack=0.0005, k=80),
    ])


def sfx_jump():
    return mixdown([
        tone(0.16, 280, 620, "square", amp=0.8, attack=0.004, k=11,
             duty=0.4, sweep="linear"),
        tone(0.14, 560, 1240, "sine", amp=0.25, attack=0.004, k=14,
             sweep="linear"),
    ])


def sfx_land():
    rng = Rng(707)
    return mixdown([
        tone(0.12, 160, 70, "sine", amp=0.9, attack=0.001, k=20),
        noise_burst(0.10, rng, lp=900, amp=0.7, attack=0.002, k=26),
    ])


def sfx_roll():
    rng = Rng(808)
    return mixdown([
        tone(0.24, 520, 210, "square", amp=0.45, attack=0.006, k=9, duty=0.45),
        swept_noise(0.24, rng, 1300, 320, amp=0.55, attack=0.015, k=11),
    ])


def sfx_dash():
    rng = Rng(909)
    return mixdown([
        swept_noise(0.14, rng, 800, 4200, amp=0.8, attack=0.008, k=18),
        tone(0.12, 300, 1150, "square", amp=0.4, attack=0.004, k=15,
             duty=0.35),
    ])


def sfx_ko():
    rng = Rng(1111)
    return mixdown([
        tone(0.55, 100, 38, "sine", amp=1.0, attack=0.001, k=6),
        tone(0.40, 50, 46, "sine", amp=0.5, attack=0.002, k=7),
        noise_burst(0.16, rng, hp=500, lp=9000, amp=0.9, attack=0.0005, k=18),
        tone(0.45, 660, 110, "square", amp=0.28, attack=0.004, k=7, duty=0.4),
    ])


def _fanfare(notes, total, duty=0.5):
    """notes: list of (start_s, dur_s, midi, amp). Square lead + triangle -12."""
    buf = [0.0] * int(total * SR)
    for start, dur, m, amp in notes:
        f = midi(m)
        s = int(start * SR)
        mix_into(buf, s, tone(dur, f, wav="square", amp=amp, attack=0.004,
                              k=7, duty=duty))
        mix_into(buf, s, tone(dur, f / 2.0, wav="triangle", amp=amp * 0.6,
                              attack=0.004, k=7))
    return buf


def sfx_round_start():
    # A4 C5 E5 ascending fanfare
    return _fanfare([
        (0.00, 0.16, 69, 0.7),
        (0.14, 0.16, 72, 0.7),
        (0.28, 0.32, 76, 0.8),
    ], 0.60)


def sfx_fight():
    rng = Rng(1212)
    buf = _fanfare([
        (0.00, 0.12, 76, 0.7),
        (0.10, 0.38, 81, 0.9),
    ], 0.50, duty=0.3)
    mix_into(buf, 0, noise_burst(0.18, rng, hp=2000, amp=0.45,
                                 attack=0.001, k=16))
    return buf


def sfx_victory():
    # A major arpeggio: A4 C#5 E5 A5
    return _fanfare([
        (0.00, 0.15, 69, 0.6),
        (0.13, 0.15, 73, 0.6),
        (0.26, 0.15, 76, 0.7),
        (0.39, 0.31, 81, 0.85),
    ], 0.70)


def sfx_menu_move():
    return tone(0.07, 750, 700, "square", amp=0.8, attack=0.002, k=35,
                duty=0.45)


def sfx_menu_select():
    buf = [0.0] * int(0.14 * SR)
    mix_into(buf, 0, tone(0.06, 550, wav="square", amp=0.7, attack=0.002,
                          k=24, duty=0.45))
    mix_into(buf, int(0.05 * SR), tone(0.09, 880, wav="square", amp=0.8,
                                       attack=0.002, k=20, duty=0.45))
    return buf


def sfx_countdown():
    return mixdown([
        tone(0.18, 880, wav="sine", amp=0.8, attack=0.002, k=14),
        tone(0.18, 880, wav="square", amp=0.2, attack=0.002, k=16),
    ])


# ------------------------------------------------------------------ music

# Battle melody: 16 bars x 8 eighth-note slots, MIDI numbers (None = rest).
BATTLE_MELODY = [
    [69, None, 72, 74, 76, None, 74, 72],
    [69, 72, 69, 67, 65, None, None, 67],
    [67, None, 71, 74, 79, None, 76, 74],
    [76, 72, 69, None, None, None, 64, 67],
    [69, None, 72, 74, 76, None, 79, 81],
    [77, None, 76, 74, 72, None, 69, 72],
    [74, None, 71, 67, 71, 74, 76, 79],
    [81, None, 76, None, 72, None, 69, None],
    [69, None, None, 64, 67, None, 69, None],
    [65, None, None, 60, 64, None, 65, None],
    [67, None, None, 62, 67, None, 71, None],
    [69, None, 72, None, 76, None, None, None],
    [81, None, 84, 86, 88, None, 86, 84],
    [81, 84, 81, 79, 77, None, None, 79],
    [79, None, 74, 79, 83, None, 79, 74],
    [81, None, 76, 72, 69, None, None, None],
]


def music_battle():
    """~16-bar loop @ 150 BPM, A minor (i-VI-VII-i: Am F G Am).
    Square lead, triangle bass, noise hats/snare, sine kick.
    Exact bar-length total; note tails wrap so the loop is seamless."""
    bpm, bars = 150, 16
    spb = SR * 60 // bpm           # 17640 samples per beat (exact)
    eighth = spb // 2              # 8820
    total = spb * 4 * bars
    buf = [0.0] * total
    roots = [45, 41, 43, 45]       # A2 F2 G2 A2
    rng = Rng(0xBEEF)

    # triangle bass: octave-bounce eighths on the chord root
    for bar in range(bars):
        root = roots[bar % 4]
        for e in range(8):
            m = root + (12 if e % 2 else 0)
            seg = tone(0.19, midi(m), wav="triangle", amp=0.30,
                       attack=0.004, k=7)
            mix_into(buf, (bar * 8 + e) * eighth, seg, wrap=True)

    # square lead (slightly detuned double for width)
    for bar in range(bars):
        for e in range(8):
            m = BATTLE_MELODY[bar][e]
            if m is None:
                continue
            f = midi(m)
            start = (bar * 8 + e) * eighth
            mix_into(buf, start, tone(0.24, f, wav="square", amp=0.16,
                                      attack=0.003, k=5), wrap=True)
            mix_into(buf, start, tone(0.24, f * 1.004, wav="square",
                                      amp=0.10, attack=0.003, k=5), wrap=True)

    # noise hats on every eighth (offbeat accent)
    for step in range(bars * 8):
        vol = 0.10 if step % 2 == 0 else 0.17
        h = noise_burst(0.05, rng, hp=6000, amp=vol, attack=0.001, k=90)
        mix_into(buf, step * eighth, h, wrap=True)

    # snare (bandpassed noise) on beats 2 and 4
    for bar in range(bars):
        for e in (2, 6):
            s = noise_burst(0.14, rng, hp=700, lp=4500, amp=0.38,
                            attack=0.001, k=24)
            mix_into(buf, (bar * 8 + e) * eighth, s, wrap=True)

    # kick (sine drop) on beats 1 and 3
    for bar in range(bars):
        for e in (0, 4):
            kck = tone(0.12, 110, 48, "sine", amp=0.55, attack=0.001, k=18)
            mix_into(buf, (bar * 8 + e) * eighth, kck, wrap=True)

    return buf


def music_menu():
    """8-bar calm loop @ 90 BPM. Soft triangle pads (Am F/A C/G G), sine
    arpeggio, triangle bass roots. Seamless wrap-around loop."""
    bpm, bars = 90, 8
    spb = SR * 60 // bpm           # 29400 samples per beat (exact)
    bar_len = spb * 4
    eighth = spb // 2
    total = bar_len * bars
    buf = [0.0] * total
    chords = [[57, 60, 64], [57, 60, 65], [55, 60, 64], [55, 59, 62]]
    bass_roots = [45, 41, 48, 43]  # A2 F2 C3 G2
    bar_s = bar_len / SR           # 2.666... s

    for bar in range(bars):
        chord = chords[bar % 4]
        start = bar * bar_len

        # slow-attack pad: one note per chord tone, whole bar + tail
        for m in chord:
            pad = tone(bar_s + 0.8, midi(m), wav="triangle", amp=0.11,
                       attack=0.45, k=0.9)
            mix_into(buf, start, pad, wrap=True)

        # bass root, whole note
        bass = tone(bar_s, midi(bass_roots[bar % 4]), wav="triangle",
                    amp=0.26, attack=0.02, k=0.8)
        mix_into(buf, start, bass, wrap=True)

        # gentle sine arpeggio an octave up, eighth notes
        pattern = [0, 1, 2, 1, 0, 1, 2, 1]
        for e in range(8):
            m = chord[pattern[e]] + 12
            arp = tone(0.50, midi(m), wav="sine", amp=0.13,
                       attack=0.012, k=4)
            mix_into(buf, start + e * eighth, arp, wrap=True)

    return buf


# ------------------------------------------------------------------ main


SOUNDS = [
    ("whoosh1.wav", sfx_whoosh1),
    ("whoosh2.wav", sfx_whoosh2),
    ("hit1.wav", sfx_hit1),
    ("hit2.wav", sfx_hit2),
    ("hit_heavy.wav", sfx_hit_heavy),
    ("block.wav", sfx_block),
    ("jump.wav", sfx_jump),
    ("land.wav", sfx_land),
    ("roll.wav", sfx_roll),
    ("dash.wav", sfx_dash),
    ("ko.wav", sfx_ko),
    ("round_start.wav", sfx_round_start),
    ("fight.wav", sfx_fight),
    ("victory.wav", sfx_victory),
    ("menu_move.wav", sfx_menu_move),
    ("menu_select.wav", sfx_menu_select),
    ("countdown.wav", sfx_countdown),
    ("music_battle.wav", music_battle),
    ("music_menu.wav", music_menu),
]


def verify():
    print(f"\n{'file':<22}{'frames':>10}{'dur (s)':>10}{'peak dBFS':>12}")
    print("-" * 54)
    ok = True
    for name, _ in SOUNDS:
        path = OUT_DIR / name
        with wave.open(str(path), "rb") as w:
            n = w.getnframes()
            assert w.getnchannels() == 1 and w.getsampwidth() == 2 \
                and w.getframerate() == SR, f"bad format: {name}"
            raw = w.readframes(n)
        samples = struct.unpack("<%dh" % n, raw)
        peak = max(abs(s) for s in samples) / 32767.0
        db = 20 * math.log10(peak) if peak > 0 else float("-inf")
        dur = n / SR
        good = n > 0 and -4.5 < db < 0.0
        ok = ok and good
        flag = "" if good else "  <-- BAD"
        print(f"{name:<22}{n:>10}{dur:>10.3f}{db:>12.2f}{flag}")
    print("-" * 54)
    print("verify: OK" if ok else "verify: FAILED")
    return ok


def main():
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    for name, fn in SOUNDS:
        buf = fn()
        write_wav(name, buf)
        print(f"wrote {name} ({len(buf) / SR:.3f}s)")
    if not verify():
        raise SystemExit(1)


if __name__ == "__main__":
    main()
