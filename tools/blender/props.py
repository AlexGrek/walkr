# Voxel props -> assets/models/{trash_can,toilet,hydrant,table}.glb and the pipe segments
# pipe{,2}_{straight,elbow,end}.glb (10x10x10 cell, origin at its centre) and the power grid models
# electric_{box,panel}, pole, pole_transformer, transformer_pad (sizes must match src/world/power/mod.rs).
# Axes after export: voxel x = Bevy +X, voxel z = Bevy +Y (up), voxel y = Bevy -Z, so the FRONT (+Z in
# Bevy) is voxel y=0 and the back is the highest y. Default origin = footprint centre at the feet.
# Run: blender -b --factory-startup -P props.py
import os
import bmesh
import bpy

V = 0.09  # voxel size in metres (tile 0.9 m = 10 voxels)
OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "assets", "models")

# (neighbour offset, 4 corners CCW seen from outside)
FACES = [
    ((1, 0, 0), [(1, 0, 0), (1, 1, 0), (1, 1, 1), (1, 0, 1)]),
    ((-1, 0, 0), [(0, 0, 0), (0, 0, 1), (0, 1, 1), (0, 1, 0)]),
    ((0, 1, 0), [(0, 1, 0), (0, 1, 1), (1, 1, 1), (1, 1, 0)]),
    ((0, -1, 0), [(0, 0, 0), (1, 0, 0), (1, 0, 1), (0, 0, 1)]),
    ((0, 0, 1), [(0, 0, 1), (1, 0, 1), (1, 1, 1), (0, 1, 1)]),
    ((0, 0, -1), [(0, 0, 0), (0, 1, 0), (1, 1, 0), (1, 0, 0)]),
]


def box(vox, m, xs, ys, zs):
    for x in xs:
        for y in ys:
            for z in zs:
                vox[(x, y, z)] = m


def export(name, vox, colors, w, d, origin=None):
    """Mesh the voxel dict (voxel -> index into colors), footprint w x d voxels, and write name.glb.
    The model origin is the voxel-corner point `origin`, default the footprint centre at the feet."""
    ox, oy, oz = origin or (w / 2, d / 2, 0)
    bm = bmesh.new()
    verts = {}

    def vert(p):
        if p not in verts:
            verts[p] = bm.verts.new(((p[0] - ox) * V, (p[1] - oy) * V, (p[2] - oz) * V))
        return verts[p]

    for (x, y, z), m in vox.items():
        for (dx, dy, dz), quad in FACES:
            if (x + dx, y + dy, z + dz) in vox:
                continue  # hidden face
            f = bm.faces.new([vert((x + a, y + b, z + c)) for a, b, c in quad])
            f.material_index = m

    mesh = bpy.data.meshes.new(name)
    bm.to_mesh(mesh)
    bm.free()
    for i, col in enumerate(colors):
        mat = bpy.data.materials.new(f"{name}{i}")
        mat.diffuse_color = col
        mat.roughness = 0.9
        mat.metallic = 0.0
        mat.use_nodes = True
        bsdf = mat.node_tree.nodes["Principled BSDF"]
        bsdf.inputs["Base Color"].default_value = col
        bsdf.inputs["Roughness"].default_value = 0.9
        bsdf.inputs["Metallic"].default_value = 0.0
        mesh.materials.append(mat)
    obj = bpy.data.objects.new(name, mesh)
    bpy.context.scene.collection.objects.link(obj)

    os.makedirs(OUT, exist_ok=True)
    bpy.ops.export_scene.gltf(filepath=os.path.join(OUT, name + ".glb"), export_format='GLB',
                              export_apply=True, export_yup=True, use_selection=False)
    print(name, "verts", len(mesh.vertices), "tris", sum(len(p.vertices) - 2 for p in mesh.polygons))
    bpy.data.objects.remove(obj)  # keep the next export to this model only


bpy.ops.wm.read_factory_settings(use_empty=True)
for o in list(bpy.data.objects):
    bpy.data.objects.remove(o)

# Trash can 6x6x9: octagonal body z0..7 and a darker lid on z=8 (corners cut).
BODY, LID = 0, 1
vox = {}
for x in range(6):
    for y in range(6):
        if (x in (0, 5)) and (y in (0, 5)):
            continue
        vox[(x, y, 8)] = LID
        for z in range(8):
            vox[(x, y, z)] = BODY
export("trash_can", vox, [(0.12, 0.30, 0.16, 1), (0.07, 0.18, 0.10, 1)], 6, 6)

# Toilet 6x8x9: pedestal, bowl with a seat ring around water, tank at the back (+Y) with a button.
WHITE, SEAT, WATER, BUTTON = 0, 1, 2, 3
vox = {}
box(vox, WHITE, range(1, 5), range(1, 6), range(0, 3))  # pedestal
box(vox, WHITE, range(0, 6), range(0, 6), (3,))  # bowl
box(vox, SEAT, range(0, 6), range(0, 6), (4,))  # seat ring
box(vox, WATER, range(2, 4), range(1, 5), (3,))  # water is the floor of the hollow
for x in range(2, 4):
    for y in range(1, 5):
        del vox[(x, y, 4)]
box(vox, WHITE, range(0, 6), range(6, 8), range(3, 9))  # tank
box(vox, BUTTON, range(2, 4), (6,), (8,))  # flush button, flush with the tank top
export("toilet", vox, [(0.92, 0.92, 0.90, 1), (0.75, 0.75, 0.75, 1), (0.10, 0.35, 0.80, 1),
                       (0.18, 0.18, 0.20, 1)], 6, 8)

# Hydrant 6x6x8: red body, side, front and rear nozzles with silver caps, silver top nut.
RED, SILVER = 0, 1
vox = {}
box(vox, RED, range(1, 5), range(1, 5), range(0, 7))
for x in (0, 5):
    box(vox, SILVER, (x,), (2, 3), (3, 4))
for y in (0, 5):  # front and rear nozzles (rear keeps the 6-deep bounds)
    box(vox, SILVER, (2, 3), (y,), (3, 4))
box(vox, SILVER, (2, 3), (2, 3), (7,))
export("hydrant", vox, [(0.75, 0.08, 0.06, 1), (0.70, 0.72, 0.75, 1)], 6, 6)

# Table 8x8x8: light top plate on four dark corner legs.
LEGS, TOP = 0, 1
vox = {}
box(vox, TOP, range(8), range(8), (7,))
for x in (0, 7):
    for y in (0, 7):
        box(vox, LEGS, (x,), (y,), range(7))
export("table", vox, [(0.25, 0.14, 0.07, 1), (0.62, 0.42, 0.22, 1)], 8, 8)

# Pipes: 10x10x10 cell, origin at its centre. 4x4 cross-section; "pipe2" stacks two pipes along z.
STEEL, BAND, PLUG = 0, 1, 2
PIPE_COLORS = [(0.36, 0.40, 0.45, 1), (0.75, 0.35, 0.08, 1), (0.15, 0.16, 0.18, 1)]


def pipe(name, shape, stacks):
    vox = {}
    for zs in stacks:
        if shape == "straight":  # along x, orange band at x 4..5
            box(vox, STEEL, range(10), range(3, 7), zs)
            box(vox, BAND, (4, 5), range(3, 7), zs)
        elif shape == "elbow":  # arms towards +x and -y, bands at x=8 and y=1
            box(vox, STEEL, range(3, 10), range(3, 7), zs)
            box(vox, STEEL, range(3, 7), range(0, 7), zs)
            box(vox, BAND, (8,), range(3, 7), zs)
            box(vox, BAND, range(3, 7), (1,), zs)
        else:  # end: closed cap towards +x, plug at the centre side
            box(vox, STEEL, range(3, 10), range(3, 7), zs)
            box(vox, BAND, (8,), range(3, 7), zs)
            box(vox, PLUG, (3,), range(3, 7), zs)
    export(name, vox, PIPE_COLORS, 10, 10, origin=(5, 5, 5))


for shape in ("straight", "elbow", "end"):
    pipe(f"pipe_{shape}", shape, [range(3, 7)])
    pipe(f"pipe2_{shape}", shape, [range(0, 4), range(6, 10)])


# Power grid. Utility palette; front face is voxel y=0 (Bevy +Z).
BODY, SEAM, YELLOW, PALE, WOOD, CERAMIC, CAN, LID = range(8)
POWER_COLORS = [(0.35, 0.42, 0.38, 1), (0.15, 0.19, 0.17, 1), (0.90, 0.75, 0.10, 1), (0.75, 0.85, 0.88, 1),
                (0.30, 0.22, 0.15, 1), (0.88, 0.87, 0.82, 1), (0.45, 0.47, 0.48, 1), (0.22, 0.23, 0.24, 1)]

# Electric box 4x2x5 (w x d x h): seam down the front, one warning voxel on the right door.
vox = {}
box(vox, BODY, range(4), range(2), range(5))
box(vox, SEAM, (2,), (0,), range(5))
box(vox, YELLOW, (3,), (0,), (3,))
export("electric_box", vox, POWER_COLORS, 4, 2)

# Electric panel 6x2x9: two doors around a 2-wide seam, meter window on the left, hazard label right.
vox = {}
box(vox, BODY, range(6), range(2), range(9))
box(vox, SEAM, (2, 3), (0,), range(9))
box(vox, PALE, (0, 1), (0,), (5, 6))
box(vox, YELLOW, (4,), (0,), (2,))
export("electric_panel", vox, POWER_COLORS, 6, 2)


def pole(name, transformer, lamp=False):
    """Shaft 2x2x26, crossarm 2x8 at z=26 (y -3..4 around the shaft), insulators at z=27.
    Origin: bottom centre of the shaft. The can sits on the +Z side (voxel y -4..-1)."""
    vox = {}
    box(vox, WOOD, range(2), range(2), range(26))
    box(vox, WOOD, range(2), range(-3, 5), (26,))
    box(vox, CERAMIC, range(2), (-3, 4), (27,))
    if transformer:
        box(vox, CAN, range(-1, 3), range(-4, 0), range(21, 25))
        box(vox, LID, range(-1, 3), range(-4, 0), (25,))
    if lamp:  # dark arm toward +Z at z=24 and a 4x4 lamp head under its end; Bevy draws the bulb
        box(vox, LID, range(2), range(-7, 0), (24,))
        box(vox, LID, range(-1, 3), range(-8, -4), (23,))
    export(name, vox, POWER_COLORS, 2, 2, origin=(1, 1, 0))


pole("pole", False)
pole("pole_transformer", True)
pole("lamp_post", False, lamp=True)

# Bollard 1.08 m: 4x4 base, 2x2 shaft z1..9, gap at z=10 (glowing band drawn by Bevy), cap at z=11.
vox = {}
box(vox, LID, range(-1, 3), range(-1, 3), (0,))
box(vox, CAN, range(2), range(2), range(1, 10))
box(vox, LID, range(2), range(2), (11,))
export("light_short", vox, POWER_COLORS, 2, 2, origin=(1, 1, 0))

# Ceiling light housing 5x2x1 (top against the ceiling; Bevy draws the glowing strip under it).
vox = {}
box(vox, CAN, range(5), range(2), (0,))
box(vox, LID, (0, 4), range(2), (0,))
export("light_ceiling", vox, POWER_COLORS, 5, 2)

# Transformer pad 8x6x10: seam and hazard on the front, vent rows on both sides.
vox = {}
box(vox, BODY, range(8), range(6), range(10))
box(vox, SEAM, (4,), (0,), range(10))
box(vox, YELLOW, (1,), (0,), (7,))
for x in (0, 7):
    for z in (3, 5, 7):
        box(vox, SEAM, (x,), range(1, 5), (z,))
export("transformer_pad", vox, POWER_COLORS, 8, 6)
