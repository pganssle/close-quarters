# /// script
# requires-python = ">=3.12"
# dependencies = ["numpy", "pillow", "scipy"]
# ///
"""Packs the parts of MakeHuman that the game uses.

Usage: uv run people.py MAKEHUMAN PACK ASSETS

MAKEHUMAN is a checkout of github.com/makehumancommunity/makehuman and PACK the
unpacked makehuman_system_assets_cc0.zip. The order of everything in here has to
match `crates/face/src/model.rs`.
"""

import json
import pathlib
import struct
import sys
from collections.abc import Iterator, Mapping, Sequence
from typing import Final, NamedTuple

import numpy as np
from PIL import Image, ImageFilter
from scipy import ndimage

HERITAGES: Final = ("caucasian", "african", "asian")
AGES: Final = ("young", "old")
SEXES: Final = ("male", "female")

EXPRESSIONS: Final = (
    "eyebrows-left-up",
    "eyebrows-right-up",
    "eyebrows-left-down",
    "eyebrows-right-down",
    "eyebrows-left-inner-up",
    "eyebrows-right-inner-up",
    "eye-left-closure",
    "eye-right-closure",
    "eye-left-opened-up",
    "eye-right-opened-up",
    "eye-left-slit",
    "eye-right-slit",
    "mouth-open",
    "mouth-retraction",
    "mouth-protusion",
    "mouth-corner-puller",
    "mouth-depression",
    "mouth-upward-retraction",
    "mouth-depression-retraction",
    "nose-compression",
    "nose-left-elevation",
    "nose-right-elevation",
    "neck-platysma",
)
# Bake the sculpted details together so each profile costs one sparse morph.
# Order follows the Shape, Nose and Lips controls, then the age slider.
PROFILES: Final[Sequence[Mapping[str, float]]] = (
    # Natural
    {"eyes/l-eye-eyefold-up": 0.32, "mouth/mouth-cupidsbow-incr": 0.26, "cheek/l-cheek-inner-decr": 0.14},
    # Round
    {
        "head/head-round": 0.62,
        "cheek/l-cheek-volume-incr": 0.28,
        "chin/chin-height-decr": 0.15,
        "eyes/l-eye-eyefold-convex": 0.5,
        "eyebrows/eyebrows-trans-up": 0.24,
        "mouth/mouth-dimples-in": 0.4,
    },
    # Square
    {
        "head/head-square": 0.66,
        "chin/chin-width-incr": 0.35,
        "chin/chin-cleft-incr": 0.6,
        "eyebrows/eyebrows-trans-forward": 0.17,
        "eyes/l-eye-eyefold-down": 0.43,
        "mouth/mouth-scale-horiz-incr": 0.5,
    },
    # Pointed
    {
        "head/head-triangular": 0.55,
        "chin/chin-width-decr": 0.38,
        "eyes/l-eye-corner2-up": 0.54,
        "eyebrows/eyebrows-angle-up": 0.3,
        "mouth/mouth-cupidsbow-incr": 0.42,
    },
    # Oval
    {
        "head/head-oval": 0.65,
        "chin/chin-height-incr": 0.15,
        "eyes/l-eye-eyefold-up": 0.62,
        "mouth/mouth-scale-horiz-decr": 0.38,
        "eyebrows/eyebrows-angle-down": 0.14,
    },
    # Full
    {
        "head/head-fat-incr": 0.52,
        "cheek/l-cheek-volume-incr": 0.56,
        "mouth/mouth-dimples-in": 0.62,
        "eyes/l-eye-eyefold-convex": 0.65,
        "chin/chin-prominent-decr": 0.22,
    },
    # Gaunt
    {
        "cheek/l-cheek-bones-incr": 0.65,
        "cheek/l-cheek-volume-decr": 0.7,
        "cheek/l-cheek-inner-decr": 0.34,
        "eyes/l-eye-bag-incr": 0.5,
        "eyes/l-eye-eyefold-concave": 0.7,
        "mouth/mouth-laugh-lines-in": 0.55,
    },
    # Strong jaw
    {
        "chin/chin-width-incr": 0.62,
        "chin/chin-prominent-incr": 0.52,
        "chin/chin-bones-incr": 0.25,
        "chin/chin-cleft-incr": 0.78,
        "eyebrows/eyebrows-angle-down": 0.26,
        "mouth/mouth-scale-horiz-incr": 0.42,
    },
    # High cheekbones
    {
        "cheek/l-cheek-trans-up": 0.55,
        "cheek/l-cheek-bones-incr": 0.7,
        "cheek/l-cheek-inner-decr": 0.35,
        "chin/chin-width-decr": 0.32,
        "eyes/l-eye-corner2-up": 0.52,
        "eyebrows/eyebrows-angle-up": 0.32,
    },
    # Long
    {
        "chin/chin-height-incr": 0.38,
        "chin/chin-jaw-drop-incr": 0.35,
        "cheek/l-cheek-volume-decr": 0.42,
        "eyes/l-eye-corner2-down": 0.46,
        "eyes/l-eye-eyefold-up": 0.6,
        "mouth/mouth-scale-horiz-decr": 0.4,
    },
    # Heart-shaped
    {
        "cheek/l-cheek-bones-incr": 0.52,
        "chin/chin-width-decr": 0.62,
        "chin/chin-height-decr": 0.23,
        "eyes/l-eye-corner2-up": 0.45,
        "eyebrows/eyebrows-trans-up": 0.32,
        "mouth/mouth-cupidsbow-incr": 0.63,
    },
    # Broad
    {
        "chin/chin-bones-incr": 0.4,
        "chin/chin-width-incr": 0.4,
        "cheek/l-cheek-volume-incr": 0.48,
        "eyes/l-eye-eyefold-down": 0.56,
        "eyebrows/eyebrows-trans-forward": 0.19,
        "mouth/mouth-scale-horiz-incr": 0.68,
    },
)
NOSES: Final = (
    {"nose/nose-scale-horiz-incr": 0.53, "nose/nose-volume-incr": 0.4, "nose/nose-flaring-incr": 0.32},
    {"nose/nose-scale-horiz-decr": 0.54, "nose/nose-volume-decr": 0.4, "nose/nose-point-width-decr": 0.34},
    {"nose/nose-hump-incr": 0.55, "nose/nose-scale-depth-incr": 0.58, "nose/nose-point-width-incr": 0.34},
    {"nose/nose-point-up": 0.55, "nose/nose-curve-concave": 0.48, "nose/nose-nostrils-angle-up": 0.24},
    {"nose/nose-curve-convex": 0.62, "nose/nose-point-down": 0.58, "nose/nose-hump-incr": 0.32},
)
LIPS: Final = (
    {
        "mouth/mouth-lowerlip-volume-incr": 0.68,
        "mouth/mouth-upperlip-volume-incr": 0.58,
        "mouth/mouth-cupidsbow-width-incr": 0.42,
    },
    {
        "mouth/mouth-lowerlip-volume-decr": 0.55,
        "mouth/mouth-upperlip-volume-decr": 0.66,
        "mouth/mouth-philtrum-volume-incr": 0.35,
    },
)
AGE_FOLDS: Final = {
    "eyes/l-eye-bag-incr": 0.62,
    "eyes/l-eye-eyefold-down": 0.42,
    "cheek/l-cheek-trans-down": 0.34,
    "mouth/mouth-laugh-lines-in": 0.72,
}
# Bones that move together, with the joint they turn around.
BONES: Final[Sequence[tuple[str, tuple[str, ...]]]] = (
    ("root", ("root", "pelvis", "spine05", "spine04", "spine03")),
    ("spine02", ("spine02", "spine01", "clavicle", "breast", "shoulder01")),
    ("neck01", ("neck",)),
    ("head", ()),  # Whatever is left.
    ("upperarm01.L", ("upperarm01.L", "upperarm02.L")),
    ("upperarm01.R", ("upperarm01.R", "upperarm02.R")),
    ("lowerarm01.L", ("lowerarm01.L", "lowerarm02.L")),
    ("lowerarm01.R", ("lowerarm01.R", "lowerarm02.R")),
    ("wrist.L", ("wrist.L", "metacarpal1.L", "metacarpal2.L", "metacarpal3.L", "metacarpal4.L", "finger", ".L")),
    ("wrist.R", ("wrist.R", "metacarpal1.R", "metacarpal2.R", "metacarpal3.R", "metacarpal4.R", "finger", ".R")),
    ("upperleg01.L", ("upperleg01.L", "upperleg02.L")),
    ("upperleg01.R", ("upperleg01.R", "upperleg02.R")),
    ("lowerleg01.L", ("lowerleg01.L", "lowerleg02.L")),
    ("lowerleg01.R", ("lowerleg01.R", "lowerleg02.R")),
    ("foot.L", ("foot.L", "toe", ".L")),
    ("foot.R", ("foot.R", "toe", ".R")),
)
HAIR: Final = (
    "short01", "short02", "short03", "short04", "afro01",
    "bob01", "bob02", "long01", "ponytail01", "braid01",
)  # fmt: skip
BROWS: Final = ("eyebrow001", "eyebrow002", "eyebrow006", "eyebrow009", "eyebrow010", "eyebrow012")
OUTFITS: Final = (
    "male_casualsuit06",
    "male_casualsuit03",
    "male_casualsuit01",
    "male_casualsuit05",
    "male_worksuit01",
    "male_elegantsuit01",
)
SKINS: Final = tuple(
    f"skins/{age}_{heritage}_{sex}"
    for heritage in ("caucasian", "african")
    for age in AGES
    for sex in SEXES
)
EYES: Final = ("brown", "brownlight", "green", "bluegreen", "blue", "lightblue", "grey", "ice")

# Parts of the skin texture that are kept: head, shoulders with arms, and
# hands. As left, top, right and bottom, then size and place in the new one.
SKIN_WIDTH: Final = 768
SKIN_HEIGHT: Final = 1824
HEAD: Final = (0.630, 0.180, 1.0, 0.862)
REGIONS: Final = (
    (HEAD, (0, 0, 768, 1416)),
    ((0.0, 0.0, 0.77, 0.260), (0, 1416, 700, 236)),
    ((0.35, 0.795, 0.78, 1.0), (0, 1652, 360, 172)),
)

SHAPE_SCALE: Final = 3000.0
DELTA_SCALE: Final = 10000.0
# In metres from the middle of the head.
EYES_AT: Final = np.array([0.0, 0.012, 0.072])


class Obj(NamedTuple):
    vertices: np.ndarray
    uvs: np.ndarray
    # Per face, pairs of vertex and UV index.
    faces: Sequence[Sequence[tuple[int, int]]]


class Piece(NamedTuple):
    """Something that hangs on the base mesh, one row per vertex."""

    refs: np.ndarray
    weights: np.ndarray
    offsets: np.ndarray
    scales: Sequence[tuple[int, int, float]]
    obj: Obj
    hidden: frozenset[int]


def read_obj(path: pathlib.Path, group: str | None = None) -> Obj:
    vertices, uvs, faces = [], [], []
    current = None
    for line in path.read_text().splitlines():
        match line.split():
            case ["v", *rest]:
                vertices.append([float(x) for x in rest[:3]])
            case ["vt", *rest]:
                uvs.append([float(x) for x in rest[:2]])
            case ["g", name, *_]:
                current = name
            case ["f", *corners] if group is None or current == group:
                pairs = (c.split("/") for c in corners)
                faces.append([(int(p[0]) - 1, int(p[1]) - 1) for p in pairs])
    return Obj(np.array(vertices), np.array(uvs), faces)


def read_target(path: pathlib.Path, count: int) -> np.ndarray:
    delta = np.zeros((count, 3))
    for line in path.read_text().splitlines():
        if line and not line.startswith("#"):
            index, *xyz = line.split()
            delta[int(index)] = [float(x) for x in xyz]
    return delta


def symmetric(delta: np.ndarray, vertices: np.ndarray) -> np.ndarray:
    """Some of the targets for the mouth only move one half of the face."""
    moved = np.flatnonzero(np.abs(vertices[:, 0]) < 1.2)
    near = moved[(vertices[moved, 1] > 5.0)]
    place = vertices[near]
    mirrored = np.zeros_like(delta)
    flip = np.array([-1.0, 1.0, 1.0])
    for index in near:
        twin = near[np.argmin(((place - vertices[index] * flip) ** 2).sum(axis=1))]
        mirrored[index] = delta[twin] * flip
    larger = np.linalg.norm(mirrored, axis=1) > np.linalg.norm(delta, axis=1)
    return np.where(larger[:, None], mirrored, delta)


def read_ranges(words: Sequence[str]) -> Iterator[int]:
    position = 0
    while position < len(words):
        first = int(words[position])
        if position + 2 < len(words) and words[position + 1] == "-":
            yield from range(first, int(words[position + 2]) + 1)
            position += 3
        else:
            yield first
            position += 1


def read_piece(directory: pathlib.Path) -> Piece:
    (path,) = directory.glob("*.mhclo")
    scales: dict[str, tuple[int, int, float]] = {}
    rows: list[list[float]] = []
    hidden: list[str] = []
    obj_file = ""
    section = ""
    for line in path.read_text().splitlines():
        words = line.split()
        if not words or words[0].startswith("#"):
            continue
        if words[0] == "obj_file":
            obj_file = words[1]
        elif words[0] in ("x_scale", "y_scale", "z_scale"):
            scales[words[0]] = (int(words[1]), int(words[2]), float(words[3]))
        elif words[0] == "verts":
            section = "verts"
        elif words[0] == "delete_verts":
            section = "hidden"
        elif section == "verts" and words[0].isdigit():
            numbers = [float(w) for w in words]
            rows.append(numbers if len(numbers) == 9 else [numbers[0]] * 3 + [1, 0, 0, 0, 0, 0])
        elif section == "hidden" and words[0].isdigit():
            hidden += words
    table = np.array(rows)
    obj = read_obj(directory / obj_file)
    assert len(table) == len(obj.vertices), path
    return Piece(
        table[:, :3].astype(int),
        table[:, 3:6],
        table[:, 6:],
        [scales[f"{axis}_scale"] for axis in "xyz"],
        obj,
        frozenset(read_ranges(hidden)),
    )


def remap_skin(uv: np.ndarray) -> np.ndarray | None:
    """Moves the corners of a face to the new skin texture, if they are in it."""
    x, y = uv[:, 0], 1 - uv[:, 1]
    for (left, top, right, bottom), (to_x, to_y, width, height) in REGIONS:
        if x.min() >= left and x.max() <= right and y.min() >= top and y.max() <= bottom:
            new_x = to_x + (x - left) / (right - left) * width
            new_y = to_y + (y - top) / (bottom - top) * height
            return np.stack([new_x / SKIN_WIDTH, new_y / SKIN_HEIGHT], axis=1)
    return None


class Writer:
    def __init__(self) -> None:
        self.data = bytearray()

    def array(self, values: np.ndarray | Sequence[int], kind: str) -> None:
        """Number of elements, then the elements, padded to four bytes."""
        flat = np.asarray(values).ravel()
        if kind == "<i2":
            assert np.abs(flat).max(initial=0) < 32767
        raw = np.round(flat).astype(kind) if "f" not in kind else flat.astype(kind)
        self.data += struct.pack("<I", raw.size) + raw.tobytes()
        self.data += b"\0" * (-len(self.data) % 4)


def triangles(faces: Sequence[Sequence[int]]) -> list[int]:
    return [i for f in faces for k in range(1, len(f) - 1) for i in (f[0], f[k], f[k + 1])]


def write_corners(out: Writer, faces: Sequence[tuple[Sequence[int], np.ndarray]]) -> None:
    """Vertices split where the texture has a seam: vertex index and UV per
    corner, then triangles of corners."""
    corners: dict[tuple[int, int, int], int] = {}
    indexed = []
    for vertices, uvs in faces:
        keys = [(v, round(u * 16384), round(w * 16384)) for v, (u, w) in zip(vertices, uvs, strict=True)]
        indexed.append([corners.setdefault(key, len(corners)) for key in keys])
    out.array([key[0] for key in corners], "<u2")
    out.array([part for key in corners for part in key[1:]], "<i2")
    out.array(triangles(indexed), "<u2")


def bone_weights(rig: Mapping[str, Sequence[tuple[int, float]]], count: int) -> np.ndarray:
    def bone_of(name: str) -> int:
        for index, (_, names) in enumerate(BONES):
            if ".L" in names or ".R" in names:
                side = names[-1]
                stems = names[:-1]
                if name.endswith(side) and any(name.startswith(s.removesuffix(side)) for s in stems):
                    return index
            elif any(name == n or name.startswith(n) for n in names):
                return index
        return next(i for i, (joint, _) in enumerate(BONES) if joint == "head")

    weights = np.zeros((count, len(BONES)))
    for name, entries in rig.items():
        for vertex, weight in entries:
            weights[vertex, bone_of(name)] += weight
    return weights / weights.sum(axis=1, keepdims=True)


def write_people(makehuman: pathlib.Path, pack: pathlib.Path, assets: pathlib.Path) -> None:
    data = makehuman / "makehuman" / "data"
    targets = data / "targets"
    base = read_obj(data / "3dobjs" / "base.obj", "body")
    count = len(base.vertices)
    pieces = {
        name: read_piece(pack / name)
        for name in (
            *(f"hair/{n}" for n in HAIR),
            *(f"eyebrows/{n}" for n in BROWS),
            *(f"clothes/{n}" for n in OUTFITS),
            "clothes/shoes01",
            "eyelashes/eyelashes01",
            "teeth/teeth_base",
            "tongue/tongue01",
        )
    }

    skin_faces = []
    for face in base.faces:
        uv = remap_skin(np.array([base.uvs[t] for _, t in face]))
        if uv is not None:
            skin_faces.append(([v for v, _ in face], uv))

    used = {v for vertices, _ in skin_faces for v in vertices}
    for piece in pieces.values():
        used |= set(piece.refs.ravel().tolist())
        used |= {v for a, b, _ in piece.scales for v in (a, b)}
    kept = np.array(sorted(used))
    place = {int(v): i for i, v in enumerate(kept)}

    skeleton = json.loads((data / "rigs" / "default.mhskel").read_text())
    joints = [skeleton["joints"][skeleton["bones"][joint]["head"]] for joint, _ in BONES]
    helper = {
        side: sorted({v for f in read_obj(data / "3dobjs" / "base.obj", f"helper-{side}-eye").faces for v, _ in f})
        for side in "lr"
    }
    joints += [helper["l"], helper["r"]]

    out = Writer()
    out.array(np.array([len(kept), len(joints)]), "<u4")

    macro = targets / "macrodetails"
    for sex in SEXES:
        for age in AGES:
            for heritage in HERITAGES:
                shape = (
                    base.vertices
                    + read_target(macro / f"{heritage}-{sex}-{age}.target", count)
                    + read_target(macro / f"universal-{sex}-{age}-averagemuscle-averageweight.target", count)
                )
                centers = np.array([shape[joint].mean(axis=0) for joint in joints])
                out.array(np.concatenate([shape[kept], centers]) * SHAPE_SCALE, "<i2")

    def write_morph(delta: np.ndarray) -> None:
        centers = np.array([delta[joint].mean(axis=0) for joint in joints])
        rows = np.concatenate([delta[kept], centers])
        moved = np.flatnonzero(np.abs(rows).max(axis=1) > 1e-4)
        out.array(moved, "<u2")
        out.array(rows[moved] * DELTA_SCALE, "<i2")

    for name in EXPRESSIONS:
        delta = read_target(targets / "expression/units/caucasian" / f"{name}.target", count)
        write_morph(symmetric(delta, base.vertices) if name.startswith(("mouth", "neck")) else delta)
    for sculpt in (*PROFILES, *NOSES, *LIPS, AGE_FOLDS):
        delta = np.zeros_like(base.vertices, dtype=float)
        for name, weight in sculpt.items():
            delta += weight * read_target(targets / f"{name}.target", count)
            if "/l-" in name:
                twin = name.replace("/l-", "/r-")
                delta += weight * read_target(targets / f"{twin}.target", count)
        write_morph(delta)


    rig = json.loads((data / "rigs" / "default_weights.mhw").read_text())["weights"]
    weights = bone_weights(rig, count)[kept]
    top = np.argsort(-weights, axis=1)[:, :4]
    share = np.take_along_axis(weights, top, axis=1)
    out.array(top, "<u1")
    out.array(share / share.sum(axis=1, keepdims=True) * 255, "<u1")

    write_corners(out, [([place[v] for v in vertices], uv) for vertices, uv in skin_faces])
    for name in (f"clothes/{n}" for n in OUTFITS):
        out.array([place[v] for v in sorted(pieces[name].hidden & used)], "<u2")

    for piece in pieces.values():
        out.array(np.vectorize(place.__getitem__)(piece.refs), "<u2")
        out.array(piece.weights, "<f4")
        out.array(piece.offsets, "<f4")
        out.array([place[v] for a, b, _ in piece.scales for v in (a, b)], "<u2")
        out.array(np.array([size for *_, size in piece.scales]), "<f4")
        faces = [
            ([v for v, _ in face], np.array([(piece.obj.uvs[t][0], 1 - piece.obj.uvs[t][1]) for _, t in face]))
            for face in piece.obj.faces
        ]
        write_corners(out, faces)

    path = assets / "people" / "people.bin"
    path.write_bytes(out.data)
    print(path.name, len(out.data), "bytes,", len(kept), "base vertices,", len(skin_faces), "skin faces")

    mean = base.vertices + read_target(macro / "caucasian-male-young.target", count)
    eyes = np.mean([mean[joint].mean(axis=0) for joint in joints[-2:]], axis=0)
    paint_wounds(skin_faces, (mean - eyes) * 0.1 + EYES_AT, assets / "people" / "wounds.png")


def smoothstep(low: float, high: float, x: np.ndarray) -> np.ndarray:
    t = np.clip((x - low) / (high - low), 0, 1)
    return t * t * (3 - 2 * t)


def paint_wounds(
    faces: Sequence[tuple[Sequence[int], np.ndarray]], vertices: np.ndarray, path: pathlib.Path
) -> None:
    """Paints cuts that appear one after another. The alpha is 1 minus the
    share of health that has to be lost for a pixel to show."""
    width, height = SKIN_WIDTH, SKIN_HEIGHT
    place = np.full((height, width, 3), np.nan)
    for corner_ids, uvs in faces:
        for k in range(1, len(corner_ids) - 1):
            pick = [0, k, k + 1]
            p = uvs[pick] * [width, height]
            low = np.maximum(np.floor(p.min(axis=0)).astype(int) - 1, 0)
            high = np.minimum(np.ceil(p.max(axis=0)).astype(int) + 2, [width, height])
            if low[1] > REGIONS[0][1][3]:
                continue
            x, y = np.meshgrid(np.arange(low[0], high[0]) + 0.5, np.arange(low[1], high[1]) + 0.5)
            (ax, ay), (bx, by), (cx, cy) = p
            area = (bx - ax) * (cy - ay) - (cx - ax) * (by - ay)
            if abs(area) < 1e-9:
                continue
            b = ((x - ax) * (cy - ay) - (cx - ax) * (y - ay)) / area
            c = ((bx - ax) * (y - ay) - (x - ax) * (by - ay)) / area
            a = 1 - b - c
            inside = (a > -0.05) & (b > -0.05) & (c > -0.05)
            points = vertices[[corner_ids[i] for i in pick]]
            position = a[..., None] * points[0] + b[..., None] * points[1] + c[..., None] * points[2]
            place[low[1] : high[1], low[0] : high[0]][inside] = position[inside]

    x, y, z = (np.nan_to_num(place[..., i], nan=9.0) for i in range(3))
    rng = np.random.default_rng(3)

    def noise(size: int) -> np.ndarray:
        small = rng.integers(0, 256, (height // size + 2, width // size + 2), dtype=np.uint8)
        return np.asarray(Image.fromarray(small).resize((width, height), Image.Resampling.BICUBIC)) / 255

    ragged = 0.45 * noise(40) + 0.35 * noise(12) + 0.2 * noise(4)
    front = z > 0.0
    lost = np.full((height, width), 9.0)

    def wound(shape: np.ndarray, start: np.ndarray | float) -> None:
        strength = np.maximum(shape * (0.55 + 0.9 * ragged), 1e-3)
        shown = np.where(strength > 0.5, start + 0.12 * (0.5 / strength), 9.0)
        lost[front] = np.minimum(lost, shown)[front]

    def bump(cx: float, cy: float, sx: float, sy: float) -> np.ndarray:
        return np.exp(-(((x - cx) / sx) ** 2 + ((y - cy) / sy) ** 2))

    # A cut on the forehead that runs down beside the left eye.
    wound(bump(0.030, 0.062, 0.015, 0.0045) * 1.2, 0.18)
    for offset, sway, limit in ((0.0, 0.0022, -0.075), (0.010, 0.003, -0.02), (-0.008, 0.002, 0.03)):
        path_x = 0.036 + offset + np.sin(y * 85 + offset * 300) * sway + np.maximum(0.06 - y, 0) * 0.14
        line = np.exp(-(((x - path_x) / 0.0036) ** 2)) * 1.25
        wound(line * (y < 0.063) * (y > limit), 0.24 + abs(offset) * 14 + np.clip(0.063 - y, 0, 1) * 3.2)
    # A nosebleed over the lips and chin, and a graze on the right cheek.
    for side in (-0.0068, 0.0068):
        path_x = side * (1 + np.maximum(-0.03 - y, 0) * 9)
        line = np.exp(-(((x - path_x) / 0.0042) ** 2)) * 1.3
        start = 0.42 if side < 0 else 0.55
        wound(line * (y < -0.030) * (y > -0.115), start + np.clip(-0.030 - y, 0, 1) * 4.0)
    streaks = np.abs(np.sin((y * 0.9 + x * 0.35) * 620)) ** 2
    wound(bump(-0.044, -0.022, 0.017, 0.016) * (0.55 + 0.8 * streaks), 0.5)
    wound(bump(-0.030, 0.072, 0.012, 0.004) * 1.2, 0.6)
    # Spatter.
    wound((noise(7) > 0.83) * (noise(23) > 0.55) * 1.0, 0.66 + noise(9) * 0.25)

    thick = np.clip((ragged - 0.3) * 1.6, 0, 1)
    color = np.stack([96 + 60 * thick, 6 + 8 * thick, 8 + 8 * thick], axis=-1)
    alpha = np.clip(1 - lost, 0, 1) * 255
    color[alpha == 0] = [110, 9, 11]
    image = np.concatenate([color, alpha[..., None]], axis=-1).astype(np.uint8)
    Image.fromarray(image).save(path, optimize=True)


def crop_skin(source: pathlib.Path, target: pathlib.Path) -> None:
    image = Image.open(source).convert("RGB")
    size = image.width
    new = Image.new("RGB", (SKIN_WIDTH, SKIN_HEIGHT), image.getpixel((size // 200, size // 200)))
    for (left, top, right, bottom), (x, y, width, height) in REGIONS:
        part = image.crop(tuple(round(e * size) for e in (left, top, right, bottom)))
        new.paste(part.resize((width, height), Image.Resampling.LANCZOS), (x, y))
    new.save(target, quality=88)


def normals_from(source: Image.Image, strength: float) -> Image.Image:
    """Makes pores and creases stand out: dark spots become dents."""
    gray = source.convert("L")
    detail = np.asarray(gray, float) - np.asarray(gray.filter(ImageFilter.GaussianBlur(7)), float)
    dy, dx = np.gradient(np.clip(detail, -25, 25) / 255 * strength)
    normal = np.stack([-dx, dy, np.ones_like(dx)], axis=-1)
    normal /= np.linalg.norm(normal, axis=-1, keepdims=True)
    return Image.fromarray(((normal * 0.5 + 0.5) * 255).astype(np.uint8))


def gray_with_alpha(source: pathlib.Path, target: pathlib.Path, size: int, mean: float) -> None:
    """A texture that takes its colour from the material."""
    image = Image.open(source).convert("RGBA").resize((size, size), Image.Resampling.LANCZOS)
    pixels = np.asarray(image, float) / 255
    alpha = pixels[..., 3]
    gray = pixels[..., :3] @ [0.3, 0.59, 0.11]
    solid = alpha > alpha.max() / 2
    if gray[solid].mean() < 0.05:
        gray[:] = 1  # Drawn in black, so all of it is in the alpha.
    gray = np.clip(gray / gray[solid].mean() * mean, 0, 1)
    gray[~solid] = np.where(alpha[~solid] > 0.05, gray[~solid], mean)
    result = np.stack([gray, gray, gray, alpha], axis=-1)
    Image.fromarray((result * 255).astype(np.uint8)).save(target, quality=82)


def even_strands(source: pathlib.Path, target: pathlib.Path) -> None:
    """Hair that takes its colour from the material.

    The pictures have highlights and shadows painted in, and most are very
    dark. Only the strands are kept, with the same contrast everywhere.
    """
    image = Image.open(source).convert("RGBA").resize((1024, 1024), Image.Resampling.LANCZOS)
    pixels = np.asarray(image, float) / 255
    alpha = pixels[..., 3]
    gray = pixels[..., :3] @ [0.3, 0.59, 0.11]
    weight = alpha + 1e-4

    def around(values: np.ndarray, reach: float) -> np.ndarray:
        blurred = ndimage.gaussian_filter(values * weight, reach)
        return blurred / ndimage.gaussian_filter(weight, reach)

    broad = around(gray, 24)
    detail = gray - broad
    contrast = np.maximum(np.sqrt(around(detail**2, 40)), 0.012)
    middle = np.average(broad, weights=weight)
    spread = max(np.sqrt(np.average((broad - middle) ** 2, weights=weight)), 0.01)
    gray = 0.56 + 0.16 * np.clip(detail / contrast, -2.4, 2.4) + 0.06 * np.tanh((broad - middle) / spread)
    gray = np.where(alpha > 0.05, np.clip(gray, 0.05, 1), 0.56)
    result = (np.stack([gray, gray, gray, alpha], axis=-1) * 255).astype(np.uint8)
    Image.fromarray(result).save(target, quality=85)
    strands = Image.fromarray(result[..., 0]).resize((512, 512), Image.Resampling.LANCZOS)
    normals_from(strands, 2.5).save(target.with_name(f"{target.stem}_normal.jpg"), quality=80)


def write_textures(pack: pathlib.Path, assets: pathlib.Path) -> None:
    people = assets / "people"
    for name in SKINS:
        (source,) = (pack / name).glob("*diffuse.png")
        crop_skin(source, people / f"{name.removeprefix('skins/')}.jpg")
    reference = Image.open(people / "young_caucasian_male.jpg")
    normals_from(reference, 9.0).save(people / "skin_normal.jpg", quality=85)
    for name in HAIR:
        (source,) = (pack / "hair" / name).glob("*_diffuse.png")
        even_strands(source, people / f"{name}.webp")
    for name in BROWS:
        gray_with_alpha(pack / "eyebrows" / name / f"{name}.png", people / f"{name}.webp", 256, 0.7)
    gray_with_alpha(pack / "eyelashes/eyelashes01/eyelashes01.png", people / "lashes.webp", 256, 0.5)
    for name in EYES:
        image = Image.open(pack / "eyes" / "materials" / f"{name}_eye.png").convert("RGB")
        size = image.width
        box = tuple(round(e * size) for e in (0.713 - 0.28, 0.300 - 0.28, 0.713 + 0.28, 0.300 + 0.28))
        image.crop(box).resize((256, 256), Image.Resampling.LANCZOS).save(people / f"eye_{name}.jpg", quality=90)
    for name in OUTFITS:
        source = pack / "clothes" / name
        gray = np.asarray(Image.open(source / f"{name}_diffuse.png").convert("L").resize((1024, 1024)), float)
        gray = np.clip(gray / np.percentile(gray, 95) * 225, 0, 255).astype(np.uint8)
        if name == "male_casualsuit06":
            gray[:410] = 225  # There is a logo on the shirt.
        Image.fromarray(gray).save(people / f"{name}.jpg", quality=84)
        normal = source / f"{name}_normal.png"
        if normal.exists():
            Image.open(normal).convert("RGB").resize((512, 512)).save(people / f"{name}_normal.jpg", quality=85)
    for source, name, size in (
        (pack / "clothes/shoes01/shoes01_diffuse.png", "shoes", 256),
        (pack / "teeth/teeth_base/teeth.png", "teeth", 512),
        (pack / "tongue/tongue01/tongue01_diffuse.png", "tongue", 128),
    ):
        Image.open(source).convert("RGB").resize((size, size)).save(people / f"{name}.jpg", quality=85)

    # Cross sections of stubble: dots that are densest in their middle.
    rng = np.random.default_rng(5)
    fur = np.zeros((256, 256))
    shade = np.full((256, 256), 0.8)
    yy, xx = np.mgrid[0:256, 0:256]
    for cx, cy, size in rng.uniform([0, 0, 1.0], [256, 256, 2.2], (4600, 3)):
        dx = np.minimum(np.abs(xx - cx), 256 - np.abs(xx - cx))
        dy = np.minimum(np.abs(yy - cy), 256 - np.abs(yy - cy))
        hair = np.exp(-(dx**2 + dy**2) / (size * size))
        shade = np.where(hair > fur, 0.55 + 0.45 * rng.random(), shade)
        fur = np.maximum(fur, hair)
    pixels = np.stack([shade * 255, fur * 255], axis=-1).astype(np.uint8)
    Image.fromarray(pixels, "LA").save(people / "fur.png", optimize=True)


def main(makehuman: pathlib.Path, pack: pathlib.Path, assets: pathlib.Path) -> None:
    write_people(makehuman, pack, assets)
    write_textures(pack, assets)


if __name__ == "__main__":
    main(*(pathlib.Path(argument) for argument in sys.argv[1:]))
