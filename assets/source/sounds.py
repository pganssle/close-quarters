# /// script
# requires-python = ">=3.12"
# dependencies = ["numpy"]
# ///
"""Cuts the game's sounds out of public domain recordings.

    uv run assets/source/sounds.py DOWNLOADS assets

DOWNLOADS holds one directory per pack, named as in PACKS, with its archive
unpacked. Needs ffmpeg.
"""

import dataclasses
import pathlib
import subprocess
import sys
from collections.abc import Iterator, Mapping

import numpy as np

RATE = 48_000
GUNS = "firearms/Prepared SFX Library"
PACKS: Mapping[str, str] = {
    "firearms": "the-free-firearm-sound-library",
    "reload": "gun-reload-sounds",
    "steps": "fantozzis-footsteps-grasssand-stone",
    "metal": "metal-footsteps-on-concrete",
    "sfx": "100-cc0-sfx",
    "sfx2": "100-cc0-sfx-2",
    "bangs": "25-cc0-bang-firework-sfx",
    "water": "40-cc0-water-splash-slime-sfx",
    "wind": "wind",
    "man": "15-vocal-male-strainhurtpainjump-sounds",
    "dying": "grunts-male-death-and-pain",
    "woman": "female-hurt-grunts-groans",
    "laughter": "do-you-remember-laughter",
    "breath": "breathing-tired",
}


@dataclasses.dataclass(frozen=True, slots=True)
class Cut:
    """A stretch of a recording, in seconds."""

    file: str
    start: float = 0.0
    length: float = 9.0
    fade: float = 0.05
    speed: float = 1.0


@dataclasses.dataclass(frozen=True, slots=True)
class Loop:
    """`length` seconds that can be repeated without a seam."""

    file: str
    length: int


def shot(file: str, at: float, length: float) -> Cut:
    return Cut(f"{GUNS}/{file}", at - 0.012, length, length * 0.6)


def voices(pack: str, *numbers: int) -> tuple[Cut, ...]:
    return tuple(Cut(f"{pack}/slightscream-{n:02}.flac", 0.03) for n in numbers)


def dying(*spans: tuple[float, float]) -> tuple[Cut, ...]:
    return tuple(Cut("dying/death pain grunts.wav", a - 0.03, b - a + 0.1) for a, b in spans)


def woman(*spans: tuple[float, float]) -> tuple[Cut, ...]:
    file = "woman/female_hurt_grunts_groans_1.ogg"
    return tuple(Cut(file, a - 0.03, b - a + 0.1) for a, b in spans)


def laughs(speed: float) -> tuple[Cut, ...]:
    spans = ((0.70, 1.52), (13.59, 14.33), (2.81, 4.17))
    file = "laughter/ogalaughter_2.ogg"
    return tuple(Cut(file, a - 0.03, b - a + 0.1, speed=speed) for a, b in spans)


SOUNDS: Mapping[str, tuple[Cut | Loop, ...]] = {
    "pistol": (
        shot("1911/A_42P.wav", 0.94, 1.3),
        shot("1911/A_42P.wav", 5.0, 1.3),
        shot("Walther PPQ/X_31P.wav", 1.085, 1.3),
    ),
    "rifle": (
        shot("AK-47/C_28P.wav", 0.61, 1.1),
        shot("AK-47/C_28P.wav", 3.255, 1.1),
        shot("AR-15/D_32P.wav", 0.7, 1.1),
        shot("AR-15/D_32P.wav", 5.645, 1.1),
    ),
    "shotgun": (
        shot("Mossberg/N_30P.wav", 1.695, 1.8),
        shot("Mossberg/N_30P.wav", 4.96, 1.8),
        shot("Nova/O_21P.wav", 0.43, 1.8),
    ),
    "pump": (Cut("reload/shotguncock_0.wav"),),
    "reload": (Cut("reload/gunreload1.wav", 0.04), Cut("reload/assaultriflereload1_0.wav", 0.1)),
    "click": (Cut("sfx2/sfx100v2_switch_01.ogg"),),
    "thunder": (
        Cut("sfx2/sfx100v2_thunder_01.ogg", 0, 4.5, 2.0),
        Cut("bangs/cannon_02.ogg", speed=0.45),
        Cut("bangs/bang_10.ogg", speed=0.4),
    ),
    "impact": tuple(Cut(f"sfx2/sfx100v2_stones_0{n}.ogg", 0, 0.4) for n in (1, 2, 3)),
    "body": (Cut("sfx2/sfx100v2_wood_hit_01.ogg"), Cut("sfx2/sfx100v2_wood_hit_02.ogg")),
    "gear": (Cut("sfx2/sfx100v2_items_01.ogg"), Cut("sfx2/sfx100v2_items_02.ogg")),
    "air": (Cut("sfx2/sfx100v2_air_03.ogg"),),
    "steam": (Cut("sfx2/sfx100v2_air_02.ogg"),),
    "slam": (Cut("sfx/slam_02.ogg"), Cut("sfx/slam_03.ogg")),
    "metal": tuple(Cut(f"sfx/metal_{n:02}.ogg") for n in (4, 5, 7, 8)),
    "gate": (Cut("sfx/metal_12.ogg", speed=0.6),),
    "clank": tuple(Cut(f"sfx/metal_{n:02}.ogg") for n in (1, 3)),
    "handset": (Cut("sfx/microwave_door_open.ogg"),),
    "step-concrete": tuple(Cut(f"steps/Fantozzi-Stone{s}.flac") for s in ("L1", "L2", "L3", "R1", "R2", "R3")),
    "step-grass": tuple(Cut(f"steps/Fantozzi-Sand{s}.flac") for s in ("L1", "L2", "L3", "R1", "R2", "R3")),
    "step-metal": tuple(Cut(f"metal/metal_steps_{n:02}.wav") for n in (6, 7, 9, 10, 11, 23, 24, 25)),
    "step-water": tuple(Cut(f"water/splash_{n:02}.ogg", 0, 0.5, 0.2) for n in (6, 8, 14, 15)),
    "hurt-man": voices("man", 1, 3, 6, 8),
    "yelp-man": voices("man", 2, 4, 9, 13),
    "jump-man": voices("man", 11),
    "fall-man": dying((8.36, 9.06), (27.59, 28.44), (31.52, 32.47), (40.41, 41.0)),
    "chuckle-man": laughs(1.0),
    "hurt-woman": woman((0.44, 1.09), (2.10, 2.67), (7.35, 8.05)),
    "yelp-woman": woman((3.72, 4.09), (2.10, 2.67), (11.70, 12.51)),
    "jump-woman": woman((3.72, 3.95)),
    "fall-woman": woman((4.96, 6.07), (9.39, 10.26)),
    "chuckle-woman": laughs(1.3),
    "sigh": (Cut("breath/breathing tired.wav", 0.0, 1.5, 0.4),),
    "wind-loop": (Loop("wind/Wind.ogg", 5),),
    "room-loop": (Loop("sfx2/sfx100v2_loop_machine_01.ogg", 6),),
}


def find(downloads: pathlib.Path, file: str) -> pathlib.Path:
    """Archives nest their files differently, so only the name has to match."""
    pack, _, rest = file.partition("/")
    wanted = pathlib.PurePath(rest)
    for path in sorted((downloads / pack).resolve().rglob(wanted.name.replace(" ", "*"))):
        if wanted.parent.name in ("", "Prepared SFX Library", path.parent.name):
            return path
    raise FileNotFoundError(f"{file} (from https://opengameart.org/content/{PACKS[pack]})")


def read(path: pathlib.Path, speed: float = 1.0) -> np.ndarray:
    command = ["ffmpeg", "-v", "error", "-i", path, "-ac", "1", "-af", "highpass=f=30"]
    # Declaring another rate slows down or speeds up, like a tape.
    command[-1] += f",aresample={RATE},asetrate={round(RATE * speed)},aresample={RATE}"
    done = subprocess.run([*command, "-f", "f32le", "-"], capture_output=True, check=True)
    return np.frombuffer(done.stdout, np.float32)


def render(downloads: pathlib.Path, piece: Cut | Loop) -> np.ndarray:
    if isinstance(piece, Loop):
        x = read(find(downloads, piece.file))
        period = piece.length * RATE
        # What follows the loop fades out over its beginning.
        overlap = min(len(x) - period, RATE)
        ramp = np.sqrt(np.linspace(0, 1, overlap, dtype=np.float32))
        loop = x[:period].copy()
        loop[:overlap] = loop[:overlap] * ramp + x[period : period + overlap] * ramp[::-1]
        # MP3 moves the start by a few milliseconds, so leave some around it.
        margin = RATE // 4
        return np.concatenate([loop[-margin:], loop, loop[:margin]])
    x = read(find(downloads, piece.file), piece.speed)
    start = round(max(piece.start, 0) / piece.speed * RATE)
    x = x[start : start + round(piece.length / piece.speed * RATE)].copy()
    # Leave out the silence at both ends, which would only add delay.
    size = np.abs(x) / np.abs(x).max()
    first, last = np.flatnonzero(size > 0.02)[0], np.flatnonzero(size > 0.004)[-1]
    x = x[max(first - RATE // 500, 0) : last + 1]
    fade_in, fade_out = min(RATE // 1000, len(x)), min(round(piece.fade * RATE), len(x))
    x[:fade_in] *= np.linspace(0, 1, fade_in)
    x[-fade_out:] *= np.linspace(1, 0, fade_out) ** 2
    return x


def level(x: np.ndarray) -> np.ndarray:
    """Makes the loudest twentieth of a second about equally loud everywhere.

    Shots and steps are a short spike with little behind it, so turning them
    up squashes the spike, at most to a sixth.
    """
    window = min(RATE // 20, len(x))
    x = x / np.abs(x).max()
    power = np.convolve(x**2, np.ones(window) / window, "valid").max()
    gain = min(0.25 / np.sqrt(power), 6.0)
    return x * gain if gain < 0.8 else 0.9 * np.tanh(x * gain)


def sounds(downloads: pathlib.Path) -> Iterator[tuple[str, np.ndarray]]:
    for name, pieces in SOUNDS.items():
        for i, piece in enumerate(pieces, 1):
            yield f"{name}.{i}", level(render(downloads, piece))


def main(downloads: pathlib.Path, assets: pathlib.Path) -> None:
    out = assets / "sounds"
    out.mkdir(exist_ok=True)
    for name, x in sounds(downloads):
        subprocess.run(
            ["ffmpeg", "-v", "error", "-y", "-f", "f32le", "-ar", str(RATE), "-ac", "1", "-i", "-"]
            + ["-b:a", "64k", "-map_metadata", "-1", str(out / f"{name}.mp3")],
            input=x.astype(np.float32).tobytes(),
            check=True,
        )


if __name__ == "__main__":
    main(*map(pathlib.Path, sys.argv[1:3]))
