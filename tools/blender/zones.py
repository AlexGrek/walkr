# Voxel models for the map zones (office, warehouse, factory, power plant, street, plaza)
# -> assets/models/<name>.glb. Same conventions as props.py: 9 cm voxels, voxel x = Bevy +X,
# z = up, y=0 is the FRONT, origin = footprint centre at the feet. Faces are greedy-merged and every
# model is asserted to fill exactly its W x D x H box (the collider) in one connected piece.
# Run: blender -b --factory-startup -P tools/blender/zones.py
import math
import os

import bmesh
import bpy

V = 0.09
OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "assets", "models")

# Linear colours. A 5th value is emission strength.
C = {
    "black": (0.012, 0.012, 0.014, 1), "rubber": (0.025, 0.025, 0.028, 1),
    "dark": (0.06, 0.065, 0.075, 1), "gun": (0.13, 0.14, 0.16, 1),
    "steel": (0.30, 0.32, 0.35, 1), "silver": (0.55, 0.57, 0.60, 1),
    "white": (0.75, 0.74, 0.70, 1), "cream": (0.55, 0.50, 0.38, 1),
    "beige": (0.36, 0.31, 0.22, 1), "concrete": (0.33, 0.32, 0.30, 1),
    "concrete2": (0.24, 0.235, 0.225, 1), "stone": (0.48, 0.46, 0.40, 1),
    "wood": (0.30, 0.16, 0.065, 1), "wood2": (0.19, 0.095, 0.04, 1), "wood3": (0.44, 0.27, 0.12, 1),
    "card": (0.36, 0.23, 0.11, 1), "card2": (0.27, 0.165, 0.075, 1), "tape": (0.55, 0.43, 0.22, 1),
    "red": (0.38, 0.04, 0.03, 1), "red2": (0.24, 0.025, 0.02, 1), "orange": (0.70, 0.23, 0.02, 1),
    "yellow": (0.75, 0.50, 0.03, 1), "green": (0.08, 0.24, 0.07, 1), "green2": (0.045, 0.15, 0.045, 1),
    "green3": (0.16, 0.34, 0.08, 1), "teal": (0.03, 0.17, 0.17, 1), "teal2": (0.02, 0.10, 0.11, 1),
    "blue": (0.035, 0.11, 0.30, 1), "blue2": (0.02, 0.06, 0.18, 1), "soil": (0.07, 0.04, 0.02, 1),
    "terra": (0.40, 0.13, 0.05, 1), "bronze": (0.16, 0.22, 0.15, 1), "bronze2": (0.09, 0.13, 0.09, 1),
    "glass": (0.12, 0.22, 0.28, 1), "water": (0.04, 0.24, 0.40, 1), "foam": (0.45, 0.70, 0.78, 1),
    "bottle": (0.20, 0.50, 0.75, 1), "flower": (0.70, 0.06, 0.20, 1), "violet": (0.22, 0.07, 0.40, 1),
    "lit_cyan": (0.05, 0.70, 0.90, 1, 2.0), "lit_green": (0.08, 0.90, 0.25, 1, 2.0),
    "lit_red": (0.95, 0.05, 0.03, 1, 2.0), "lit_amber": (1.00, 0.45, 0.02, 1, 2.0),
    "lit_white": (0.80, 0.90, 1.00, 1, 1.0), "screen": (0.02, 0.22, 0.35, 1, 1.0),
}


class Vox(dict):
    """(x, y, z) -> colour name. Boxes are given as half-open ranges."""

    def box(self, m, x0, x1, y0, y1, z0, z1):
        for x in range(x0, x1):
            for y in range(y0, y1):
                for z in range(z0, z1):
                    self[(x, y, z)] = m

    def put(self, m, *spots):
        for s in spots:
            self[s] = m

    def cut(self, x0, x1, y0, y1, z0, z1):
        for x in range(x0, x1):
            for y in range(y0, y1):
                for z in range(z0, z1):
                    self.pop((x, y, z), None)

    def cyl(self, m, axis, ca, cb, r, t0, t1, inner=0.0):
        """Cylinder (or tube) along `axis`; (ca, cb) is the centre on the other two axes, in order."""
        for a in range(math.floor(ca - r), math.ceil(ca + r)):
            for b in range(math.floor(cb - r), math.ceil(cb + r)):
                d = math.hypot(a + 0.5 - ca, b + 0.5 - cb)
                if not inner <= d <= r or (inner and d == inner):
                    continue
                for t in range(t0, t1):
                    self[{"x": (t, a, b), "y": (a, t, b), "z": (a, b, t)}[axis]] = m


def quads(vox):
    """Visible faces, greedily merged per plane and colour: yields (colour, 4 corners CCW from outside)."""
    for axis in range(3):
        u, w = (axis + 1) % 3, (axis + 2) % 3  # u x w = axis
        for side in (1, -1):
            planes = {}
            for p, m in vox.items():
                n = list(p)
                n[axis] += side
                if tuple(n) not in vox:
                    planes.setdefault(p[axis] + (side > 0), {})[(p[u], p[w])] = m
            for h, cells in planes.items():
                while cells:
                    a, b = min(cells, key=lambda k: (k[1], k[0]))
                    m = cells[(a, b)]
                    da = 1
                    while cells.get((a + da, b)) == m:
                        da += 1
                    db = 1
                    while all(cells.get((a + i, b + db)) == m for i in range(da)):
                        db += 1
                    for i in range(da):
                        for j in range(db):
                            del cells[(a + i, b + j)]
                    ring = [(a, b), (a + da, b), (a + da, b + db), (a, b + db)]
                    corners = []
                    for cu, cw in ring if side > 0 else ring[::-1]:
                        p = [0, 0, 0]
                        p[axis], p[u], p[w] = h, cu, cw
                        corners.append(tuple(p))
                    yield m, corners


def check(name, vox, size):
    for i in range(3):
        lo, hi = min(p[i] for p in vox), max(p[i] for p in vox) + 1
        assert (lo, hi) == (0, size[i]), f"{name}: axis {i} spans {lo}..{hi}, not 0..{size[i]}"
    seen = {p for p in vox if p[2] == 0}
    todo = list(seen)
    while todo:
        x, y, z = todo.pop()
        for n in ((x + 1, y, z), (x - 1, y, z), (x, y + 1, z), (x, y - 1, z), (x, y, z + 1), (x, y, z - 1)):
            if n in vox and n not in seen:
                seen.add(n)
                todo.append(n)
    assert len(seen) == len(vox), f"{name}: {len(vox) - len(seen)} floating voxels, e.g. {min(set(vox) - seen)}"


def painted():
    """A plain material that takes its colour from the vertices."""
    mat = bpy.data.materials.get("painted")
    if mat is None:
        mat = bpy.data.materials.new("painted")
        mat.use_nodes = True
        mat.use_backface_culling = True  # else hidden faces flicker through what touches them
        nodes = mat.node_tree.nodes
        bsdf = next(n for n in nodes if n.type == "BSDF_PRINCIPLED")
        color = nodes.new("ShaderNodeVertexColor")
        color.layer_name = "Color"
        mat.node_tree.links.new(color.outputs["Color"], bsdf.inputs["Base Color"])
        bsdf.inputs["Roughness"].default_value = 0.9
        bsdf.inputs["Metallic"].default_value = 0.0
    return mat


def export(name, vox, size):
    check(name, vox, size)
    names = sorted(set(vox.values()))
    bm = bmesh.new()
    verts = {}

    def vert(p):
        if p not in verts:
            verts[p] = bm.verts.new(((p[0] - size[0] / 2) * V, (p[1] - size[1] / 2) * V, p[2] * V))
        return verts[p]

    # Every mesh costs a draw, so all plain colours share one, which has them in its vertices. Only
    # what glows gets materials of its own.
    glowing = [key for key in names if len(C[key]) > 4]
    paint = bm.loops.layers.float_color.new("Color")
    for m, corners in quads(vox):
        face = bm.faces.new([vert(p) for p in corners])
        face.material_index = glowing.index(m) + 1 if m in glowing else 0
        for loop in face.loops:
            loop[paint] = (1, 1, 1, 1) if m in glowing else C[m][:4]
    mesh = bpy.data.meshes.new(name)
    bm.to_mesh(mesh)
    bm.free()
    mesh.materials.append(painted())
    for key in glowing:
        col = C[key]
        mat = bpy.data.materials.get(key) or bpy.data.materials.new(key)
        mat.diffuse_color = col[:4]
        mat.use_nodes = True
        mat.use_backface_culling = True  # else hidden faces flicker through what touches them
        bsdf = mat.node_tree.nodes["Principled BSDF"]
        bsdf.inputs["Base Color"].default_value = col[:4]
        bsdf.inputs["Roughness"].default_value = 0.9
        bsdf.inputs["Metallic"].default_value = 0.0
        bsdf.inputs["Emission Color"].default_value = col[:4]
        bsdf.inputs["Emission Strength"].default_value = col[4]
        mesh.materials.append(mat)
    obj = bpy.data.objects.new(name, mesh)
    bpy.context.scene.collection.objects.link(obj)
    path = os.path.join(OUT, name + ".glb")
    bpy.ops.export_scene.gltf(filepath=path, export_format='GLB', export_apply=True, export_yup=True,
                              use_selection=False)
    print("MODEL", name, "tris", sum(len(p.vertices) - 2 for p in mesh.polygons), "bytes", os.path.getsize(path))
    bpy.data.objects.remove(obj)
    bpy.data.meshes.remove(mesh)


MODELS = {}


def model(w, d, h):
    def wrap(build):
        MODELS[build.__name__] = (build, (w, d, h))
        return build
    return wrap


def noise(*p):
    """Deterministic 0..99 per cell, so re-export gives the same files."""
    n = 0
    for c in p:
        n = (n * 7919 + c * 104729 + 12345) % 1000003
    return (n // 7) % 100


# --- Office -----------------------------------------------------------------

@model(18, 8, 13)
def desk(v):
    v.box("wood", 0, 18, 0, 8, 7, 8)
    v.box("wood2", 0, 1, 1, 8, 0, 7)
    v.box("wood2", 1, 12, 7, 8, 3, 7)  # modesty panel
    v.box("wood2", 12, 18, 1, 8, 0, 7)  # drawer unit
    for z in (1, 3, 5):
        v.box("wood3", 13, 17, 0, 1, z, z + 1)
        v.put("silver", (14, 0, z), (15, 0, z))
    v.box("dark", 5, 10, 5, 7, 8, 9)  # monitor foot and stand
    v.box("dark", 7, 8, 6, 7, 9, 10)
    v.box("dark", 3, 12, 5, 6, 9, 13)
    v.box("screen", 4, 11, 5, 6, 10, 12)
    v.box("lit_cyan", 5, 8, 5, 6, 11, 12)
    v.box("gun", 4, 11, 1, 3, 8, 9)  # keyboard
    for x in range(5, 11, 2):
        v.put("silver", (x, 2, 8))
    v.box("dark", 13, 14, 2, 3, 8, 9)  # mouse
    v.box("red", 15, 17, 5, 7, 8, 10)  # mug
    v.box("white", 1, 3, 2, 5, 8, 9)  # papers


@model(6, 6, 11)
def office_chair(v):
    v.box("rubber", 0, 6, 2, 4, 0, 1)
    v.box("rubber", 2, 4, 0, 6, 0, 1)
    v.box("steel", 2, 4, 2, 4, 1, 4)
    v.box("dark", 0, 6, 0, 6, 4, 5)
    v.box("teal", 0, 6, 0, 5, 5, 6)
    v.box("dark", 2, 4, 5, 6, 5, 6)
    v.box("teal", 1, 5, 5, 6, 6, 11)
    v.box("teal2", 2, 4, 5, 6, 7, 9)
    for x in (0, 5):  # armrests
        v.box("gun", x, x + 1, 3, 4, 6, 7)
        v.box("dark", x, x + 1, 1, 5, 7, 8)


@model(8, 6, 15)
def filing_cabinet(v):
    v.box("steel", 0, 8, 1, 6, 0, 15)
    v.box("gun", 0, 8, 1, 6, 0, 1)
    v.box("gun", 0, 8, 1, 6, 14, 15)
    for z in (1, 5, 10):
        top = z + 4 + (z > 1)
        v.box("silver", 1, 7, 0, 1, z, top - 1)
        v.box("dark", 3, 5, 0, 1, top - 2, top - 1)
        v.box("cream", 3, 5, 0, 1, z + 1, z + 2)
    v.put("lit_red", (6, 0, 12))


@model(6, 6, 16)
def potted_plant(v):
    v.box("terra", 1, 5, 1, 5, 0, 4)
    v.box("red2", 1, 5, 1, 5, 1, 2)
    v.box("terra", 0, 6, 0, 6, 4, 5)
    v.box("soil", 1, 5, 1, 5, 4, 5)
    v.box("wood2", 2, 4, 2, 4, 5, 10)
    for x in range(6):
        for y in range(6):
            for z in range(7, 16):
                r = ((x - 2.5) / 3.1) ** 2 + ((y - 2.5) / 3.1) ** 2 + ((z - 11) / 4.7) ** 2
                if r <= 1:
                    v[(x, y, z)] = ("green", "green", "green2", "green3")[noise(x, y, z) % 4]
    v.put("green3", (0, 2, 9), (5, 3, 12), (2, 0, 12), (3, 5, 10), (2, 2, 15))


@model(5, 5, 14)
def water_cooler(v):
    v.box("white", 0, 5, 0, 5, 0, 8)
    v.box("gun", 0, 5, 0, 5, 0, 1)
    v.cut(1, 4, 0, 1, 4, 7)  # tap alcove
    v.box("dark", 1, 4, 1, 2, 4, 7)
    v.put("blue", (1, 0, 6))
    v.put("lit_red", (3, 0, 6))
    v.box("steel", 1, 4, 0, 1, 3, 4)
    v.box("silver", 0, 5, 0, 5, 8, 9)
    v.cyl("bottle", "z", 2.5, 2.5, 2.3, 9, 13)
    v.cyl("foam", "z", 2.5, 2.5, 2.3, 11, 12)
    v.box("blue", 1, 4, 1, 4, 13, 14)


@model(28, 16, 8)
def meeting_table(v):
    for x in (4, 20):
        v.box("dark", x, x + 4, 5, 11, 0, 1)
        v.box("gun", x + 1, x + 3, 7, 9, 1, 6)
    v.box("gun", 6, 22, 7, 9, 2, 3)
    v.box("wood2", 0, 28, 0, 16, 6, 7)
    for x, y in ((0, 0), (27, 0), (0, 15), (27, 15)):
        v.pop((x, y, 6))
    v.box("wood", 2, 26, 2, 14, 6, 7)
    for x, y in ((6, 3), (18, 3), (6, 10), (18, 10)):
        v.box("white", x, x + 3, y, y + 3, 6, 7)
    v.box("black", 12, 16, 6, 10, 7, 8)  # conference phone
    v.put("lit_green", (13, 7, 7), (14, 8, 7))


@model(8, 7, 12)
def copier(v):
    v.box("beige", 0, 8, 1, 7, 0, 9)
    v.box("gun", 0, 8, 1, 7, 0, 1)
    for z in (2, 4):
        v.box("cream", 1, 7, 0, 1, z, z + 1)
        v.box("dark", 3, 5, 0, 1, z, z + 1)
    v.cut(1, 7, 1, 7, 6, 8)  # output bay
    v.box("dark", 1, 7, 6, 7, 6, 8)
    v.box("white", 2, 6, 2, 6, 6, 7)
    v.box("cream", 0, 8, 1, 7, 9, 10)
    v.box("gun", 0, 8, 0, 1, 8, 10)  # control strip
    v.box("screen", 5, 7, 0, 1, 9, 10)
    v.put("lit_green", (1, 0, 9))
    v.put("lit_amber", (2, 0, 9))
    v.box("dark", 0, 6, 2, 7, 10, 11)  # feeder lid
    v.box("steel", 1, 5, 3, 7, 11, 12)


# --- Warehouse --------------------------------------------------------------

@model(30, 9, 40)
def storage_rack(v):
    for x in (0, 14, 28):
        for y in (0, 7):
            v.box("blue", x, x + 2, y, y + 2, 0, 40)
    for x in (0, 28):  # side braces
        for z in range(3, 40, 10):
            v.box("blue2", x, x + 1, 2, 7, z, z + 1)
    shelves = (2, 12, 22, 32)
    for z in shelves:
        v.box("wood2", 2, 28, 1, 8, z, z + 1)
        v.box("orange", 0, 30, 0, 1, z, z + 1)
        v.box("orange", 0, 30, 8, 9, z, z + 1)
    kinds = (("card", "tape"), ("card2", "tape"), ("teal", "white"), ("card", "red"), ("steel", "yellow"))
    for i, z in enumerate(shelves):
        for bay, x0 in enumerate((2, 16)):
            x = x0 + noise(i, bay) % 2
            j = 0
            while x + 3 <= x0 + 12:
                w = min(3 + noise(i, bay, j) % 4, x0 + 12 - x)
                h = 3 + noise(j, i, bay) % 5
                y = 1 + noise(bay, j, i) % 2
                body, band = kinds[noise(i, j, bay, 3) % 5]
                v.box(body, x, x + w, y, y + 6, z + 1, z + 1 + h)
                v.box(band, x + w // 2, x + w // 2 + 1, y, y + 6, z + h, z + 1 + h)
                if w > 3:
                    v.box("white", x + 1, x + 3, y, y + 1, z + 2, z + 3)
                x += w + 1
                j += 1


@model(10, 10, 12)
def pallet(v):
    for x in (0, 4, 8):  # stringer blocks
        v.box("wood2", x, x + 2, 0, 10, 0, 2)
    for y in range(0, 10, 2):
        v.box("wood3" if y % 4 == 0 else "wood", 0, 10, y, y + 2, 2, 3)
    v.box("card", 0, 5, 0, 10, 3, 8)
    v.box("card2", 5, 10, 0, 10, 3, 8)
    v.box("card2", 0, 10, 1, 5, 8, 12)
    v.box("card", 1, 9, 5, 9, 8, 11)
    for x in (2, 7):  # straps over the boxes
        v.box("blue", x, x + 1, 0, 10, 7, 8)
        v.box("blue", x, x + 1, 0, 1, 3, 8)
        v.box("blue", x, x + 1, 9, 10, 3, 8)
        v.box("blue", x, x + 1, 1, 5, 11, 12)
    v.box("white", 3, 5, 0, 1, 4, 6)
    v.put("red", (8, 0, 5))


@model(24, 66, 28)
def container(v):
    v.box("red", 1, 23, 1, 65, 1, 27)
    for y in range(3, 63, 4):  # corrugation: ribs stand one voxel proud
        v.box("red", 0, 1, y, y + 2, 2, 26)
        v.box("red", 23, 24, y, y + 2, 2, 26)
        v.box("red2", 2, 22, y, y + 2, 27, 28)
    for x in range(3, 21, 4):
        v.box("red", x, x + 2, 65, 66, 2, 26)
    for x in (0, 22):  # frame
        for y in (0, 64):
            v.box("gun", x, x + 2, y, y + 2, 0, 28)
    for x in (0, 23):
        v.box("gun", x, x + 1, 0, 66, 0, 2)
        v.box("gun", x, x + 1, 0, 66, 26, 28)
    for y in (0, 65):
        v.box("gun", 0, 24, y, y + 1, 0, 2)
        v.box("gun", 0, 24, y, y + 1, 26, 28)
    v.box("red2", 2, 22, 0, 1, 2, 26)  # doors, recessed seam, lock rods and handles
    v.cut(11, 13, 0, 1, 2, 26)
    v.box("black", 11, 13, 1, 2, 2, 26)
    for x in (4, 8, 15, 19):
        v.box("silver", x, x + 1, 0, 1, 2, 26)
        v.box("steel", x - 1 if x > 12 else x, x + 1 if x > 12 else x + 2, 0, 1, 11, 12)
    v.box("white", 15, 21, 0, 1, 20, 23)
    for y in range(16, 40):  # faded side stripe lettering
        for x in (0, 23):
            if (x, y, 17) in v:
                v.box("white", x, x + 1, y, y + 1, 16, 20)


@model(12, 26, 24)
def forklift(v):
    for x in (2, 8):  # forks and mast
        v.box("steel", x, x + 2, 0, 8, 0, 1)
        v.box("steel", x, x + 2, 7, 8, 1, 10)
        v.box("gun", x, x + 2, 8, 9, 1, 24)
    for z in (4, 9, 23):
        v.box("dark", 2, 10, 8, 9, z, z + 1)
    v.box("yellow", 1, 11, 9, 26, 2, 9)
    v.box("dark", 1, 11, 22, 26, 2, 11)  # counterweight
    v.box("yellow", 2, 10, 22, 26, 11, 12)
    for x in (0, 10):  # wheels
        for y0, r in ((12.5, 3.5), (21.5, 3.0)):
            v.cut(x, x + 2, int(y0 - r), math.ceil(y0 + r), 0, int(2 * r))
            v.cyl("rubber", "x", y0, r, r, x, x + 2)
            v.cyl("silver", "x", y0, r, 1.2, x, x + 2)
    v.box("black", 4, 8, 16, 20, 9, 10)  # seat and wheel
    v.box("black", 4, 8, 19, 20, 10, 14)
    v.box("dark", 5, 7, 12, 14, 9, 13)
    v.box("black", 4, 8, 13, 14, 13, 14)
    for x in (1, 10):  # cage
        for y in (10, 21):
            v.box("gun", x, x + 1, y, y + 1, 9, 22)
    v.box("gun", 1, 11, 10, 22, 22, 23)
    v.cut(3, 9, 12, 20, 22, 23)
    v.box("gun", 3, 9, 15, 17, 22, 23)
    v.box("lit_amber", 5, 7, 15, 17, 23, 24)
    v.put("lit_white", (2, 9, 7), (9, 9, 7))
    v.put("lit_red", (2, 25, 8), (9, 25, 8))
    v.box("black", 3, 9, 25, 26, 4, 7)


# --- Factory ----------------------------------------------------------------

def hazard(v, x0, x1, y, z0, z1):
    for x in range(x0, x1):
        for z in range(z0, z1):
            v[(x, y, z)] = "yellow" if (x + z) // 2 % 2 else "black"


@model(18, 18, 30)
def press(v):
    v.box("gun", 0, 18, 0, 18, 0, 3)
    v.box("teal", 1, 17, 1, 17, 3, 9)
    hazard(v, 1, 17, 1, 7, 9)
    v.box("steel", 4, 14, 3, 13, 9, 11)  # bed
    v.box("orange", 6, 12, 5, 11, 11, 12)  # workpiece
    for x in (1, 14):
        v.box("teal", x, x + 3, 12, 16, 9, 23)
        v.box("silver", x + 1, x + 2, 4, 5, 9, 23)  # guide rods
    v.box("teal", 1, 17, 2, 16, 23, 28)
    v.box("teal2", 2, 16, 3, 15, 28, 29)
    v.box("steel", 4, 14, 3, 12, 15, 18)  # ram
    hazard(v, 4, 14, 3, 15, 17)
    v.cyl("silver", "z", 9, 8, 2.5, 18, 23)
    v.cyl("gun", "z", 9, 9, 4.0, 29, 30)
    v.box("cream", 4, 14, 2, 3, 24, 27)
    v.put("lit_red", (5, 2, 25))
    v.put("lit_green", (7, 2, 25))
    v.box("screen", 9, 13, 2, 3, 25, 26)
    v.box("gun", 15, 18, 0, 1, 3, 12)  # operator box
    v.put("lit_red", (16, 0, 10))
    v.put("lit_green", (16, 0, 8))


@model(10, 30, 9)
def conveyor(v):
    # Everything has a period that divides 10 along y, so repeated segments meet seamlessly.
    for o in (0, 10, 20):
        for x in (1, 8):
            v.box("gun", x, x + 1, o + 4, o + 6, 0, 5)
            v.box("dark", x, x + 1, o + 3, o + 7, 0, 1)
        v.box("gun", 2, 8, o + 4, o + 6, 2, 3)
        for x in (0, 9):
            v.box("yellow", x, x + 1, o, o + 10, 5, 8)
            v.box("gun", x, x + 1, o, o + 10, 6, 7)
            for y in (o + 2, o + 7):
                v.put("silver", (x, y, 6))
                v.put("dark", (x, y, 8))
        for y in range(o, o + 10):
            v.box("steel", 1, 9, y, y + 1, 5, 6)
            v.box("black" if y % 5 == 0 else "rubber", 1, 9, y, y + 1, 6, 8)


@model(16, 16, 26)
def robot_arm(v):
    v.box("gun", 0, 16, 0, 16, 0, 2)
    for x in (0, 14):
        for y in (0, 14):
            v.box("yellow", x, x + 2, y, y + 2, 1, 2)
    v.cyl("dark", "z", 8, 9, 5.5, 2, 5)
    v.cyl("orange", "z", 8, 9, 4.5, 5, 8)
    v.box("orange", 5, 11, 8, 13, 8, 12)
    v.cyl("dark", "x", 11, 12, 2.5, 4, 12)  # shoulder
    v.box("orange", 6, 10, 10, 13, 13, 22)  # upper arm
    v.box("cream", 6, 10, 10, 13, 17, 18)
    v.cyl("dark", "x", 11.5, 23, 3.0, 4, 12)  # elbow
    v.cyl("silver", "x", 11.5, 23, 1.0, 4, 12)
    v.box("orange", 6, 10, 2, 10, 21, 25)  # forearm reaching forwards
    v.box("black", 5, 6, 9, 10, 9, 22)  # cable
    v.box("black", 5, 7, 9, 10, 21, 22)
    v.box("dark", 5, 11, 0, 3, 19, 24)  # wrist
    v.box("steel", 7, 9, 0, 3, 15, 19)
    v.box("gun", 5, 11, 0, 3, 14, 15)
    for x in (5, 10):
        v.box("silver", x, x + 1, 0, 3, 11, 14)
    v.box("lit_amber", 7, 9, 10, 12, 25, 26)
    v.box("orange", 7, 9, 10, 12, 22, 25)
    v.put("lit_green", (8, 4, 4), (7, 4, 4))


@model(18, 18, 28)
def vat(v):
    for x in (3, 13):
        for y in (3, 13):
            v.box("gun", x, x + 2, y, y + 2, 0, 5)
    v.cyl("dark", "z", 9, 9, 6, 3, 5)
    v.cyl("steel", "z", 9, 9, 8, 5, 24)
    for z in (6, 14, 22):
        v.cyl("gun", "z", 9, 9, 8.4, z, z + 1)
    v.cyl("teal", "z", 9, 9, 8, 9, 12)
    v.cyl("silver", "z", 9, 9, 6.5, 24, 25)
    v.cyl("steel", "z", 9, 9, 4.5, 25, 26)
    v.cyl("dark", "z", 9, 9, 2.0, 26, 28)
    # side pipes: outlet on the right, riser on the left
    v.box("orange", 16, 18, 8, 10, 2, 9)
    v.box("orange", 9, 18, 8, 10, 0, 2)
    v.box("orange", 8, 10, 8, 10, 2, 5)
    v.box("red2", 0, 2, 8, 10, 0, 27)
    v.box("red2", 2, 7, 8, 10, 25, 27)
    v.box("red", 0, 2, 7, 11, 12, 13)
    v.box("dark", 7, 11, 0, 1, 15, 21)  # gauge on the front
    v.box("white", 8, 10, 0, 1, 16, 20)
    v.box("white", 7, 11, 0, 1, 17, 19)
    v.put("lit_red", (9, 0, 18), (10, 0, 19))
    v.box("steel", 8, 10, 1, 2, 17, 19)
    v.box("steel", 8, 10, 16, 18, 10, 12)  # back stub, keeps the full depth
    v.box("lit_green", 12, 13, 1, 3, 10, 19)  # level tube
    v.box("gun", 12, 13, 1, 3, 9, 10)
    v.box("gun", 12, 13, 1, 3, 19, 20)


@model(10, 10, 10)
def barrels(v):
    for cx, cy, h, body, rib in ((2.5, 2.5, 8, "blue", "blue2"), (7.5, 2.5, 9, "red", "red2"),
                                 (2.5, 7.5, 9, "yellow", "gun"), (7.5, 7.5, 10, "green", "green2")):
        v.cyl(body, "z", cx, cy, 2.6, 0, h)
        for z in (0, h // 2, h - 1):
            v.cyl(rib, "z", cx, cy, 2.6, z, z + 1)
        v.cyl(body, "z", cx, cy, 1.5, h - 1, h)
        v.put("silver", (int(cx), int(cy), h - 1))
    v.box("white", 2, 4, 0, 1, 2, 3)
    v.put("black", (7, 0, 6), (8, 0, 6))


@model(18, 8, 14)
def control_console(v):
    v.box("gun", 0, 18, 1, 8, 0, 1)
    v.box("beige", 0, 18, 1, 8, 1, 7)
    for x in (2, 10):  # service doors
        v.box("cream", x, x + 6, 0, 1, 2, 6)
        v.box("dark", x + 2, x + 4, 0, 1, 4, 5)
    for step in range(4):  # sloped desk, one voxel up per voxel back
        v.box("steel", 0, 18, step, 8, 6 + step, 7 + step)
        v.box("dark", 1, 17, step, step + 1, 6 + step, 7 + step)
    lights = ("lit_red", "lit_green", "lit_amber", "lit_green", "lit_cyan")
    for step in (0, 1, 2):
        for x in range(2, 16, 2):
            if noise(x, step) % 5:
                v[(x, step, 6 + step)] = lights[noise(step, x, 1) % 5]
    v.box("beige", 0, 18, 5, 8, 10, 14)  # upright instrument panel
    v.box("dark", 1, 17, 4, 5, 10, 13)
    v.box("screen", 2, 8, 4, 5, 10, 13)
    v.put("lit_green", (3, 4, 11), (4, 4, 11), (5, 4, 12), (6, 4, 11))
    for x in (10, 13):
        v.box("white", x, x + 2, 4, 5, 11, 13)
        v.put("black", (x + 1, 4, 11))
    v.put("lit_red", (16, 4, 12))


# --- Power plant ------------------------------------------------------------

@model(28, 68, 30)
def turbine(v):
    v.box("concrete", 0, 28, 0, 68, 0, 4)
    v.box("concrete2", 2, 26, 2, 66, 4, 6)
    hazard(v, 0, 28, 0, 2, 4)
    for y in (6, 24, 38, 60):  # bearing pedestals
        v.box("gun", 7, 21, y, y + 4, 6, 14)
    v.cyl("silver", "y", 14, 17, 3, 2, 66)  # shaft
    v.cyl("gun", "y", 14, 17, 7, 2, 6)
    v.cyl("teal", "y", 14, 17, 9, 10, 18)  # turbine stages grow towards the back
    v.cyl("teal", "y", 14, 17, 11, 18, 26)
    v.cyl("teal", "y", 14, 17, 12.5, 26, 34)
    for y in (10, 17, 25, 33):
        r = {10: 10, 17: 12, 25: 13, 33: 13}[y]
        v.cyl("steel", "y", 14, 17, r, y, y + 1)
    v.cyl("dark", "y", 14, 17, 7, 34, 40)  # coupling
    v.cyl("yellow", "y", 14, 17, 7.4, 36, 38)
    v.cyl("orange", "y", 14, 17, 11, 42, 60)  # generator
    for y in range(44, 60, 3):
        v.cyl("red", "y", 14, 17, 11.6, y, y + 1)
    v.cyl("steel", "y", 14, 17, 9, 60, 64)
    v.box("gun", 0, 4, 44, 56, 4, 16)  # terminal cabinet, left
    v.box("screen", 0, 1, 46, 50, 11, 14)
    v.put("lit_green", (0, 52, 13))
    v.put("lit_red", (0, 54, 13))
    v.box("gun", 4, 6, 49, 51, 12, 14)
    for y in (20, 28):  # steam pipes into the casing
        v.cyl("steel", "x", y + 2, 14, 2.5, 22, 28)
        v.box("steel", 24, 28, y, y + 4, 4, 16)
        v.box("gun", 24, 28, y, y + 4, 8, 9)
    v.box("steel", 12, 16, 29, 33, 27, 30)
    v.box("gun", 11, 17, 28, 34, 29, 30)
    v.box("cream", 11, 17, 47, 55, 27, 29)
    v.put("lit_amber", (13, 50, 29), (14, 50, 29))


@model(48, 48, 58)
def reactor(v):
    c = 24
    v.cyl("concrete", "z", c, c, 24, 0, 4)
    v.cyl("concrete2", "z", c, c, 20, 4, 7)
    v.cyl("steel", "z", c, c, 17, 7, 38)
    for z in (10, 34):
        v.cyl("gun", "z", c, c, 18, z, z + 2)
    v.cyl("dark", "z", c, c, 17.5, 20, 26)
    v.cyl("lit_cyan", "z", c, c, 19, 22, 24)  # glowing ring
    for z, r in ((38, 16), (41, 14), (44, 11.5), (47, 8), (49, 5)):  # dome
        v.cyl("silver", "z", c, c, r, z, z + (3 if z < 47 else 2))
    v.cyl("gun", "z", c, c, 16.6, 38, 39)
    v.cyl("yellow", "z", c, c, 3, 51, 55)
    v.cyl("dark", "z", c, c, 4, 55, 56)
    v.box("lit_red", 23, 25, 23, 25, 56, 58)
    for x0, y0 in ((2, 22), (42, 22), (22, 42)):  # coolant risers with elbows into the vessel
        v.box("orange", x0, x0 + 4, y0, y0 + 4, 4, 32)
        v.box("gun", x0, x0 + 4, y0, y0 + 4, 16, 17)
        if y0 == 22:
            v.box("orange", min(x0, 36), max(x0 + 4, 12), 22, 26, 28, 32)
        else:
            v.box("orange", 22, 26, 38, 46, 28, 32)
    for x in (9, 35):  # back corner pumps
        v.cyl("teal", "z", x + 2, 37, 3.5, 4, 14)
        v.cyl("gun", "z", x + 2, 37, 2, 14, 16)
    v.box("gun", 19, 29, 3, 9, 4, 18)  # front access hatch
    v.box("yellow", 20, 28, 2, 3, 6, 16)
    v.box("dark", 22, 26, 2, 3, 7, 15)
    v.put("lit_amber", (23, 2, 13), (24, 2, 13))


@model(68, 68, 110)
def cooling_tower(v):
    # Built from 2 x 2 x 5 blocks: a finer circle costs several times the triangles.
    def ring(r_out, r_in, z0, z1, m):
        for i in range(34):
            for j in range(34):
                d = math.hypot(2 * i + 1 - 34, 2 * j + 1 - 34)
                if r_in < d <= r_out:
                    v.box(m, 2 * i, 2 * i + 2, 2 * j, 2 * j + 2, z0, z1)

    def radius(z):
        return 22 * math.sqrt(1 + ((z - 82) / 62) ** 2)

    bottom = 15
    radii = []
    for z0 in range(bottom, 110, 5):
        radii.append((z0, min(34.0, radius(z0 + 2.5))))
    for k, (z0, r) in enumerate(radii):
        near = [radii[n][1] for n in (k - 1, k + 1) if 0 <= n < len(radii)]
        inner = min(near + [r]) - 3  # thick enough that neighbouring bands always overlap
        m = "red" if z0 in (95, 105) else "white" if z0 == 100 else \
            "concrete2" if z0 in (15, 55) else "concrete"
        ring(r, inner, z0, z0 + 5, m)
    ring(34, 0, 0, 2, "concrete2")  # basin floor and rim
    ring(34, 30, 2, 5, "concrete2")
    ring(30, 0, 2, 3, "water")
    foot = radii[0][1] - 2
    for k in range(16):  # slanted leg pairs
        a = k * math.tau / 16
        for z in range(2, bottom):
            b = a + (1 if k % 2 else -1) * 0.14 * (z - 8) / 8
            x, y = (int(34 + foot * f(b)) // 2 * 2 for f in (math.cos, math.sin))
            v.box("stone", x - 1 if x > 34 else x, x + 3 if x > 34 else x + 4,
                  y - 1 if y > 34 else y, y + 3 if y > 34 else y + 4, z, z + 1)
    # warning lamps on the rim
    rim = [p for p in v if p[2] == 109]
    for pick in (min(rim, key=lambda p: (p[1], p[0])), max(rim, key=lambda p: (p[1], p[0]))):
        v[pick] = "lit_red"


# --- Street -----------------------------------------------------------------

@model(18, 44, 16)
def car(v):
    v.box("teal", 1, 17, 1, 43, 3, 9)
    v.box("teal2", 1, 17, 1, 43, 3, 4)
    v.box("gun", 1, 17, 0, 1, 3, 6)  # bumpers
    v.box("gun", 1, 17, 43, 44, 3, 6)
    v.box("teal", 2, 16, 2, 13, 9, 10)  # hood
    v.box("rubber", 2, 16, 13, 14, 9, 10)
    for z in range(9, 15):  # cabin: slanted screens
        y0, y1 = 14 + (z - 9), 36 - max(0, z - 11)
        v.box("teal", 2, 16, y0, y1, z, z + 1)
        if z < 14:
            v.box("glass", 3, 15, y0, y0 + 1, z, z + 1)
            v.box("glass", 3, 15, y1 - 1, y1, z, z + 1)
            for x in (2, 15):
                v.box("glass", x, x + 1, y0 + 2, 24, z, z + 1)
                v.box("glass", x, x + 1, 26, y1 - 2, z, z + 1)
    v.box("teal2", 3, 15, 20, 33, 15, 16)
    for y in (8.5, 34.5):
        for x in (0, 15):
            v.cut(x, x + 3, int(y - 5), int(y + 5), 0, 8)
            v.cyl("black", "x", y, 4, 4.4, 1 if x == 0 else 15, 3 if x == 0 else 17)
            v.cyl("rubber", "x", y, 4, 4, x, x + 3)
            v.cyl("silver", "x", y, 4, 1.8, x, x + 3)
    v.put("silver", (15, 34, 4))
    v.box("cream", 2, 5, 0, 2, 6, 8)  # headlights, one still lit
    v.box("lit_white", 13, 16, 0, 2, 6, 8)
    v.box("dark", 6, 12, 0, 2, 5, 8)
    v.box("red", 2, 5, 42, 44, 6, 8)
    v.box("red", 13, 16, 42, 44, 6, 8)
    v.box("cream", 7, 11, 43, 44, 4, 6)
    v.box("steel", 0, 1, 17, 19, 9, 10)  # mirrors
    v.box("steel", 17, 18, 17, 19, 9, 10)
    v.box("steel", 1, 2, 18, 19, 8, 10)
    v.box("steel", 16, 17, 18, 19, 8, 10)
    for y, z in ((4, 6), (5, 6), (5, 7), (27, 5), (28, 5), (28, 6), (39, 7)):  # rust
        v.box("terra", 1, 2, y, y + 2, z, z + 1)
    v.box("terra", 10, 13, 5, 8, 9, 10)


@model(18, 6, 9)
def bench(v):
    for x in (1, 15):
        v.box("dark", x, x + 2, 0, 1, 0, 4)
        v.box("dark", x, x + 2, 4, 5, 0, 5)
        v.box("dark", x, x + 2, 0, 5, 3, 4)
        v.box("dark", x, x + 2, 5, 6, 4, 9)
    for y, m in ((0, "wood"), (2, "wood3"), (4, "wood")):
        v.box(m, 0, 18, y, y + (2 if y < 4 else 1), 4, 5)
    v.box("wood2", 0, 18, 1, 2, 4, 5)
    v.box("wood2", 0, 18, 3, 4, 4, 5)
    v.box("wood", 0, 18, 5, 6, 6, 7)
    v.box("wood3", 0, 18, 5, 6, 8, 9)
    v.box("silver", 8, 10, 5, 6, 8, 9)


@model(18, 9, 13)
def dumpster(v):
    for x in (1, 15):
        for y in (1, 6):
            v.box("rubber", x, x + 2, y, y + 2, 0, 2)
    v.box("green", 1, 17, 1, 9, 2, 11)
    v.box("green2", 1, 17, 1, 9, 2, 3)
    for x in (1, 6, 11, 16):  # front ribs
        v.box("green2", x, x + 1, 0, 1, 3, 10)
    v.box("steel", 0, 18, 0, 1, 10, 11)
    for x in (0, 17):  # lifting sleeves
        v.box("gun", x, x + 1, 2, 8, 7, 9)
    v.box("dark", 1, 9, 0, 9, 11, 12)  # two lids, one raised
    v.box("gun", 9, 17, 0, 9, 11, 12)
    v.box("gun", 9, 17, 4, 9, 12, 13)
    v.box("black", 3, 7, 0, 1, 11, 12)
    v.box("white", 7, 10, 1, 2, 5, 8)
    v.box("yellow", 13, 15, 0, 1, 6, 8)
    v.cut(13, 15, 0, 1, 11, 12)
    v.box("cream", 12, 15, 0, 2, 12, 13)
    v.box("cream", 13, 14, 1, 2, 11, 12)


@model(9, 8, 20)
def vending_machine(v):
    v.box("red", 0, 9, 1, 8, 0, 20)
    v.box("gun", 0, 9, 1, 8, 0, 1)
    v.box("red2", 0, 9, 1, 8, 16, 17)
    v.box("lit_white", 1, 8, 0, 1, 17, 19)  # sign
    v.box("lit_red", 3, 6, 0, 1, 17, 19)
    v.box("dark", 0, 7, 0, 1, 5, 16)  # window frame
    v.box("lit_cyan", 1, 6, 0, 1, 6, 15)
    goods = ("red", "yellow", "green", "violet", "orange", "white")
    for z in (6, 9, 12):
        v.box("steel", 1, 6, 0, 1, z, z + 1)
        for x in (1, 3, 5):
            v.box(goods[noise(x, z) % 6], x, x + 1, 0, 1, z + 1, z + 3)
    v.box("silver", 7, 9, 0, 1, 5, 16)  # payment panel
    v.put("lit_green", (7, 0, 14), (8, 0, 14))
    v.put("black", (7, 0, 10), (8, 0, 8))
    v.put("dark", (7, 0, 12), (8, 0, 12), (7, 0, 11), (8, 0, 11))
    v.box("black", 2, 7, 0, 1, 2, 4)  # delivery slot
    v.box("gun", 1, 8, 0, 1, 1, 2)
    for x in (0, 8):
        v.box("white", x, x + 1, 3, 6, 3, 15)


# --- Plaza ------------------------------------------------------------------

def octagon(v, m, r, z0, z1, inner=0, c=25):
    """Regular octagon ring of apothem r around (c, c)."""
    for x in range(c - math.ceil(r), c + math.ceil(r)):
        for y in range(c - math.ceil(r), c + math.ceil(r)):
            dx, dy = abs(x + 0.5 - c), abs(y + 0.5 - c)
            d = max(dx, dy, (dx + dy) / math.sqrt(2))
            if inner <= d <= r:
                v.box(m, x, x + 1, y, y + 1, z0, z1)


@model(50, 50, 24)
def fountain(v):
    octagon(v, "concrete2", 25, 0, 2)
    octagon(v, "stone", 25, 2, 6, inner=21)
    octagon(v, "concrete", 25, 6, 7, inner=20.5)
    octagon(v, "water", 21, 2, 4)
    octagon(v, "concrete", 5, 2, 10)
    octagon(v, "stone", 11, 10, 12)
    octagon(v, "concrete", 12, 12, 14, inner=10)
    octagon(v, "water", 10, 12, 13)
    octagon(v, "concrete", 3, 12, 18)
    octagon(v, "stone", 6, 18, 19)
    octagon(v, "concrete", 6.5, 19, 20, inner=5)
    octagon(v, "water", 5, 19, 20)
    octagon(v, "foam", 1.5, 20, 23)
    octagon(v, "lit_cyan", 1.5, 23, 24)
    for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1)):  # falling water
        for r, top, bottom in ((6, 19, 13), (11, 13, 4)):
            x, y = 25 + dx * r - (dx < 0), 25 + dy * r - (dy < 0)
            w, d = (1, 2) if dx else (2, 1)
            v.box("foam", x - (w > 1), x + w - (w > 1), y - (d > 1), y + d - (d > 1), bottom, top + 1)
        for r in (15, 16):
            v.box("foam", 25 + dx * r - 1, 25 + dx * r + 1, 25 + dy * r - 1, 25 + dy * r + 1, 3, 4)


@model(18, 18, 44)
def tree(v):
    v.box("concrete2", 0, 18, 0, 18, 0, 4)
    v.box("stone", 0, 18, 0, 18, 4, 5)
    v.cut(2, 16, 2, 16, 3, 5)
    v.box("soil", 2, 16, 2, 16, 3, 4)
    for x, y in ((3, 4), (12, 3), (5, 13), (13, 12), (4, 9)):
        v.box("green3", x, x + 2, y, y + 2, 4, 5)
    v.box("wood2", 7, 11, 7, 11, 4, 22)
    v.box("wood", 8, 10, 7, 8, 4, 22)
    v.box("wood2", 6, 12, 8, 10, 4, 6)
    for i in range(6):  # two limbs
        v.box("wood2", 10 + i // 2, 12 + i // 2, 8, 10, 17 + i, 19 + i)
        v.box("wood2", 6 - i // 2, 8 - i // 2, 8, 10, 19 + i, 21 + i)
    blobs = ((9, 9, 32, 9, 9, 12), (6, 7, 27, 6, 6, 5), (12, 11, 29, 6, 6, 6), (9, 9, 39, 5, 5, 5))
    for i in range(0, 18, 2):  # 2-voxel leaf clumps: lively, without a face per voxel
        for j in range(0, 18, 2):
            for k in range(22, 44, 2):
                p = (i + 1, j + 1, k + 1)
                if any(sum(((p[a] - b[a]) / b[a + 3]) ** 2 for a in range(3)) <= 1 for b in blobs):
                    m = ("green", "green", "green2", "green3")[noise(i, j, k) % 4]
                    v.box(m, i, i + 2, j, j + 2, k, k + 2)


@model(28, 28, 42)
def statue(v):
    v.box("concrete2", 0, 28, 0, 28, 0, 3)
    v.box("concrete", 3, 25, 3, 25, 3, 5)
    v.box("stone", 7, 21, 7, 21, 5, 16)
    v.box("concrete", 6, 22, 6, 22, 16, 18)
    v.box("concrete", 6, 22, 6, 22, 5, 7)
    v.box("bronze2", 10, 18, 6, 7, 9, 14)  # plaque
    v.box("yellow", 11, 17, 6, 7, 11, 12)
    for x in (10, 15):  # legs
        v.box("bronze", x, x + 3, 12, 16, 18, 25)
        v.box("bronze2", x, x + 3, 10, 16, 18, 19)
    v.box("bronze", 10, 18, 11, 17, 25, 28)  # coat
    v.box("bronze2", 10, 18, 11, 17, 27, 28)
    v.box("bronze", 10, 18, 12, 16, 28, 34)
    v.box("bronze2", 9, 19, 16, 18, 20, 33)  # cape
    v.box("bronze", 12, 16, 12, 16, 35, 39)  # head
    v.box("bronze2", 13, 15, 13, 15, 34, 35)
    v.box("bronze2", 12, 16, 13, 16, 38, 39)
    v.box("bronze", 7, 10, 13, 15, 31, 33)  # left arm hangs
    v.box("bronze", 7, 9, 13, 15, 25, 31)
    v.box("bronze", 18, 21, 13, 15, 31, 33)  # right arm raises a lamp
    v.box("bronze", 19, 21, 13, 15, 33, 39)
    v.box("bronze2", 18, 22, 12, 16, 39, 40)
    v.box("lit_amber", 19, 21, 13, 15, 40, 42)
    for x, y in ((4, 4), (23, 4), (4, 23), (23, 23)):  # floor uplights
        v.put("lit_white", (x, y, 5))


@model(18, 8, 8)
def flower_planter(v):
    v.box("concrete", 0, 18, 0, 8, 0, 5)
    v.box("concrete2", 0, 18, 0, 8, 0, 1)
    v.box("terra", 1, 17, 0, 1, 2, 3)
    v.box("stone", 0, 18, 0, 8, 4, 5)
    v.box("soil", 1, 17, 1, 7, 4, 5)
    blooms = ("flower", "yellow", "violet", "white", "orange")
    for x in range(1, 17):
        for y in range(1, 7):
            n = noise(x, y)
            top = 5 + n % 3
            v.box("green" if n % 2 else "green2", x, x + 1, y, y + 1, 5, top)
            if (x + 2 * y) % 4 == 0:
                v.box("green3", x, x + 1, y, y + 1, 5, top)
                v[(x, y, top)] = blooms[noise(y, x, 2) % 5]
    v.box("green3", 8, 9, 3, 4, 5, 7)
    v[(8, 3, 7)] = "flower"


# --- Crates and the builder's hoist -----------------------------------------
# A crate's cube is its collider: recesses are 1 voxel deep and never reach its edges or bottom.

def skin(s, side, u, z):
    """Voxel at (u, z) of a face seen from outside: 0 front, 1 right, 2 back, 3 left, 4 top."""
    e = s - 1
    return ((u, 0, z), (e, u, z), (e - u, e, z), (0, e - u, z), (u, z, e))[side]


def recess(v, s, side, u, z, back):
    p = skin(s, side, u, z)
    v.pop(p, None)
    axis = (1, 0, 1, 0, 2)[side]
    q = list(p)
    q[axis] += 1 if side in (0, 3) else -1
    v[tuple(q)] = back


def cardboard_crate(v, s):
    v.box("card", 0, s, 0, s, 0, s)
    for p in list(v):
        if sum(c in (0, s - 1) for c in p) >= 2:  # folded edges
            v[p] = "card2"
        elif noise(p[0] // 2, p[1] // 2, p[2] // 2) < 14:
            v[p] = "card2"
    for u in range(1, s - 1):  # flap seam, across the tape
        v[skin(s, 4, u, s // 2)] = "card2"
    w, drop = s // 5, s // 5 + 1
    x0 = (s - w) // 2
    v.box("tape", x0, x0 + w, 0, s, s - 1, s)
    for y in (0, s - 1):
        v.box("tape", x0, x0 + w, y, y + 1, s - 1 - drop, s)
    # "this way up" arrow and a label, placed per size; the small one has room for a label only
    half, stem, tall = {5: (0, 0, 0), 10: (2, 0, 2), 15: (3, 1, 3)}[s]
    for side in range(4):
        if half:  # a solid triangle on a stem
            for row in range(half + 1):
                for du in range(row, 2 * half + 1 - row):
                    v[skin(s, side, 1 + du, (1 if s == 10 else 3) + tall + row)] = "black"
            for du in range(half - stem, half + stem + 1):
                for z in range(tall):
                    v[skin(s, side, 1 + du, (1 if s == 10 else 3) + z)] = "black"
        if s == 5:
            for u, m in ((1, "white"), (2, "red"), (3, "white")):
                v[skin(s, side, u, 1)] = m
        if s == 10:
            for u in range(7, 9):
                for z in (2, 3, 4):
                    v[skin(s, side, u, z)] = "white"
            for u in (7, 8):
                v[skin(s, side, u, 3)] = "red"
        if s == 15:
            for u in range(9, 14):
                for z in range(3, 8):
                    v[skin(s, side, u, z)] = "white"
            for u in range(10, 13):
                v[skin(s, side, u, 4)] = "black"
                v[skin(s, side, u, 6)] = "red"
            for u in range(2, 13):  # underline
                v[skin(s, side, u, 1)] = "red"


def plastic_crate(v, s):
    v.box("blue", 0, s, 0, s, 0, s)
    rim = 1 if s == 5 else 2
    for p in list(v):
        if p[2] >= s - rim or p[2] == 0 or (p[0] in (0, s - 1) and p[1] in (0, s - 1)):
            v[p] = "blue2"
    # panels between ribs, then the hand grip above them
    panels, top, grip = {5: (((1, 2), (3, 4)), 3, (1, 4, 3)),
                         10: (((1, 4), (6, 9)), 5, (3, 7, 6)),
                         15: (((1, 4), (5, 10), (11, 14)), 9, (5, 10, 10))}[s]
    for side in range(4):
        for u0, u1 in panels:
            for u in range(u0, u1):
                for z in range(1, top):
                    recess(v, s, side, u, z, "blue2")
        u0, u1, z0 = grip
        for u in range(u0, u1):
            for z in range(z0, z0 + (1 if s == 5 else 2)):
                recess(v, s, side, u, z, "black")
    for u in range(1, s - 1):  # lid: sunk inside the rim, crossed by ribs
        for w in range(1, s - 1):
            ribs = {5: (), 10: (4, 5), 15: (5, 9)}[s]
            if not (u in ribs or w in ribs):
                recess(v, s, 4, u, w, "blue")


def wood_crate(v, s):
    f = 2 if s == 15 else 1  # frame width
    v.box("wood", 0, s, 0, s, 0, s)
    for p in list(v):
        if sum(c < f or c >= s - f for c in p) >= 2:
            v[p] = "wood3"
    gaps = {5: (2,), 10: (3, 6), 15: (5, 9)}[s]
    for side in range(5):
        for u in range(f, s - f):
            for z in range(f, s - f):
                along = u if side == 4 else z  # lid planks run front to back
                brace = (s == 10 and u - z in (0, 1)) or (s == 15 and min(abs(u - z), abs(u + z - (s - 1))) <= 1)
                if brace:
                    v[skin(s, side, u, z)] = "wood3"
                elif along in gaps:
                    recess(v, s, side, u, z, "wood2")
        if s > 5:  # nails
            for u in (f - 1, s - f):
                for z in (f - 1, s - f):
                    v[skin(s, side, u, z)] = "gun"


def metal_crate(v, s):
    f = 2 if s == 15 else 1  # frame width
    corner = {5: 1, 10: 3, 15: 4}[s]
    v.box("steel", 0, s, 0, s, 0, s)
    for p in list(v):
        if sum(c < f or c >= s - f for c in p) >= 2:
            v[p] = "gun"
        if all(c < corner or c >= s - corner for c in p):
            v[p] = "dark"
    for side in range(5):
        if s == 5:
            if side < 4:  # red label with a white stripe
                for u in (1, 2, 3):
                    for z, m in ((1, "red"), (2, "white"), (3, "red")):
                        v[skin(s, side, u, z)] = m
            else:  # carrying handle in a well
                for u in (1, 2, 3):
                    recess(v, s, side, u, 2, "black")
        elif s == 10:
            if side < 4:
                for u in range(1, 9):
                    for z in (4, 5):
                        v[skin(s, side, u, z)] = "yellow" if (u + z) // 2 % 2 else "black"
                for u in range(3, 7):
                    for z in (2, 7):
                        recess(v, s, side, u, z, "gun")
            else:
                for u in range(2, 8):
                    for z in range(2, 8):
                        if not (u in (4, 5) or z in (4, 5)):
                            recess(v, s, side, u, z, "gun")
        else:
            for u in range(2, 13):  # ribbed panels
                for z in range(2, 13):
                    sunk = u not in (4, 10) if side < 4 else not (u in (6, 7, 8) or z in (6, 7, 8))
                    inside_corner = (u < 4 or u > 10) and (z < 4 or z > 10)
                    if side < 4 and 2 <= z < 5:
                        v[skin(s, side, u, z)] = "yellow" if (u + z) // 2 % 2 else "black"
                    elif sunk and not inside_corner:
                        recess(v, s, side, u, z, "gun")
            if side < 4:  # red stencilled plate, proud of the sunk panel
                for u in range(5, 10):
                    for z in range(7, 11):
                        v[skin(s, side, u, z)] = "red"
                for u in (6, 7, 8):
                    v[skin(s, side, u, 8)] = "white"
        # rivets on the corner plates
        for u in (0, s - 1) if s == 5 else (1, s - 2):
            for z in (0, s - 1) if s == 5 else (1, s - 2):
                v[skin(s, side, u, z)] = "silver"


@model(5, 5, 5)
def crate_cardboard_small(v):
    cardboard_crate(v, 5)


@model(10, 10, 10)
def crate_cardboard_medium(v):
    cardboard_crate(v, 10)


@model(15, 15, 15)
def crate_cardboard_large(v):
    cardboard_crate(v, 15)


@model(5, 5, 5)
def crate_plastic_small(v):
    plastic_crate(v, 5)


@model(10, 10, 10)
def crate_plastic_medium(v):
    plastic_crate(v, 10)


@model(15, 15, 15)
def crate_plastic_large(v):
    plastic_crate(v, 15)


@model(5, 5, 5)
def crate_wood_small(v):
    wood_crate(v, 5)


@model(10, 10, 10)
def crate_wood_medium(v):
    wood_crate(v, 10)


@model(15, 15, 15)
def crate_wood_large(v):
    wood_crate(v, 15)


@model(5, 5, 5)
def crate_metal_small(v):
    metal_crate(v, 5)


@model(10, 10, 10)
def crate_metal_medium(v):
    metal_crate(v, 10)


@model(15, 15, 15)
def crate_metal_large(v):
    metal_crate(v, 15)


@model(18, 18, 14)
def hoist_platform(v):
    for x in range(18):
        for y in range(18):
            edge = x in (0, 17) or y in (0, 17)
            v[(x, y, 0)] = "yellow" if edge else ("steel", "gun")[(x + y) % 2]
    for x in (0, 17):
        v.box("yellow", x, x + 1, 0, 18, 1, 2)  # toe board
        v.box("orange", x, x + 1, 0, 18, 5, 6)
        for y in (0, 7, 10, 17):
            v.box("orange", x, x + 1, y, y + 1, 2, 10)
        v.box("yellow", x, x + 1, 0, 18, 10, 11)
    v.box("gun", 15, 18, 7, 11, 10, 14)  # control box, buttons facing the deck
    v.box("dark", 15, 16, 7, 11, 10, 14)
    v.box("lit_green", 15, 16, 8, 10, 12, 13)  # up
    v.box("lit_amber", 15, 16, 8, 10, 11, 12)  # down


@model(4, 4, 10)
def hoist_mast(v):
    # Ties every 5 layers and posts from end to end, so stacked segments continue each other.
    for z in range(10):
        u = 1 if z % 5 < 3 else 2
        for a in (u,) if z % 5 else (1, 2):
            v.put("orange", (a, 0, z), (3, a, z), (3 - a, 3, z), (0, 3 - a, z))
    for x in (0, 3):
        for y in (0, 3):
            v.box("yellow", x, x + 1, y, y + 1, 0, 10)
    for z in range(10):  # rack
        v.box("silver" if z % 2 else "dark", 0, 1, 1, 3, z, z + 1)


bpy.ops.wm.read_factory_settings(use_empty=True)
os.makedirs(OUT, exist_ok=True)
failed = []
for name, (build, size) in MODELS.items():
    vox = Vox()
    build(vox)
    try:
        export(name, vox, size)
    except AssertionError as e:
        failed.append(str(e))
assert len(MODELS) == 42, len(MODELS)
assert not failed, "\n".join(failed)
print("ALL OK")
