"""Audio di prova per progetto_prova.lua: 8 s di colpi di cassa con un bordone, mono 44.1 kHz.

Uso: python skin/tools/prove/genera_wav.py   ->  skin/tools/prove/prova.wav (ignorato da git)
"""
import math
import random
import struct
import wave
from pathlib import Path

out = Path(__file__).resolve().parent / "prova.wav"
sr, n = 44100, 44100 * 8
random.seed(1)
frames = bytearray()
for i in range(n):
    t = i / sr
    beat = (t * 2) % 1
    env = math.exp(-beat * 6)
    v = (0.6 * env * math.sin(2 * math.pi * (60 + 120 * math.exp(-beat * 30)) * t)
         + 0.15 * math.sin(2 * math.pi * 220 * t) * (0.5 + 0.5 * math.sin(t * 1.3))
         + 0.05 * random.uniform(-1, 1))
    frames += struct.pack("<h", int(max(-1, min(1, v)) * 30000))
with wave.open(str(out), "wb") as w:
    w.setnchannels(1)
    w.setsampwidth(2)
    w.setframerate(sr)
    w.writeframes(bytes(frames))
print(out)
