"""Gera o som das notificações do Dissonance no Android (res/raw/dissonance_notify.wav).

Só usa a biblioteca padrão do Python:  python3 mobile/scripts/make-notification-sound.py

Três notas subindo: a primeira traz um pequeno atrito (um semitom acima, bem baixinho),
que se resolve nas duas seguintes. É o "dissonante que resolve" do nome do app.
"""

import math
import struct
import wave
from pathlib import Path

RATE = 22050
OUT = Path(__file__).resolve().parents[1] / "android/app/src/main/res/raw/dissonance_notify.wav"

# (frequência em Hz, início em s, duração em s, volume)
NOTES = [
    (880.00, 0.00, 0.20, 0.55),  # A5
    (1318.51, 0.13, 0.22, 0.50),  # E6
    (1760.00, 0.28, 0.60, 0.55),  # A6
]
# Atrito da primeira nota: A#5 junto com o A5, só no começo.
FRICTION = (932.33, 0.00, 0.12, 0.16)


def tone(freq: float, start: float, dur: float, vol: float, samples: list[float]) -> None:
    first = int(start * RATE)
    for i in range(int(dur * RATE)):
        t = i / RATE
        attack = min(1.0, t / 0.008)  # entrada rápida, sem estalo
        decay = math.exp(-5.0 * t / dur)  # some suavemente
        wave_ = math.sin(2 * math.pi * freq * t) + 0.25 * math.sin(2 * math.pi * 2 * freq * t)
        if first + i < len(samples):
            samples[first + i] += vol * attack * decay * wave_


total = int((max(s + d for _, s, d, _ in NOTES) + 0.05) * RATE)
samples = [0.0] * total
for note in NOTES + [FRICTION]:
    tone(*note, samples)

peak = max(abs(s) for s in samples)
scale = 0.8 / peak  # deixa folga: nunca estoura
fade = int(0.02 * RATE)
for i in range(fade):  # fecha em silêncio
    samples[total - 1 - i] *= i / fade

OUT.parent.mkdir(parents=True, exist_ok=True)
with wave.open(str(OUT), "wb") as f:
    f.setnchannels(1)
    f.setsampwidth(2)
    f.setframerate(RATE)
    f.writeframes(b"".join(struct.pack("<h", int(max(-1.0, min(1.0, s * scale)) * 32767)) for s in samples))

print(f"{OUT}  {total / RATE:.2f}s  {OUT.stat().st_size} bytes")
