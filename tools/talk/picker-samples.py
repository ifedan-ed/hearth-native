#!/usr/bin/env python3
"""tools/talk/picker-samples.py DIR - the sample chats' sticker and GIF
pictures for the composer's picker (design/talk-samples): drawn here from
shapes alone, nothing of anyone's. Two stickers (a still heart, a waving
sun that moves) and two GIF stand-ins (moving bars, a bouncing ball), as
WebP the way Hearth keeps a pack's stickers and GIPHY serves its GIFs;
the moving ones are animated WebP, which the apps must play. And a
voice note's stand-in (a few tones, WAV) for the sample chats' voice note.

    python3 tools/talk/picker-samples.py design/talk-samples
"""
import math
import sys
from pathlib import Path

from PIL import Image, ImageDraw

out = Path(sys.argv[1])
S = 256  # a pack's animated stickers are 256 pixels square


def heart():
    im = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    pts = []
    for i in range(200):
        t = 2 * math.pi * i / 200
        x = 16 * math.sin(t) ** 3
        y = 13 * math.cos(t) - 5 * math.cos(2 * t) - 2 * math.cos(3 * t) - math.cos(4 * t)
        pts.append((S / 2 + x * 7, S / 2 - y * 7 + 10))
    d.polygon(pts, fill=(232, 64, 90, 255), outline=(255, 255, 255, 255), width=8)
    return im


def sun(phase):
    im = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    c = S / 2
    for k in range(12):
        a = 2 * math.pi * k / 12 + phase * 0.5
        r1, r2 = 78, 112 + 8 * math.sin(phase * 2 + k)
        d.line([(c + r1 * math.cos(a), c + r1 * math.sin(a)), (c + r2 * math.cos(a), c + r2 * math.sin(a))],
               fill=(255, 176, 32, 255), width=12)
    d.ellipse([c - 70, c - 70, c + 70, c + 70], fill=(255, 205, 60, 255), outline=(255, 255, 255, 255), width=6)
    d.ellipse([c - 32, c - 22, c - 16, c - 6], fill=(60, 40, 20, 255))
    d.ellipse([c + 16, c - 22, c + 32, c - 6], fill=(60, 40, 20, 255))
    d.arc([c - 36, c - 10, c + 36, c + 40], 20, 160, fill=(60, 40, 20, 255), width=7)
    return im


def bars(phase, w=356, h=200):
    im = Image.new("RGB", (w, h), (40, 44, 80))
    d = ImageDraw.Draw(im)
    for k in range(8):
        v = 0.5 + 0.5 * math.sin(phase + k * 0.7)
        bh = 30 + v * 140
        x = 24 + k * 40
        d.rounded_rectangle([x, h - 15 - bh, x + 28, h - 15], 8, fill=(90 + int(120 * v), 160, 240))
    return im


def ball(phase, w=270, h=200):
    im = Image.new("RGB", (w, h), (236, 246, 236))
    d = ImageDraw.Draw(im)
    y = 30 + abs(math.sin(phase)) * 110
    x = 30 + (phase / (2 * math.pi)) * (w - 90)
    d.line([(0, 185), (w, 185)], fill=(120, 170, 120), width=6)
    d.ellipse([x, 155 - y + 30, x + 50, 205 - y + 30], fill=(250, 120, 40))
    return im


def animated(frames, name, ms):
    frames[0].save(out / name, save_all=True, append_images=frames[1:], duration=ms, loop=0, lossless=False, quality=80)


heart().save(out / "sticker_heart.webp", quality=85)
animated([sun(2 * math.pi * i / 12) for i in range(12)], "sticker_wave.webp", 80)
animated([bars(2 * math.pi * i / 16) for i in range(16)], "gif_bars.webp", 70)
animated([ball(2 * math.pi * i / 20) for i in range(20)], "gif_ball.webp", 60)

# A voice note's stand-in for the sample chats (played and transcribed by
# the test builds' sample recogniser): a few soft tones, no one's voice.
import struct
import wave

with wave.open(str(out / "voice_sample.wav"), "wb") as w:
    rate = 8000
    w.setnchannels(1)
    w.setsampwidth(2)
    w.setframerate(rate)
    frames = []
    for i in range(int(2.0 * rate)):
        t = i / rate
        f = [330, 392, 440, 392][int(t / 0.5) % 4]
        env = min(1.0, (t % 0.5) / 0.02, (0.5 - t % 0.5) / 0.05)
        frames.append(struct.pack("<h", int(0.25 * env * math.sin(2 * math.pi * f * t) * 32767)))
    w.writeframes(b"".join(frames))
