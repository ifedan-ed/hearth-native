#!/usr/bin/env python3
"""tools/talk/ringback.py OUT.wav - Hearth Talk's ringback tone, heard by
the caller while the other side's phone rings: made here from two sine
waves (400 and 450 Hz, the common two-tone ring), twice 0.4 s with 0.2 s
between, then 2 s quiet, as one 3 s cycle the app loops. Soft edges, so
it never clicks; nothing recorded or taken from anywhere.

    python3 tools/talk/ringback.py apple/Talk/Sounds/ringback.wav
"""
import math
import struct
import sys
import wave

RATE = 16000
on = [(0.0, 0.4), (0.6, 1.0)]
total = 3.0
fade = 0.012
samples = []
for i in range(int(total * RATE)):
    t = i / RATE
    v = 0.0
    for a, b in on:
        if a <= t < b:
            edge = min(1.0, (t - a) / fade, (b - t) / fade)
            v = edge * 0.35 * (math.sin(2 * math.pi * 400 * t) + math.sin(2 * math.pi * 450 * t)) / 2
    samples.append(int(max(-1, min(1, v)) * 32767))
with wave.open(sys.argv[1], "wb") as w:
    w.setnchannels(1)
    w.setsampwidth(2)
    w.setframerate(RATE)
    w.writeframes(b"".join(struct.pack("<h", s) for s in samples))
