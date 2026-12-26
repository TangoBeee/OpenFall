"""Replay a fixed one-second WAV or a supplied PCM16 WAV in 20 ms chunks offline.
Requires the workspace dependencies cached locally. Only resampling and encoding are timed.
"""
import argparse
import io
import json
import math
import struct
import subprocess
import sys
import tempfile
import wave
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "benchmarks"))
from metrics import report, runs


def tone():
    buffer = io.BytesIO()
    with wave.open(buffer, "wb") as wav:
        wav.setparams((1, 2, 48000, 0, "NONE", ""))
        wav.writeframes(b"".join(struct.pack("<h", int(16000 * math.sin(i * math.tau * 440 / 48000)))
                                 for i in range(48000)))
    buffer.seek(0)
    return buffer


def benchmark(path, count):
    with wave.open(path or tone(), "rb") as wav:
        rate, channels = wav.getframerate(), wav.getnchannels()
        pcm = wav.readframes(wav.getnframes())
        if wav.getsampwidth() != 2 or not pcm or len(pcm) != wav.getnframes() * channels * 2:
            raise ValueError("expected a complete, nonempty PCM16 WAV")
    with tempfile.TemporaryDirectory() as folder:
        runner = Path(folder) / ("voice.exe" if sys.platform == "win32" else "voice")
        # shot.rs provides base64 and also links the existing JPEG dependency.
        build = subprocess.check_output(["cargo", "test", "--offline", "--locked", "--no-run",
                                         "-p", "openfall", "--no-default-features", "--message-format=json"], cwd=ROOT)
        jpeg = next(name for msg in map(json.loads, build.splitlines())
                    if msg.get("target", {}).get("name") == "jpeg_encoder"
                    for name in msg.get("filenames", []) if name.endswith(".rlib"))
        subprocess.run(["rustc", "--edition=2021", "-O", "benchmarks/voice.rs",
                        "--extern", "jpeg_encoder=" + jpeg, "-o", runner], cwd=ROOT, check=True)
        output = subprocess.check_output([runner, str(rate), str(channels), str(count)], input=pcm)
    resample, encode = zip(*([int(t) / 1e6 for t in line.split()] for line in output.splitlines()))
    report(resample_ms=resample, encode_ms=encode)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("-n", "--runs", type=runs, default=20)
    parser.add_argument("--wav")
    args = parser.parse_args()
    try:
        benchmark(args.wav, args.runs)
    except (OSError, wave.Error, ValueError, subprocess.SubprocessError) as error:
        sys.exit(str(error))
