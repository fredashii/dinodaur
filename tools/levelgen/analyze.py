import json
import subprocess
import sys
import tempfile
from pathlib import Path

import librosa
import numpy as np
from basic_pitch import ICASSP_2022_MODEL_PATH
from basic_pitch.inference import predict

SR = 22050
HOP = 256
DEFAULT_MELODY_MIN_PITCH = 55
MELODY_MIN_AMPLITUDE = 0.3


def separate(song: Path, out: Path) -> Path:
    subprocess.run(
        [sys.executable, "-m", "demucs", "-n", "htdemucs", "-o", str(out), str(song)],
        check=True,
    )
    return out / "htdemucs" / song.stem


def spectral_flux(y, low_hz, high_hz):
    spectrum = np.abs(librosa.stft(y, n_fft=1024, hop_length=HOP))
    freqs = librosa.fft_frequencies(sr=SR, n_fft=1024)
    band = np.log1p(spectrum[(freqs >= low_hz) & (freqs < high_hz)] * 10)
    flux = np.maximum(0, np.diff(band, axis=1)).sum(0)
    return np.concatenate([[0], flux])


def fit_eighth_grid(onsets, frame_rate, duration):
    onsets = np.maximum(onsets - np.convolve(onsets, np.ones(16) / 16, "same"), 0)

    def best_fit(periods, phases):
        best = (-1.0, 0.0, 0.0)
        for eighth in periods:
            for first in np.linspace(0, eighth, phases, endpoint=False):
                ticks = np.arange(first, duration, eighth)
                frames = np.clip((ticks * frame_rate).round().astype(int), 0, len(onsets) - 1)
                score = onsets[frames].mean()
                if score > best[0]:
                    best = (score, eighth, first)
        return best

    _, guess, _ = best_fit(np.linspace(0.25, 0.42, 341), 40)
    _, eighth, first = best_fit(np.linspace(guess * 0.995, guess * 1.005, 81), 200)
    return eighth, first


def melody_line(notes, first, eighth, count, min_pitch):
    pitches, starts, lengths = [None] * count, [False] * count, [0] * count
    for k in range(count):
        t0 = first + k * eighth - 0.06
        t1 = t0 + eighth
        usable = [n for n in notes if n[2] >= min_pitch and n[3] > MELODY_MIN_AMPLITUDE]
        starting = [n for n in usable if t0 <= n[0] < t1]
        if starting:
            note = max(starting, key=lambda n: n[2] + 12 * n[3])
            pitches[k], starts[k] = note[2], True
            lengths[k] = max(1, round((note[1] - note[0]) / eighth))
            continue
        held = [n for n in usable if n[0] < t0 and n[1] > t0 + eighth / 2]
        if held:
            pitches[k] = max(held, key=lambda n: n[2])[2]
    return pitches, starts, lengths


def main():
    song = Path(sys.argv[1])
    output = Path(sys.argv[2])
    min_pitch = int(sys.argv[3]) if len(sys.argv) > 3 else DEFAULT_MELODY_MIN_PITCH
    with tempfile.TemporaryDirectory() as scratch:
        stems = separate(song, Path(scratch))
        mix, _ = librosa.load(song, sr=SR, mono=True)
        drums, _ = librosa.load(stems / "drums.wav", sr=SR, mono=True)
        _, _, raw_notes = predict(str(stems / "other.wav"), ICASSP_2022_MODEL_PATH)

    notes = sorted((float(s), float(e), int(p), float(a)) for s, e, p, a, *_ in raw_notes)
    frame_rate = SR / HOP
    duration = len(mix) / SR
    eighth, first = fit_eighth_grid(spectral_flux(mix, 0, SR / 2), frame_rate, duration)
    count = int((duration - first) / eighth) + 1

    def sample(signal, k):
        i = int(round((first + k * eighth) * frame_rate))
        return float(signal[max(0, i - 3) : i + 4].max())

    def normalised(signal):
        values = np.array([sample(signal, k) for k in range(count)])
        return values / max(np.percentile(values, 95), 1e-9)

    kick = normalised(spectral_flux(drums, 0, 120))
    snare = normalised(spectral_flux(drums, 180, 2500))
    hat = normalised(spectral_flux(drums, 6000, SR / 2))
    pitches, starts, lengths = melody_line(notes, first, eighth, count, min_pitch)

    output.write_text(
        json.dumps(
            {
                "eighth": eighth,
                "first": first,
                "eighths": [
                    {
                        "pitch": pitches[k],
                        "onset": starts[k],
                        "length": lengths[k],
                        "kick": round(float(kick[k]), 3),
                        "snare": round(float(snare[k]), 3),
                        "hat": round(float(hat[k]), 3),
                    }
                    for k in range(count)
                ],
            },
            indent=1,
        )
    )
    print(f"{count} eighths, {60 / (2 * eighth):.2f} bpm, first at {first:.3f}s -> {output}")


if __name__ == "__main__":
    main()
