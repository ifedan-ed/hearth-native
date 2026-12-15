#!/usr/bin/env python3
"""tools/talk/voice-next.py OUT.wav - the short tone Hearth Talk plays
between two voice notes of a run (as WhatsApp does): one soft 880 Hz
blip of 0.12 s, made here from a sine wave.

    python3 tools/talk/voice-next.py apple/Talk/Sounds/voice-next.wav
"""
import math
import struct
import sys
import wave

RATE = 16000
n = int(0.12 * RATE)
fade = int(0.015 * RATE)
samples = []
for i in range(n):
    edge = min(1.0, i / fade, (n - i) / fade)
    samples.append(int(edge * 0.3 * math.sin(2 * math.pi * 880 * i / RATE) * 32767))
with wave.open(sys.argv[1], "wb") as w:
    w.setnchannels(1)
    w.setsampwidth(2)
    w.setframerate(RATE)
    w.writeframes(b"".join(struct.pack("<h", s) for s in samples))
