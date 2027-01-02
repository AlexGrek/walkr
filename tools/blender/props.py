# Voxel props -> assets/models/{trash_can,toilet,hydrant,table}.glb and the pipe segments
# pipe{,2}_{straight,elbow,end}.glb (10x10x10 cell, origin at its centre) and the power grid models
# electric_{box,panel}, pole, pole_transformer, transformer_pad (sizes must match src/world/power/mod.rs),
# and the door_* leaves (10x26) and shutter slats (20x2), and the cab/shaft/rail/call_post/server set:
# cab_elevator, cab_monorail, cab_door, elevator_shaft, monorail_rail, call_post, server.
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
            n = vox.get((x + dx, y + dy, z + dz))
            if n is not None and not (colors[m][3] == 1 and colors[n][3] < 1):
                continue  # hidden face; opaque faces stay visible behind translucent voxels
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
        mat.use_backface_culling = True  # else hidden faces flicker through what touches them
        bsdf = mat.node_tree.nodes["Principled BSDF"]
        bsdf.inputs["Base Color"].default_value = col
        bsdf.inputs["Roughness"].default_value = 0.9
        bsdf.inputs["Metallic"].default_value = 0.0
        if col[3] < 1:
            bsdf.inputs["Alpha"].default_value = col[3]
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


# Doors. A leaf fills x 0..10, z 0..26; x=0 is the hinge edge, x=9 meets the other leaf, which is the
# same model turned 180 degrees. Hinged leaves sit at y=1 with handles at y 0 and 2; sliding ones are flat.
GLASS = (0.74, 0.86, 0.90, 0.72)
PAPER = (0.95, 0.90, 0.78, 0.85)
SILVER_DOOR = (0.70, 0.72, 0.75, 1)


def door(name, colors, paint, handle=(), hm=0):
    """paint(x, z) -> colour index. Any `handle` (x, z) spots make the leaf hinged and stick out."""
    y = 1 if handle else 0
    vox = {(x, y, z): paint(x, z) for x in range(10) for z in range(26)}
    for x, z in handle:
        vox[(x, 0, z)] = vox[(x, 2, z)] = hm
    export(name, vox, colors, 10, 2 * y + 1)


def edge(x, z):
    return x in (0, 9) or z in (0, 25)


# Hinged.
door("door_planks", [(0.17, 0.085, 0.035, 1), (0.12, 0.06, 0.025, 1), (0.22, 0.12, 0.055, 1),
                     (0.045, 0.045, 0.05, 1), (0.10, 0.10, 0.11, 1)],
     lambda x, z: 3 if z in (4, 5, 20, 21) else (0, 1, 2, 0, 1)[x // 2],
     handle=[(8, 10), (8, 11), (8, 12)], hm=4)

door("door_panelled", [(0.030, 0.150, 0.075, 1), (0.014, 0.075, 0.038, 1), (0.75, 0.50, 0.10, 1)],
     lambda x, z: int(x in (1, 2, 3, 6, 7, 8) and (2 <= z <= 8 or 14 <= z <= 23)),
     handle=[(8, 11), (8, 12)], hm=2)


def porthole(x, z):
    r = (x + 0.5 - 5) ** 2 + (z + 0.5 - 17) ** 2
    return 2 if r < 7 else 1 if r < 16 else 0


door("door_porthole", [(0.16, 0.25, 0.34, 1), (0.55, 0.62, 0.68, 1), GLASS, SILVER_DOOR], porthole,
     handle=[(8, 10), (8, 11), (8, 12)], hm=3)

door("door_office", [(0.55, 0.30, 0.12, 1), (0.34, 0.17, 0.065, 1), GLASS, SILVER_DOOR],
     lambda x, z: 2 if 2 <= x <= 7 and 14 <= z <= 23 else 1 if 1 <= x <= 8 and 13 <= z <= 24 else 0,
     handle=[(7, 11), (8, 11)], hm=3)

door("door_steel", [(0.09, 0.10, 0.115, 1), (0.22, 0.24, 0.27, 1), (0.50, 0.52, 0.55, 1),
                    (0.65, 0.04, 0.03, 1)],
     lambda x, z: (2 if x in (0, 9) and z % 5 == 0 else 1) if edge(x, z) else 0,
     handle=[(x, 11) for x in range(2, 9)], hm=3)

# Sliding.
door("door_blast", [(0.055, 0.062, 0.07, 1), (0.85, 0.60, 0.02, 1), (0.012, 0.012, 0.012, 1),
                    (0.22, 0.23, 0.25, 1)],
     lambda x, z: (1 + (x + z) // 2 % 2) if 1 <= z <= 4 or 12 <= z <= 15
     else 3 if z in (7, 19, 23) or (x == 8 and z in (9, 10)) else 0)

door("door_lift", [(0.50, 0.52, 0.55, 1), (0.42, 0.44, 0.47, 1), (0.07, 0.075, 0.085, 1)],
     lambda x, z: 2 if x == 9 or (x == 7 and 10 <= z <= 13) else x % 2)

door("door_glass", [(0.06, 0.07, 0.085, 1), GLASS, (0.28, 0.30, 0.33, 1)],
     lambda x, z: 0 if edge(x, z) or z == 12 else 2 if x == 8 and z in (10, 11) else 1)

door("door_paper", [(0.075, 0.035, 0.015, 1), PAPER, (0.015, 0.010, 0.008, 1)],
     lambda x, z: 0 if x % 3 == 0 or z % 5 == 0 else 2 if x == 8 and z in (11, 12) else 1)


def slat(name, colors, paint):
    """Shutter slat 20x1x2; the game stacks 13 of them."""
    export(name, {(x, 0, z): paint(x, z) for x in range(20) for z in range(2)}, colors, 20, 1)


slat("door_roller", [(0.46, 0.49, 0.52, 1), (0.27, 0.29, 0.32, 1)], lambda x, z: 1 - z)
slat("door_garage", [(0.36, 0.065, 0.030, 1), (0.22, 0.040, 0.020, 1), (0.29, 0.075, 0.022, 1)],
     lambda x, z: 2 if (x, z) in ((3, 0), (4, 0), (13, 1), (17, 0)) else 1 - z)
slat("door_grille", [(0.065, 0.072, 0.082, 1), GLASS],
     lambda x, z: int(z == 1 and x % 4 in (1, 2)))


# Cabs, shaft, rail, call post and server. Cab 30x20x30, origin at the middle of the floor's top face.
def cab(name, colors, body, trim, hitch, glass=None, hanger=None):
    """body(x, y, z) -> colour index for a wall/roof voxel. The doorway x 8..21, z 1..26 stays empty."""
    vox = {}
    box(vox, trim, range(30), range(20), (0,))  # floor
    for z in range(1, 30):
        for x in range(30):
            for y in range(20):
                wall = z == 29 or y == 19 or x in (0, 29) or (y == 0 and (x < 8 or x > 21 or z >= 27))
                if wall:
                    vox[(x, y, z)] = body(x, y, z)
    box(vox, 4, range(19, 22), (18,), range(11, 14))  # call panel: button colour, dark display row above
    box(vox, 3, range(19, 22), (18,), (14,))
    if glass is not None:  # window bands inside the wall voxels
        for z in range(12, 23):
            for y in range(2, 18):
                if y % 6 != 1:
                    vox[(0, y, z)] = vox[(29, y, z)] = glass
            for x in range(2, 28):
                if x % 6 != 1 and not (19 <= x <= 21 and z <= 14):
                    vox[(x, 19, z)] = glass
    if hanger:
        hanger(vox)
    else:
        box(vox, hitch, range(13, 17), range(8, 12), (30, 31))
    export(name, vox, colors, 30, 20, origin=(15, 10, 1))


# 0 brushed steel, 1 lighter brushed steel, 2 dark trim, 3 display, 4 button, 5 hazard yellow
ELEV = [(0.50, 0.52, 0.55, 1), (0.58, 0.60, 0.63, 1), (0.09, 0.10, 0.115, 1), (0.05, 0.08, 0.09, 1),
        (1.00, 0.55, 0.05, 1), (0.85, 0.65, 0.05, 1)]


def elev_body(x, y, z):
    if z in (1, 28, 29) or x in (0, 29) and y in (0, 19) or (y == 0 and x in (7, 22)):
        return 2
    if y == 0 and z == 27:
        return 5 if x % 4 < 2 else 2  # hazard stripe on the lintel
    return x // 3 % 2


cab("cab_elevator", ELEV, elev_body, 2, 2)

# 0 white hull, 1 blue stripe, 2 dark trim, 3 display, 4 button, 5 glass, 6 hanger steel
MONO = [(0.78, 0.80, 0.82, 1), (0.10, 0.30, 0.55, 1), (0.10, 0.11, 0.13, 1), (0.05, 0.08, 0.09, 1),
        (0.20, 1.00, 0.45, 1), (0.30, 0.60, 0.75, 0.45), (0.30, 0.32, 0.35, 1)]


def mono_body(x, y, z):
    if z in (1, 28, 29) or x in (0, 29) and y in (0, 19) or (y == 0 and x in (7, 22)):
        return 2
    return 1 if z in (5, 6) else 0


def mono_hanger(vox):
    box(vox, 6, range(13, 17), range(8, 12), (30, 31, 32))
    box(vox, 2, range(13, 17), range(8, 12), (32,))


cab("cab_monorail", MONO, mono_body, 2, 6, glass=5, hanger=mono_hanger)

# Sliding cab door leaf 7x1x26: brushed steel with a dark edge and a handle groove.
DOOR = [(0.55, 0.57, 0.60, 1), (0.42, 0.44, 0.47, 1), (0.08, 0.09, 0.10, 1)]
export("cab_door", {(x, 0, z): 2 if x == 6 or z in (0, 25) else 2 if x == 5 and 10 <= z <= 14
                    else x % 2 for x in range(7) for z in range(26)}, DOOR, 7, 1)

# Elevator shaft segment 34x22x10 (open frame), origin on the cab's centre line at the bottom.
SHAFT = [(0.30, 0.32, 0.35, 1), (0.14, 0.15, 0.17, 1), (0.85, 0.65, 0.05, 1)]
vox = {}
for x in (0, 32):
    for y in (0, 20):
        box(vox, 0, range(x, x + 2), range(y, y + 2), range(10))
box(vox, 1, range(34), (20, 21), (0, 1))
for x in (0, 32):
    box(vox, 1, range(x, x + 2), range(22), (0, 1))
for x in (0, 32):
    for y in (0, 20):
        vox[(x, y, 5)] = 2  # rivet marks on the outer corner
export("elevator_shaft", vox, SHAFT, 34, 22, origin=(17, 10, 0))

# Monorail rail segment 10x4x3 origin (5, 2, 0): concrete-grey beam, dark running groove, joint at x=0.
RAIL = [(0.40, 0.41, 0.43, 1), (0.10, 0.11, 0.12, 1), (0.60, 0.62, 0.65, 1)]
vox = {}
box(vox, 0, range(10), range(4), range(3))
box(vox, 1, range(10), (1, 2), (2,))
box(vox, 2, range(10), (0, 3), (2,))
box(vox, 1, (0,), range(4), range(3))
export("monorail_rail", vox, RAIL, 10, 4, origin=(5, 2, 0))

# Call post 4x3x13: slim post, panel on the front face (y=0) with a button and a lit screen.
POST = [(0.20, 0.22, 0.25, 1), (0.08, 0.09, 0.10, 1), (1.00, 0.55, 0.05, 1), (0.10, 0.75, 0.85, 1)]
vox = {}
box(vox, 0, (1, 2), (1, 2), range(13))
box(vox, 1, range(4), (0,), range(9, 13))
box(vox, 2, (1, 2), (0,), (10,))  # call button
box(vox, 3, (1, 2), (0,), (12,))  # status screen
export("call_post", vox, POST, 4, 3)

# Server rack 8x6x20: status LEDs and a terminal on the front, vents and cable ports on the back and sides.
SRV = [(0.07, 0.08, 0.10, 1), (0.16, 0.17, 0.20, 1), (0.10, 1.00, 0.35, 1), (1.00, 0.70, 0.05, 1),
       (1.00, 0.10, 0.10, 1), (0.10, 0.80, 0.95, 1), (0.95, 0.15, 0.75, 1), (0.02, 0.02, 0.03, 1)]
vox = {}
box(vox, 0, range(8), range(6), range(20))
box(vox, 1, range(8), range(6), (0, 19))  # plinth and cap
box(vox, 6, range(1, 7), (0,), (19,))  # magenta identification strip
box(vox, 7, range(1, 7), (0,), range(12, 18))  # terminal bezel
box(vox, 5, range(2, 6), (0,), range(13, 17))  # screen
for z in range(2, 11, 2):  # LED rows
    for x in range(1, 7):
        vox[(x, 0, z)] = (2, 2, 3, 2, 4, 2)[(x + z) % 6] if (x * 7 + z) % 5 else 3
for z in range(2, 17, 2):  # side vents
    for x in (0, 7):
        box(vox, 7, (x,), range(1, 5), (z,))
for z in range(2, 11, 2):  # back vents
    box(vox, 7, range(1, 7), (5,), (z,))
for x in (1, 3, 5):  # cable ports
    box(vox, 1, (x, x + 1), (5,), range(13, 17))
    box(vox, 3, (x,), (5,), (14,))
export("server", vox, SRV, 8, 6)
