"""Genera el sonido de captura: `python assets/sound.py`. Solo usa la biblioteca estándar.

Un obturador: dos chasquidos cortos, el segundo más grave, con un golpe suave debajo.
"""
import math
import random
import struct
import wave
from pathlib import Path

RATE = 44100
random.seed(7)
samples = [0.0] * int(RATE * 0.2)


def click(at, level, tone, decay):
    """Ruido filtrado alrededor de `tone` Hz más un golpe grave, que se apagan en `decay` s."""
    low = band = 0.0
    f = 2 * math.sin(math.pi * tone / RATE)
    start = int(at * RATE)
    for i in range(start, len(samples)):
        t = (i - start) / RATE
        attack = min(1.0, t / 0.0008)
        low += f * band
        band += f * (random.uniform(-1, 1) - low - 0.7 * band)
        thump = 0.5 * math.sin(2 * math.pi * 170 * t) * math.exp(-t / 0.018)
        samples[i] += level * attack * (band * math.exp(-t / decay) + thump)


click(0.0, 1.0, 3400, 0.010)
click(0.075, 0.8, 2300, 0.016)

peak = max(abs(s) for s in samples)
fade = int(RATE * 0.02)
out = bytearray()
for i, s in enumerate(samples):
    s *= 0.45 / peak * min(1.0, (len(samples) - i) / fade)
    out += struct.pack("<h", round(s * 32767))
with wave.open(str(Path(__file__).parent / "captura.wav"), "wb") as w:
    w.setnchannels(1)
    w.setsampwidth(2)
    w.setframerate(RATE)
    w.writeframes(bytes(out))
