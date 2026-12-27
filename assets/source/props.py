"""Converts glTF props to the game's mesh format and shrinks their textures.

Usage: blender --background --python props.py -- DOWNLOADS ASSETS

DOWNLOADS has one directory per prop, as downloaded from polyhaven.com.
"""

import math
import pathlib
import struct
import subprocess
import sys
from collections.abc import Iterable, Mapping

import bpy

# Triangles to reduce each prop to, and parts of it to leave out.
PROPS: Mapping[str, tuple[int, frozenset[str]]] = {
    "service_pistol": (
        1800,
        frozenset(f"Cylinder.0{n}" for n in ("12", "13", "14", "15", "28")) | {"Cube.017"},
    ),
    "bolt_action_rifle_7_62": (2600, frozenset({"Cube.001", "New Empty Mesh.002"})),
    "ammo_box": (1200, frozenset()),
    "medical_box": (1400, frozenset()),
    "wooden_crate_02": (900, frozenset()),
    "hanging_industrial_lamp": (900, frozenset()),
}


def write_mesh(path: pathlib.Path, obj: bpy.types.Object) -> None:
    """Vertex and index count, then per vertex 3 f32 position, 3 f32 normal
    and 2 f32 UV, then u32 indices. Converts from Blender's z-up to y-up."""
    mesh = obj.evaluated_get(bpy.context.evaluated_depsgraph_get()).to_mesh()
    mesh.calc_loop_triangles()
    uvs = mesh.uv_layers.active.data
    normals = mesh.corner_normals
    seen: dict[tuple[float, ...], int] = {}
    indices: list[int] = []
    for triangle in mesh.loop_triangles:
        for loop in triangle.loops:
            x, y, z = mesh.vertices[mesh.loops[loop].vertex_index].co
            nx, ny, nz = normals[loop].vector
            u, v = uvs[loop].uv
            key = tuple(round(f, 5) for f in (x, z, -y, nx, nz, -ny, u, 1 - v))
            indices.append(seen.setdefault(key, len(seen)))
    data = struct.pack("<2I", len(seen), len(indices))
    data += b"".join(struct.pack("<8f", *key) for key in seen)
    data += struct.pack(f"<{len(indices)}I", *indices)
    path.write_bytes(data)
    print("wrote", path.name, len(seen), "vertices", len(indices) // 3, "triangles", tuple(round(d, 2) for d in obj.dimensions))


def join(objects: Iterable[bpy.types.Object]) -> bpy.types.Object:
    chosen = list(objects)
    bpy.ops.object.select_all(action="DESELECT")
    for obj in chosen:
        obj.select_set(True)
    bpy.context.view_layer.objects.active = chosen[0]
    bpy.ops.object.make_single_user(object=True, obdata=True)
    if len(chosen) > 1:
        bpy.ops.object.join()
    joined = bpy.context.view_layer.objects.active
    joined.parent = None
    bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)
    return joined


def reduce(obj: bpy.types.Object, triangles: int) -> None:
    now = sum(len(p.vertices) - 2 for p in obj.data.polygons)
    if now > triangles:
        modifier = obj.modifiers.new("reduce", "DECIMATE")
        modifier.ratio = triangles / now


def shrink(source: pathlib.Path, target: pathlib.Path, size: int) -> None:
    subprocess.run(
        ["magick", source, "-resize", f"{size}x{size}", "-strip", "-quality", "85", target],
        check=True,
    )


def shotgun() -> bpy.types.Object:
    """A plain double-barrelled gun. Its texture is that of the crate, of which
    it only uses one patch of wood and one of steel."""
    parts = []
    for y in (-0.013, 0.013):
        bpy.ops.mesh.primitive_cylinder_add(
            radius=0.012, depth=0.68, vertices=14, location=(0.42, y, 0.03), rotation=(0, math.pi / 2, 0)
        )
        parts.append((bpy.context.object, False))
    for size, at, tilt, wood in (
        ((0.17, 0.046, 0.06), (0.03, 0, 0.018), 0.0, False),
        ((0.26, 0.044, 0.034), (0.29, 0, 0.004), 0.0, True),
        ((0.34, 0.036, 0.075), (-0.2, 0, -0.03), 0.22, True),
        ((0.05, 0.008, 0.03), (0.0, 0, -0.03), 0.0, False),
    ):
        bpy.ops.mesh.primitive_cube_add(size=1, location=at, rotation=(0, -tilt, 0))
        obj = bpy.context.object
        obj.scale = size
        bpy.ops.object.transform_apply(location=False, rotation=False, scale=True)
        bevel = obj.modifiers.new("bevel", "BEVEL")
        bevel.width = min(size) * 0.3
        bevel.segments = 3
        bpy.ops.object.modifier_apply(modifier="bevel")
        parts.append((obj, wood))
    for obj, wood in parts:
        bpy.context.view_layer.objects.active = obj
        for polygon in obj.data.polygons:
            polygon.use_smooth = True
        layer = obj.data.uv_layers.active or obj.data.uv_layers.new()
        for loop in obj.data.loops:
            co = obj.data.vertices[loop.vertex_index].co
            base, scale = (WOOD_PATCH, 0.4) if wood else (STEEL_PATCH, 0.12)
            layer.data[loop.index].uv = (base[0] + co.z * scale, base[1] + co.x * scale)
    return join(obj for obj, _ in parts)


# In the texture of the crate.
WOOD_PATCH = (0.2, 0.62)
STEEL_PATCH = (0.8, 0.5)


def main(downloads: pathlib.Path, assets: pathlib.Path) -> None:
    for name, (triangles, excluded) in PROPS.items():
        bpy.ops.wm.read_factory_settings(use_empty=True)
        bpy.ops.import_scene.gltf(filepath=str(downloads / name / f"{name}.gltf"))
        meshes = [o for o in bpy.context.scene.objects if o.type == "MESH" and o.data.name not in excluded]
        prop = join(meshes)
        reduce(prop, triangles)
        write_mesh(assets / "props" / f"{name}.mesh", prop)
        textures = downloads / name / "textures"
        for kind in ("diff", "nor_gl", "arm"):
            found = sorted(textures.glob(f"{name}*{kind}*.jpg"))
            if found:
                shrink(found[0], assets / "props" / f"{name}_{kind}.jpg", 512)
    bpy.ops.wm.read_factory_settings(use_empty=True)
    write_mesh(assets / "props" / "shotgun.mesh", shotgun())


if __name__ == "__main__":
    arguments = sys.argv[sys.argv.index("--") + 1 :]
    main(*map(pathlib.Path, arguments))
