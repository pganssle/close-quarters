# /// script
# requires-python = ">=3.12,<3.14"
# dependencies = ["kokoro-onnx", "numpy"]
# ///
"""Speaks the lines of the campaign.

    uv run assets/source/speech.py MODEL crates/sim/src/campaign/missions.rs assets

MODEL holds kokoro-v1.0.onnx and voices-v1.0.bin, from the releases of
https://github.com/thewh1teagle/kokoro-onnx. Needs ffmpeg. Only speaks lines
that have no file yet, so delete a file to have it spoken again.
"""

import dataclasses
import pathlib
import re
import subprocess
import sys
from collections.abc import Iterator, Mapping

import kokoro_onnx
import numpy as np

LINE = re.compile(r'\b(?:Say|Call)\(\s*([A-Z]+),\s*"([^"]*)"')


@dataclasses.dataclass(frozen=True, slots=True)
class Voice:
    name: str
    speed: float = 1.0

    @property
    def language(self) -> str:
        return "en-gb" if self.name.startswith("b") else "en-us"


# The player decides what Vale looks like, so there is a voice for either.
CAST: Mapping[str, Mapping[str, Voice]] = {
    "VALE": {"-man": Voice("am_michael"), "-woman": Voice("af_heart")},
    "VENN": {"": Voice("bf_emma")},
    "SAYE": {"": Voice("am_puck")},
    "RUSK": {"": Voice("bm_george")},
    "CLERK": {"": Voice("af_kore", 1.1)},
    "PORTER": {"": Voice("am_fenrir", 1.1)},
}
SPOKEN: Mapping[str, str] = {"K. Saye": "Kay Say", "Saye": "Say"}


@dataclasses.dataclass(frozen=True, slots=True)
class Line:
    speaker: str
    text: str

    @property
    def slug(self) -> str:
        """What `web/shell.js` looks the line up by."""
        return re.sub(r"[^a-z0-9]+", "-", self.text.lower()).strip("-")

    @property
    def spoken(self) -> str:
        text = self.text
        for written, said in SPOKEN.items():
            text = text.replace(written, said)
        return text

    @property
    def longest(self) -> float:
        """Seconds until the next line may start, see `reading_time`."""
        return min(max(1.3 + len(self.text) * 0.06, 1.6), 6.5) - 0.1


def lines(missions: pathlib.Path) -> Iterator[Line]:
    for speaker, text in LINE.findall(missions.read_text()):
        yield Line(speaker, text)


def trimmed(x: np.ndarray) -> np.ndarray:
    loud = np.flatnonzero(np.abs(x) > 0.01 * np.abs(x).max())
    return x[max(loud[0] - 200, 0) : loud[-1] + 1200]


def speak(model: kokoro_onnx.Kokoro, line: Line, voice: Voice) -> tuple[np.ndarray, int]:
    speed = voice.speed
    while True:
        x, rate = model.create(line.spoken, voice=voice.name, speed=speed, lang=voice.language)
        x = trimmed(x)
        if len(x) / rate <= line.longest or speed > 1.5:
            break
        speed *= 1.08
    # All equally loud: the root mean square of whatever is not a pause.
    voiced = x[np.abs(x) > 0.05 * np.abs(x).max()]
    x = x * 0.16 / np.sqrt((voiced**2).mean())
    return np.tanh(x), rate


def main(directory: pathlib.Path, missions: pathlib.Path, assets: pathlib.Path) -> None:
    out = assets / "speech"
    out.mkdir(exist_ok=True)
    model = kokoro_onnx.Kokoro(
        str(directory / "kokoro-v1.0.onnx"), str(directory / "voices-v1.0.bin")
    )
    wanted = {
        out / f"{line.slug}{suffix}.mp3": (line, voice)
        for line in lines(missions)
        for suffix, voice in CAST[line.speaker].items()
    }
    for path in set(out.glob("*.mp3")) - wanted.keys():
        path.unlink()
    for path, (line, voice) in wanted.items():
        if path.exists():
            continue
        x, rate = speak(model, line, voice)
        print(f"{len(x) / rate:4.1f} s of {line.longest:.1f}  {path.stem}")
        subprocess.run(
            ["ffmpeg", "-v", "error", "-f", "f32le", "-ar", str(rate), "-ac", "1", "-i", "-"]
            + ["-b:a", "48k", "-map_metadata", "-1", str(path)],
            input=x.astype(np.float32).tobytes(),
            check=True,
        )


if __name__ == "__main__":
    main(*map(pathlib.Path, sys.argv[1:4]))
