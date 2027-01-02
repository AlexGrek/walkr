# Voxel chair -> assets/models/chair.glb.  Run: blender -b --factory-startup -P chair.py
import os
import bmesh
import bpy

V = 0.09  # voxel size in metres (tile 0.9 m = 10 voxels)
OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "assets", "models", "chair.glb")

LEG, SEAT = 0, 1  # material indices
vox = {}
for x in range(6):
    for y in range(6):
        vox[(x, y, 4)] = SEAT  # seat plate on top of the legs
for x in (0, 5):
    for y in (0, 5):
        for z in range(4):
            vox[(x, y, z)] = LEG
for x in range(6):
    for z in range(5, 10):
        vox[(x, 5, z)] = SEAT  # backrest at the back edge (+Y)

# (neighbour offset, 4 corners CCW seen from outside)
FACES = [
    ((1, 0, 0), [(1, 0, 0), (1, 1, 0), (1, 1, 1), (1, 0, 1)]),
    ((-1, 0, 0), [(0, 0, 0), (0, 0, 1), (0, 1, 1), (0, 1, 0)]),
    ((0, 1, 0), [(0, 1, 0), (0, 1, 1), (1, 1, 1), (1, 1, 0)]),
    ((0, -1, 0), [(0, 0, 0), (1, 0, 0), (1, 0, 1), (0, 0, 1)]),
    ((0, 0, 1), [(0, 0, 1), (1, 0, 1), (1, 1, 1), (0, 1, 1)]),
    ((0, 0, -1), [(0, 0, 0), (0, 1, 0), (1, 1, 0), (1, 0, 0)]),
]

bpy.ops.wm.read_factory_settings(use_empty=True)
for o in list(bpy.data.objects):
    bpy.data.objects.remove(o)

bm = bmesh.new()
verts = {}


def vert(p):
    if p not in verts:  # centre footprint in x/y, feet at z=0
        verts[p] = bm.verts.new(((p[0] - 3) * V, (p[1] - 3) * V, p[2] * V))
    return verts[p]


for (x, y, z), m in vox.items():
    for (dx, dy, dz), quad in FACES:
        if (x + dx, y + dy, z + dz) in vox:
            continue  # hidden face
        f = bm.faces.new([vert((x + a, y + b, z + c)) for a, b, c in quad])
        f.material_index = m

mesh = bpy.data.meshes.new("Chair")
bm.to_mesh(mesh)
bm.free()
for name, col in (("ChairLegs", (0.25, 0.14, 0.07, 1)), ("ChairSeat", (0.62, 0.42, 0.22, 1))):
    mat = bpy.data.materials.new(name)
    mat.diffuse_color = col
    mat.roughness = 0.9
    mat.metallic = 0.0
    mat.use_nodes = True
    mat.use_backface_culling = True  # else hidden faces flicker through what touches them
    bsdf = mat.node_tree.nodes["Principled BSDF"]
    bsdf.inputs["Base Color"].default_value = col
    bsdf.inputs["Roughness"].default_value = 0.9
    bsdf.inputs["Metallic"].default_value = 0.0
    mesh.materials.append(mat)
obj = bpy.data.objects.new("Chair", mesh)
bpy.context.scene.collection.objects.link(obj)

os.makedirs(os.path.dirname(OUT), exist_ok=True)
bpy.ops.export_scene.gltf(filepath=OUT, export_format='GLB', export_apply=True,
                          export_yup=True, use_selection=False)
print("verts", len(mesh.vertices), "tris", sum(len(p.vertices) - 2 for p in mesh.polygons))
